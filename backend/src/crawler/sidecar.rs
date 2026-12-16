//! Sidecar Slow Path 的熔斷器、健康狀態與統計。
//!
//! 設計重點：
//! - 全域單例（`SidecarState::global()`），供所有背景 Worker 共用。
//! - 連續失敗達門檻後開啟熔斷，冷卻期間不再嘗試 Sidecar。
//! - 冷卻結束後進入 half-open，只放行一個探測請求。
//! - 健康檢查與渲染成敗分開統計，避免探活成功掩蓋渲染失敗。

use chrono::TimeZone;
use serde::Serialize;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, OnceLock, RwLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

/// settings 表中的熔斷相關設定 key
pub const SIDECAR_ENABLED_KEY: &str = "crawler_sidecar_enabled";
pub const SIDECAR_FAILURE_THRESHOLD_KEY: &str = "crawler_sidecar_failure_threshold";
pub const SIDECAR_COOLDOWN_KEY: &str = "crawler_sidecar_cooldown_secs";

/// settings 表中的代理相關設定 key
pub const SIDECAR_PROXY_URL_KEY: &str = "crawler_sidecar_proxy_url";
pub const SIDECAR_PROXY_ENABLED_KEY: &str = "crawler_sidecar_proxy_enabled";

const DEFAULT_FAILURE_THRESHOLD: u32 = 5;
const DEFAULT_COOLDOWN_SECS: u64 = 300;

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn ms_to_rfc3339(ms: i64) -> Option<String> {
    if ms <= 0 {
        return None;
    }
    chrono::Utc
        .timestamp_millis_opt(ms)
        .single()
        .map(|dt| dt.to_rfc3339())
}

pub struct SidecarState {
    enabled: AtomicBool,
    healthy: AtomicBool,
    circuit_open: AtomicBool,
    probe_in_flight: AtomicBool,
    consecutive_failures: AtomicU32,
    failure_threshold: AtomicU32,
    cooldown_secs: AtomicU64,
    opened_at_ms: AtomicI64,
    last_seen_at_ms: AtomicI64,
    last_render_ok_at_ms: AtomicI64,
    last_failure_at_ms: AtomicI64,
    total_successes: AtomicU64,
    total_failures: AtomicU64,
    fast_path_failures: AtomicU64,
    last_error: RwLock<Option<String>>,
    /// 代理 URL（None = 直連）
    proxy_url: RwLock<Option<String>>,
    /// 是否啟用代理（預設 false）
    proxy_enabled: AtomicBool,
}

impl SidecarState {
    pub fn new() -> Self {
        Self {
            enabled: AtomicBool::new(true),
            healthy: AtomicBool::new(false),
            circuit_open: AtomicBool::new(false),
            probe_in_flight: AtomicBool::new(false),
            consecutive_failures: AtomicU32::new(0),
            failure_threshold: AtomicU32::new(DEFAULT_FAILURE_THRESHOLD),
            cooldown_secs: AtomicU64::new(DEFAULT_COOLDOWN_SECS),
            opened_at_ms: AtomicI64::new(0),
            last_seen_at_ms: AtomicI64::new(0),
            last_render_ok_at_ms: AtomicI64::new(0),
            last_failure_at_ms: AtomicI64::new(0),
            total_successes: AtomicU64::new(0),
            total_failures: AtomicU64::new(0),
            fast_path_failures: AtomicU64::new(0),
            last_error: RwLock::new(None),
            proxy_url: RwLock::new(None),
            proxy_enabled: AtomicBool::new(false),
        }
    }

    pub fn global() -> &'static Self {
        static STATE: OnceLock<SidecarState> = OnceLock::new();
        STATE.get_or_init(Self::new)
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled.load(Ordering::Acquire)
    }

    /// 手動開關。重新啟用時重置熔斷狀態，讓管理者可立即恢復 Slow Path。
    pub fn set_enabled(&self, enabled: bool) {
        self.enabled.store(enabled, Ordering::Release);
        if enabled {
            self.reset_circuit();
        }
    }

    pub fn failure_threshold(&self) -> u32 {
        self.failure_threshold.load(Ordering::Relaxed)
    }

    pub fn set_failure_threshold(&self, value: u32) {
        self.failure_threshold
            .store(value.max(1), Ordering::Relaxed);
    }

    pub fn cooldown_secs(&self) -> u64 {
        self.cooldown_secs.load(Ordering::Relaxed)
    }

    pub fn set_cooldown_secs(&self, value: u64) {
        self.cooldown_secs.store(value.max(1), Ordering::Relaxed);
    }

    /// 取得代理 URL（None = 直連）
    pub fn proxy_url(&self) -> Option<String> {
        self.proxy_url.read().ok().and_then(|g| g.clone())
    }

    /// 設定代理 URL（空字串 = 直連）
    pub fn set_proxy_url(&self, url: Option<&str>) {
        if let Ok(mut g) = self.proxy_url.write() {
            *g = url.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
        }
    }

    /// 是否啟用代理
    pub fn proxy_enabled(&self) -> bool {
        self.proxy_enabled.load(Ordering::Acquire)
    }

    /// 開啟/關閉代理
    pub fn set_proxy_enabled(&self, enabled: bool) {
        self.proxy_enabled.store(enabled, Ordering::Release);
    }

    /// 取得實際可用的代理 URL（啟用且有 URL 時回傳）
    pub fn effective_proxy_url(&self) -> Option<String> {
        if self.proxy_enabled() {
            self.proxy_url()
        } else {
            None
        }
    }

    /// 是否允許嘗試 Sidecar。
    ///
    /// - 手動停用：一律不允許。
    /// - 熔斷未開啟：允許。
    /// - 熔斷中且冷卻未到：不允許。
    /// - 冷卻已到（half-open）：只允許一個探測請求。
    pub fn can_attempt(&self) -> bool {
        if !self.is_enabled() {
            return false;
        }
        if !self.circuit_open.load(Ordering::Acquire) {
            return true;
        }

        let opened_at = self.opened_at_ms.load(Ordering::Acquire);
        let elapsed_ms = now_ms().saturating_sub(opened_at).max(0) as u64;
        if elapsed_ms < self.cooldown_secs().saturating_mul(1000) {
            return false;
        }

        !self.probe_in_flight.swap(true, Ordering::AcqRel)
    }

    pub fn record_success(&self) {
        self.probe_in_flight.store(false, Ordering::Release);
        self.consecutive_failures.store(0, Ordering::Release);
        self.circuit_open.store(false, Ordering::Release);
        self.opened_at_ms.store(0, Ordering::Release);
        self.last_render_ok_at_ms.store(now_ms(), Ordering::Release);
        self.total_successes.fetch_add(1, Ordering::Relaxed);
        if let Ok(mut guard) = self.last_error.write() {
            *guard = None;
        }
    }

    pub fn record_failure(&self, err: &str) {
        self.probe_in_flight.store(false, Ordering::Release);
        let failures = self.consecutive_failures.fetch_add(1, Ordering::AcqRel) + 1;
        self.total_failures.fetch_add(1, Ordering::Relaxed);
        self.last_failure_at_ms.store(now_ms(), Ordering::Release);
        if let Ok(mut guard) = self.last_error.write() {
            *guard = Some(err.to_string());
        }

        if failures >= self.failure_threshold() {
            let was_open = self.circuit_open.swap(true, Ordering::AcqRel);
            self.opened_at_ms.store(now_ms(), Ordering::Release);
            if !was_open {
                log::warn!(
                    "[Sidecar] 連續失敗 {} 次，熔斷 {} 秒",
                    failures,
                    self.cooldown_secs()
                );
            }
        }
    }

    /// Fast Path 失敗僅供觀測；真正決定熔斷的是 Sidecar 自身的失敗。
    pub fn record_fast_failure(&self) {
        self.fast_path_failures.fetch_add(1, Ordering::Relaxed);
    }

    pub fn record_health(&self, healthy: bool, detail: Option<String>) {
        self.healthy.store(healthy, Ordering::Release);
        if healthy {
            self.last_seen_at_ms.store(now_ms(), Ordering::Release);
        } else if let Some(detail) = detail {
            if let Ok(mut guard) = self.last_error.write() {
                *guard = Some(detail);
            }
        }
    }

    pub fn reset_circuit(&self) {
        self.consecutive_failures.store(0, Ordering::Release);
        self.circuit_open.store(false, Ordering::Release);
        self.probe_in_flight.store(false, Ordering::Release);
        self.opened_at_ms.store(0, Ordering::Release);
    }

    pub fn snapshot(&self) -> SidecarSnapshot {
        let last_error = self.last_error.read().ok().and_then(|guard| guard.clone());

        SidecarSnapshot {
            url: crate::crawler::fetcher::sidecar_base(),
            enabled: self.is_enabled(),
            healthy: self.healthy.load(Ordering::Acquire),
            circuit_open: self.circuit_open.load(Ordering::Acquire),
            consecutive_failures: self.consecutive_failures.load(Ordering::Acquire),
            failure_threshold: self.failure_threshold(),
            cooldown_secs: self.cooldown_secs(),
            last_seen_at: ms_to_rfc3339(self.last_seen_at_ms.load(Ordering::Acquire)),
            last_render_ok_at: ms_to_rfc3339(self.last_render_ok_at_ms.load(Ordering::Acquire)),
            last_failure_at: ms_to_rfc3339(self.last_failure_at_ms.load(Ordering::Acquire)),
            last_error,
            total_successes: self.total_successes.load(Ordering::Relaxed),
            total_failures: self.total_failures.load(Ordering::Relaxed),
            fast_path_failures: self.fast_path_failures.load(Ordering::Relaxed),
            proxy_url: self.proxy_url(),
            proxy_enabled: self.proxy_enabled(),
        }
    }
}

impl Default for SidecarState {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct SidecarSnapshot {
    pub url: String,
    pub enabled: bool,
    pub healthy: bool,
    pub circuit_open: bool,
    pub consecutive_failures: u32,
    pub failure_threshold: u32,
    pub cooldown_secs: u64,
    pub last_seen_at: Option<String>,
    pub last_render_ok_at: Option<String>,
    pub last_failure_at: Option<String>,
    pub last_error: Option<String>,
    pub total_successes: u64,
    pub total_failures: u64,
    pub fast_path_failures: u64,
    /// 代理 URL（None = 直連）
    pub proxy_url: Option<String>,
    /// 是否啟用代理
    pub proxy_enabled: bool,
}

#[derive(serde::Deserialize)]
struct HealthBody {
    #[serde(default)]
    status: String,
}

fn request_limit() -> &'static Arc<Semaphore> {
    static LIMIT: OnceLock<Arc<Semaphore>> = OnceLock::new();
    LIMIT.get_or_init(|| {
        let permits = std::env::var("SIDECAR_MAX_CONCURRENT_REQUESTS")
            .ok()
            .and_then(|value| value.trim().parse::<usize>().ok())
            .filter(|value| *value >= 1)
            .unwrap_or(4);
        Arc::new(Semaphore::new(permits))
    })
}

/// 取得 Sidecar 請求許可，避免慢速渲染佔滿主站 Worker。
///
/// 等待逾時視為 Sidecar 過載，回傳 `None`。
/// 逾時秒數由 `SIDECAR_QUEUE_TIMEOUT_SECS` 控制（預設 120 秒）：
/// Sidecar 每次渲染需 25–45 秒，佇列等待時間必須大於單次渲染耗時，
/// 否則正常負載下會被誤判為過載而失敗。
pub async fn acquire_request_permit() -> Option<OwnedSemaphorePermit> {
    let timeout_secs = std::env::var("SIDECAR_QUEUE_TIMEOUT_SECS")
        .ok()
        .and_then(|value| value.trim().parse::<u64>().ok())
        .filter(|value| *value >= 10)
        .unwrap_or(120);

    match tokio::time::timeout(
        Duration::from_secs(timeout_secs),
        request_limit().clone().acquire_owned(),
    )
    .await
    {
        Ok(Ok(permit)) => Some(permit),
        Ok(Err(_)) => None,
        Err(_) => None,
    }
}

/// 背景健康檢查：啟動時立即探活一次，之後每 30 秒一次。
/// 僅更新狀態，不影響熔斷器（避免探活成功掩蓋渲染失敗）。
pub fn spawn_health_monitor() {
    let Ok(handle) = tokio::runtime::Handle::try_current() else {
        log::warn!("[Sidecar] 無 Tokio runtime，略過健康檢查背景任務");
        return;
    };

    // 同一進程只啟動一次（測試可能多次初始化 AppState）
    static STARTED: OnceLock<()> = OnceLock::new();
    if STARTED.set(()).is_err() {
        return;
    }

    handle.spawn(async move {
        let client = match reqwest::Client::builder()
            .timeout(Duration::from_secs(3))
            .build()
        {
            Ok(client) => client,
            Err(err) => {
                log::warn!("[Sidecar] 健康檢查 client 建立失敗: {err}");
                return;
            }
        };

        loop {
            let base = crate::crawler::fetcher::sidecar_base();
            let url = format!("{}/health", base.trim_end_matches('/'));
            let state = SidecarState::global();

            match client.get(&url).send().await {
                Ok(resp) if resp.status().is_success() => match resp.json::<HealthBody>().await {
                    Ok(body) if body.status == "ok" => state.record_health(true, None),
                    Ok(body) => {
                        state.record_health(false, Some(format!("sidecar status={}", body.status)))
                    }
                    Err(err) => state.record_health(false, Some(format!("health 解析失敗: {err}"))),
                },
                Ok(resp) => {
                    state.record_health(false, Some(format!("health HTTP {}", resp.status())))
                }
                Err(err) => state.record_health(false, Some(format!("health 請求失敗: {err}"))),
            }

            tokio::time::sleep(Duration::from_secs(30)).await;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn circuit_opens_after_threshold() {
        let state = SidecarState::new();
        state.set_failure_threshold(2);

        assert!(state.can_attempt());
        state.record_failure("e1");
        assert!(state.can_attempt());
        state.record_failure("e2");

        assert!(state.circuit_open.load(Ordering::Acquire));
        assert!(!state.can_attempt());
        assert_eq!(state.snapshot().consecutive_failures, 2);
    }

    #[test]
    fn success_resets_circuit() {
        let state = SidecarState::new();
        state.set_failure_threshold(1);
        state.record_failure("e");
        assert!(!state.can_attempt());

        state.record_success();
        assert!(state.can_attempt());
        assert_eq!(state.snapshot().consecutive_failures, 0);
        assert!(!state.circuit_open.load(Ordering::Acquire));
    }

    #[test]
    fn half_open_allows_only_one_probe() {
        let state = SidecarState::new();
        state.set_failure_threshold(1);
        state.set_cooldown_secs(1);
        state.record_failure("e");
        assert!(!state.can_attempt());

        // 模擬冷卻期已過
        state
            .opened_at_ms
            .store(now_ms() - 5_000, Ordering::Release);
        assert!(state.can_attempt(), "冷卻後應放行第一個探測");
        assert!(!state.can_attempt(), "同時間只能有一個探測");

        state.record_success();
        assert!(state.can_attempt());
    }

    #[test]
    fn disabled_blocks_attempts_until_reenabled() {
        let state = SidecarState::new();
        state.set_enabled(false);
        assert!(!state.can_attempt());

        state.set_enabled(true);
        assert!(state.can_attempt());
        assert_eq!(state.snapshot().consecutive_failures, 0);
    }
}

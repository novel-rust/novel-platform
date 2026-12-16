//! Phase 3 整合測試：Fast Path 失敗後自動升級 Sidecar Slow Path。
//!
//! 以 Wiremock 同時模擬「Fast Path 403」與「Sidecar 渲染結果」，
//! 驗證 fallback、`via_sidecar` 標記與雙路徑失敗的聚合錯誤。

use novel_backend::crawler::fetcher::{
    fetch_html_with_fallback, set_sidecar_base, ValidateMode,
};
use novel_backend::crawler::sidecar::SidecarState;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn valid_html() -> String {
    format!(
        "<html><body><div id=\"content\">{}</div></body></html>",
        "這是 Sidecar 渲染後取得的正文內容，長度足以通過五十字元檢查。".repeat(3)
    )
}

fn reset_state() {
    let state = SidecarState::global();
    state.set_enabled(true);
    state.set_failure_threshold(5);
    state.set_cooldown_secs(300);
    state.reset_circuit();
}

#[tokio::test]
async fn fast_path_failure_falls_back_to_sidecar() {
    let mock = MockServer::start().await;

    // Fast Path 目標：403
    Mock::given(method("GET"))
        .and(path("/fast"))
        .respond_with(ResponseTemplate::new(403))
        .mount(&mock)
        .await;

    // Sidecar 回應：正常正文
    Mock::given(method("GET"))
        .and(path("/render"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("content-type", "text/html")
                .set_body_string(valid_html()),
        )
        .mount(&mock)
        .await;

    reset_state();
    set_sidecar_base(&mock.uri());

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(5))
        .build()
        .expect("build reqwest client");

    let result = fetch_html_with_fallback(
        &format!("{}/fast", mock.uri()),
        "#content",
        &client,
        false,
        None,
        ValidateMode::Content,
    )
    .await
    .expect("Fast Path 失敗後應成功改用 Sidecar");

    assert!(result.via_sidecar, "應標記為由 Sidecar 取得");
    assert!(result.html.contains("正文"));
    assert_eq!(SidecarState::global().snapshot().total_successes, 1);

    // 第二情境：Sidecar 也回傳反爬頁 → 錯誤需同時包含兩邊原因
    mock.reset().await;

    Mock::given(method("GET"))
        .and(path("/fast"))
        .respond_with(ResponseTemplate::new(403))
        .mount(&mock)
        .await;
    Mock::given(method("GET"))
        .and(path("/render"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("content-type", "text/html")
                .set_body_string("<html><title>Just a moment...</title></html>"),
        )
        .mount(&mock)
        .await;

    reset_state();
    set_sidecar_base(&mock.uri());

    let err = fetch_html_with_fallback(
        &format!("{}/fast", mock.uri()),
        "#content",
        &client,
        false,
        None,
        ValidateMode::Content,
    )
    .await
    .expect_err("兩條路徑都失敗時應回傳錯誤");

    assert!(err.contains("Fast Path 失敗"), "err={err}");
    assert!(err.contains("Sidecar 失敗"), "err={err}");
    assert!(SidecarState::global().snapshot().total_failures >= 1);

    // 還原預設位址，避免影響同進程其他測試
    set_sidecar_base("http://127.0.0.1:3001");
    reset_state();
}

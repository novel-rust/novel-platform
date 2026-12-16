//! 「猜你喜歡」推薦打分。
//!
//! 對應 `doc/小說網站ForYou推薦系統.md` 的混合推薦架構：
//! - 內容相似度：加權 Jaccard 標籤相似度 + 分類匹配 + 作者匹配
//! - 行為權重：加入書架 5、閱讀進度過半 3、其餘閱讀 1，並套用 30 天半衰期
//! - 熱度與新鮮度校正：全站熱度正規化 + 新書曝光加成
//!
//! 本模組刻意保持純函式（無 DB、無 async、無時間查詢），召回與快取留在
//! handler，訊號年齡由 SQL 以 `julianday` 算出後傳入，因此排序邏輯可直接
//! 以單元測試驗證。

use std::collections::{HashMap, HashSet};

/// 加入書架的行為權重。
pub const SHELF_WEIGHT: f64 = 5.0;
/// 閱讀進度超過 50% 的行為權重。
pub const READ_DEEP_WEIGHT: f64 = 3.0;
/// 有閱讀紀錄但進度未過半的行為權重。
pub const READ_WEAK_WEIGHT: f64 = 1.0;

/// 時間衰減半衰期（天）。
const DECAY_HALF_LIFE_DAYS: f64 = 30.0;
/// 衰減下限，避免久遠行為完全歸零。
const DECAY_FLOOR: f64 = 0.05;

/// 精排權重（與文件一致，三項總和 1.0）。
const TAG_SIM_WEIGHT: f64 = 0.5;
const AUTHOR_WEIGHT: f64 = 0.3;
const HOT_WEIGHT: f64 = 0.2;

/// 分類匹配在「相似度」項中的加成（分類本身也是標籤，故併入相似度而非另立一項）。
const CATEGORY_BONUS: f64 = 0.2;

/// 新書曝光加權上限，30 天內線性遞減。
const FRESHNESS_BOOST: f64 = 0.1;
const FRESHNESS_DAYS: f64 = 30.0;

/// 同一作者最多入選本數（避免 0.3 作者權重造成整排同作者）。
const MAX_PER_AUTHOR: usize = 2;

/// 已衰減的行為訊號。
#[derive(Debug, Clone, Copy)]
pub struct BehaviorSignal {
    pub book_id: i32,
    /// 已乘上時間衰減的最終權重。
    pub weight: f64,
}

/// 畫像用的書籍特徵。
#[derive(Debug, Clone)]
pub struct ProfileBook {
    pub book_id: i32,
    pub author: String,
    pub category: Option<String>,
    pub tags: Vec<String>,
}

/// 候選書特徵。
#[derive(Debug, Clone)]
pub struct CandidateBook {
    pub book_id: i32,
    pub author: String,
    pub category: Option<String>,
    pub tags: Vec<String>,
    pub views: i64,
    pub favorites: i64,
    pub votes: i64,
    /// 距今幾天（用 `updated_at` 近似新鮮度）。
    pub age_days: f64,
}

/// 使用者短期畫像。
#[derive(Debug, Default, Clone)]
pub struct UserProfile {
    /// 標籤 → 累積權重
    pub tag_weights: HashMap<String, f64>,
    /// 作者（小寫正規化）→ 累積權重
    pub authors: HashMap<String, f64>,
    /// 分類 → 累積權重
    pub categories: HashMap<String, f64>,
    /// 全部訊號權重總和（同時作為標籤聯集的分母基準）
    pub total_weight: f64,
}

impl UserProfile {
    /// 沒有任何可用畫像（冷啟動）。
    pub fn is_empty(&self) -> bool {
        self.total_weight <= 0.0 || self.tag_weights.is_empty()
    }
}

/// 時間衰減：30 天半衰期，最低保留 5%。
pub fn decay_factor(age_days: f64) -> f64 {
    let days = if age_days.is_finite() {
        age_days.max(0.0)
    } else {
        0.0
    };
    0.5_f64.powf(days / DECAY_HALF_LIFE_DAYS).max(DECAY_FLOOR)
}

/// 閱讀訊號權重（progress 0–100）。
pub fn read_signal_weight(progress: i32, age_days: f64) -> f64 {
    let base = if progress > 50 {
        READ_DEEP_WEIGHT
    } else {
        READ_WEAK_WEIGHT
    };
    base * decay_factor(age_days)
}

/// 書架訊號權重。
pub fn shelf_signal_weight(age_days: f64) -> f64 {
    SHELF_WEIGHT * decay_factor(age_days)
}

fn normalize_tags(tags: &[String]) -> HashSet<String> {
    tags.iter()
        .map(|tag| tag.trim().to_string())
        .filter(|tag| !tag.is_empty())
        .collect()
}

fn normalize_name(value: &str) -> String {
    value.trim().to_lowercase()
}

/// 由訊號與書籍特徵建立畫像；找不到特徵的訊號會被忽略（書籍已刪除／隱藏）。
pub fn build_profile(signals: &[BehaviorSignal], books: &[ProfileBook]) -> UserProfile {
    let by_id: HashMap<i32, &ProfileBook> = books.iter().map(|book| (book.book_id, book)).collect();
    let mut profile = UserProfile::default();

    for signal in signals {
        if !signal.weight.is_finite() || signal.weight <= 0.0 {
            continue;
        }
        let Some(book) = by_id.get(&signal.book_id) else {
            continue;
        };

        profile.total_weight += signal.weight;
        for tag in normalize_tags(&book.tags) {
            *profile.tag_weights.entry(tag).or_insert(0.0) += signal.weight;
        }

        let author = normalize_name(&book.author);
        if !author.is_empty() {
            *profile.authors.entry(author).or_insert(0.0) += signal.weight;
        }

        if let Some(category) = book
            .category
            .as_deref()
            .map(str::trim)
            .filter(|category| !category.is_empty())
        {
            *profile.categories.entry(category.to_string()).or_insert(0.0) += signal.weight;
        }
    }

    profile
}

/// 加權 Jaccard：交集是候選標籤在畫像中的權重總和，
/// 聯集是畫像總權重加上「畫像沒有的候選標籤」各 1.0。
pub fn tag_similarity(profile: &UserProfile, candidate_tags: &[String]) -> f64 {
    if profile.total_weight <= 0.0 {
        return 0.0;
    }

    let mut intersection = 0.0;
    let mut unseen = 0.0;
    for tag in normalize_tags(candidate_tags) {
        match profile.tag_weights.get(&tag) {
            Some(weight) if *weight > 0.0 => intersection += weight,
            _ => unseen += 1.0,
        }
    }

    let union = profile.total_weight + unseen;
    if union <= 0.0 {
        0.0
    } else {
        (intersection / union).clamp(0.0, 1.0)
    }
}

/// 熱度分數：收藏與推薦比瀏覽更重，取 `ln(1 + x)` 壓縮長尾。
pub fn hot_score(views: i64, favorites: i64, votes: i64) -> f64 {
    let raw = views.max(0) as f64 + 3.0 * favorites.max(0) as f64 + 5.0 * votes.max(0) as f64;
    (1.0 + raw).ln()
}

/// 新書曝光加成（30 天內線性遞減，超過則為 0）。
fn freshness_boost(age_days: f64) -> f64 {
    if !age_days.is_finite() || age_days < 0.0 || age_days >= FRESHNESS_DAYS {
        return 0.0;
    }
    FRESHNESS_BOOST * (1.0 - age_days / FRESHNESS_DAYS)
}

fn author_match(profile: &UserProfile, author: &str) -> f64 {
    let normalized = normalize_name(author);
    if !normalized.is_empty() && profile.authors.contains_key(&normalized) {
        1.0
    } else {
        0.0
    }
}

fn category_match(profile: &UserProfile, category: Option<&str>) -> f64 {
    match category.map(str::trim).filter(|value| !value.is_empty()) {
        Some(category) if profile.categories.contains_key(category) => 1.0,
        _ => 0.0,
    }
}

/// 單一候選書的最終分數（hot 需先以候選集合做 min-max 正規化）。
pub fn score_candidate(
    profile: &UserProfile,
    candidate: &CandidateBook,
    hot_min: f64,
    hot_max: f64,
) -> f64 {
    let similarity = (tag_similarity(profile, &candidate.tags)
        + CATEGORY_BONUS * category_match(profile, candidate.category.as_deref()))
    .clamp(0.0, 1.0);

    let hot = hot_score(candidate.views, candidate.favorites, candidate.votes);
    let hot_normalized = if hot_max > hot_min {
        ((hot - hot_min) / (hot_max - hot_min)).clamp(0.0, 1.0)
    } else {
        0.5
    };

    TAG_SIM_WEIGHT * similarity
        + AUTHOR_WEIGHT * author_match(profile, &candidate.author)
        + HOT_WEIGHT * hot_normalized
        + freshness_boost(candidate.age_days)
}

/// 精排並回傳書籍 id（已排序、已套用同作者上限）。
pub fn rank_candidates(
    profile: &UserProfile,
    candidates: &[CandidateBook],
    limit: usize,
) -> Vec<i32> {
    if candidates.is_empty() || limit == 0 {
        return Vec::new();
    }

    let hots: Vec<f64> = candidates
        .iter()
        .map(|candidate| hot_score(candidate.views, candidate.favorites, candidate.votes))
        .collect();
    let hot_min = hots.iter().copied().fold(f64::INFINITY, f64::min);
    let hot_max = hots.iter().copied().fold(f64::NEG_INFINITY, f64::max);

    let mut scored: Vec<(usize, f64)> = candidates
        .iter()
        .enumerate()
        .map(|(index, candidate)| {
            (
                index,
                score_candidate(profile, candidate, hot_min, hot_max),
            )
        })
        .collect();

    // 分數高者在前；同分以 book_id 穩定排序（SQLite id 遞增，較新的書優先）。
    scored.sort_by(|a, b| {
        b.1.total_cmp(&a.1)
            .then_with(|| candidates[b.0].book_id.cmp(&candidates[a.0].book_id))
    });

    let mut picked = Vec::with_capacity(limit);
    let mut deferred = Vec::new();
    let mut per_author: HashMap<String, usize> = HashMap::new();

    for (index, _score) in scored {
        let author = normalize_name(&candidates[index].author);
        if !author.is_empty() {
            let count = per_author.get(&author).copied().unwrap_or(0);
            if count >= MAX_PER_AUTHOR {
                deferred.push(index);
                continue;
            }
            per_author.insert(author, count + 1);
        }

        picked.push(candidates[index].book_id);
        if picked.len() >= limit {
            return picked;
        }
    }

    // 候選不足時才放寬同作者上限。
    for index in deferred {
        if picked.len() >= limit {
            break;
        }
        picked.push(candidates[index].book_id);
    }

    picked
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile_book(id: i32, author: &str, category: &str, tags: &[&str]) -> ProfileBook {
        ProfileBook {
            book_id: id,
            author: author.to_string(),
            category: Some(category.to_string()),
            tags: tags.iter().map(|tag| tag.to_string()).collect(),
        }
    }

    fn candidate(id: i32, author: &str, category: &str, tags: &[&str], views: i64) -> CandidateBook {
        CandidateBook {
            book_id: id,
            author: author.to_string(),
            category: Some(category.to_string()),
            tags: tags.iter().map(|tag| tag.to_string()).collect(),
            views,
            favorites: 0,
            votes: 0,
            age_days: 365.0,
        }
    }

    #[test]
    fn decay_halves_after_one_half_life() {
        let fresh = decay_factor(0.0);
        let month = decay_factor(30.0);
        assert!((fresh - 1.0).abs() < 1e-9);
        assert!((month - 0.5).abs() < 1e-9);
        // 負值與非有限值皆視為 0 天
        assert!((decay_factor(-5.0) - 1.0).abs() < 1e-9);
        assert!((decay_factor(f64::NAN) - 1.0).abs() < 1e-9);
    }

    #[test]
    fn decay_never_drops_below_floor() {
        assert!((decay_factor(3650.0) - DECAY_FLOOR).abs() < 1e-9);
    }

    #[test]
    fn read_weight_uses_progress_threshold() {
        assert!((read_signal_weight(51, 0.0) - READ_DEEP_WEIGHT).abs() < 1e-9);
        assert!((read_signal_weight(50, 0.0) - READ_WEAK_WEIGHT).abs() < 1e-9);
    }

    #[test]
    fn profile_aggregates_tags_with_decay() {
        let books = vec![
            profile_book(1, "作者甲", "仙俠", &["修仙", "爽文"]),
            profile_book(2, "作者乙", "都市", &["都市", "爽文"]),
        ];
        let signals = vec![
            BehaviorSignal {
                book_id: 1,
                weight: shelf_signal_weight(0.0),
            },
            BehaviorSignal {
                book_id: 2,
                weight: read_signal_weight(30, 30.0),
            },
        ];
        let profile = build_profile(&signals, &books);
        assert!((profile.total_weight - (5.0 + 0.5)).abs() < 1e-9);
        // 「爽文」同時出現在兩本書
        let refresh = profile.tag_weights.get("爽文").copied().unwrap_or_default();
        assert!((refresh - (5.0 + 0.5)).abs() < 1e-9);
        assert!(profile.authors.contains_key("作者甲"));
        assert!(profile.categories.contains_key("仙俠"));
    }

    #[test]
    fn profile_ignores_unknown_books() {
        let profile = build_profile(
            &[BehaviorSignal {
                book_id: 99,
                weight: 5.0,
            }],
            &[],
        );
        assert!(profile.is_empty());
    }

    #[test]
    fn identical_tags_give_full_similarity() {
        let books = vec![profile_book(1, "作者甲", "仙俠", &["修仙", "爽文"])];
        let profile = build_profile(
            &[BehaviorSignal {
                book_id: 1,
                weight: 5.0,
            }],
            &books,
        );
        let similarity = tag_similarity(&profile, &["修仙".to_string(), "爽文".to_string()]);
        assert!((similarity - 1.0).abs() < 1e-9);
    }

    #[test]
    fn disjoint_tags_give_zero_similarity() {
        let books = vec![profile_book(1, "作者甲", "仙俠", &["修仙"])];
        let profile = build_profile(
            &[BehaviorSignal {
                book_id: 1,
                weight: 5.0,
            }],
            &books,
        );
        let similarity = tag_similarity(&profile, &["商戰".to_string(), "諜戰".to_string()]);
        assert!(similarity < 1e-9);
    }

    #[test]
    fn ranking_prefers_tag_match_over_hot_only_book() {
        let books = vec![profile_book(1, "作者甲", "仙俠", &["修仙", "爽文"])];
        let profile = build_profile(
            &[BehaviorSignal {
                book_id: 1,
                weight: 5.0,
            }],
            &books,
        );
        let candidates = vec![
            candidate(10, "路人甲", "都市", &["都市"], 1_000_000),
            candidate(11, "路人乙", "仙俠", &["修仙", "爽文"], 10),
        ];
        let ranked = rank_candidates(&profile, &candidates, 2);
        assert_eq!(ranked, vec![11, 10]);
    }

    #[test]
    fn ranking_rewards_same_author() {
        let books = vec![profile_book(1, "作者甲", "仙俠", &["修仙"])];
        let profile = build_profile(
            &[BehaviorSignal {
                book_id: 1,
                weight: 5.0,
            }],
            &books,
        );
        let candidates = vec![
            candidate(20, "作者乙", "仙俠", &["修仙"], 10),
            candidate(21, "作者甲", "仙俠", &["修仙"], 10),
        ];
        let ranked = rank_candidates(&profile, &candidates, 2);
        assert_eq!(ranked[0], 21);
    }

    #[test]
    fn ranking_caps_same_author_until_candidates_run_out() {
        let books = vec![profile_book(1, "作者甲", "仙俠", &["修仙"])];
        let profile = build_profile(
            &[BehaviorSignal {
                book_id: 1,
                weight: 5.0,
            }],
            &books,
        );
        let candidates = vec![
            candidate(30, "同一人", "仙俠", &["修仙"], 100),
            candidate(31, "同一人", "仙俠", &["修仙"], 90),
            candidate(32, "同一人", "仙俠", &["修仙"], 80),
            candidate(33, "另一人", "仙俠", &["修仙"], 1),
        ];
        let ranked = rank_candidates(&profile, &candidates, 3);
        let same_author_count = ranked.iter().filter(|id| (30..=32).contains(*id)).count();
        assert_eq!(same_author_count, 2);
        assert!(ranked.contains(&33));
    }

    #[test]
    fn cold_profile_still_returns_hot_order() {
        let profile = UserProfile::default();
        let candidates = vec![
            candidate(40, "甲", "都市", &["都市"], 100),
            candidate(41, "乙", "都市", &["都市"], 500),
        ];
        let ranked = rank_candidates(&profile, &candidates, 2);
        assert_eq!(ranked, vec![41, 40]);
    }

    #[test]
    fn fresh_books_get_boost() {
        let profile = UserProfile::default();
        let mut fresh = candidate(50, "甲", "都市", &["都市"], 100);
        fresh.age_days = 0.0;
        let stale = candidate(51, "乙", "都市", &["都市"], 100);
        let fresh_score = score_candidate(&profile, &fresh, 0.0, 1.0);
        let stale_score = score_candidate(&profile, &stale, 0.0, 1.0);
        assert!(fresh_score > stale_score);
    }
}

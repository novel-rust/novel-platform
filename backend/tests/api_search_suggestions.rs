//! 導航欄搜尋推薦詞整合測試
//!
//! - 前一日無搜尋資料時，以隨機書名補足 10 條
//! - 同一天重複請求使用 Moka 快取，結果一致

use actix_web::{test, web, App};
use novel_backend::handlers::configure_api_routes;
use novel_backend::AppState;
use serde_json::Value;

macro_rules! test_state {
    () => {{
        let dir = std::env::temp_dir().join(format!("novel-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).expect("create temp dir");
        AppState::init_with_paths(
            dir.join("novel.db").to_str().unwrap(),
            dir.join("redb_db").to_str().unwrap(),
            dir.join("book.dat").to_str().unwrap(),
            dir.join("zstd_dict.bin").to_str().unwrap(),
        )
        .await
        .expect("init test AppState")
    }};
}

#[actix_web::test]
async fn search_suggestions_fill_to_ten_and_are_cached() {
    let state = test_state!();

    // 預先寫入「前一日」的搜尋統計：5 個關鍵字，次數遞減
    let yesterday = {
        use chrono::{Duration, FixedOffset, Utc};
        let cst = FixedOffset::east_opt(8 * 3600).unwrap();
        (Utc::now() + Duration::days(-1))
            .with_timezone(&cst)
            .format("%Y-%m-%d")
            .to_string()
    };
    let redb = state.redb.clone();
    {
        let repos = novel_backend::kv::KvRepos::new(&redb);
        for (idx, keyword) in ["熱門甲", "熱門乙", "熱門丙", "熱門丁", "熱門戊"]
            .iter()
            .enumerate()
        {
            for _ in 0..(10 - idx) {
                repos.search_stats.increment(&yesterday, keyword).unwrap();
            }
        }
    }

    let srv = test::init_service(
        App::new()
            .app_data(web::Data::new(state))
            .configure(configure_api_routes),
    )
    .await;

    // 建立管理員與 12 本書（讓隨機補足有足夠書名）
    let req = test::TestRequest::post()
        .uri("/api/auth/register")
        .set_json(serde_json::json!({
            "username": "suggestadmin", "password": "{{SECRET_sugg8k2p}}",
        }))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    let body = test::read_body(resp).await;
    let token = serde_json::from_slice::<Value>(&body).unwrap()["token"]
        .as_str()
        .unwrap()
        .to_string();
    let auth = ("Authorization", format!("Bearer {token}"));

    for i in 1..=12 {
        let req = test::TestRequest::post()
            .uri("/api/books")
            .insert_header(auth.clone())
            .set_json(serde_json::json!({
                "title": format!("推薦詞測試書{i}"),
                "author": "測試作者",
                "status": "ongoing",
            }))
            .to_request();
        let resp = test::call_service(&srv, req).await;
        assert_eq!(resp.status(), 201);
    }

    let req = test::TestRequest::get()
        .uri("/api/reader/search/suggestions")
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 200);
    let body = test::read_body(resp).await;
    let first: Value = serde_json::from_slice(&body).unwrap();
    let items = first["items"].as_array().unwrap();
    assert_eq!(items.len(), 10);
    // 前 5 名為前一日實際搜尋關鍵字（依次數排序）
    let keywords: Vec<&str> = items[..5]
        .iter()
        .map(|v| v.as_str().unwrap_or(""))
        .collect();
    assert_eq!(
        keywords,
        vec!["熱門甲", "熱門乙", "熱門丙", "熱門丁", "熱門戊"]
    );
    let mut unique = items.clone();
    unique.sort_by_key(|v| v.as_str().unwrap_or("").to_string());
    unique.dedup();
    assert_eq!(unique.len(), 10, "推薦詞不得重複");

    // 第二次請求應命中 Moka，回傳相同清單
    let req = test::TestRequest::get()
        .uri("/api/reader/search/suggestions")
        .to_request();
    let resp = test::call_service(&srv, req).await;
    let body = test::read_body(resp).await;
    let second: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(first, second);
}

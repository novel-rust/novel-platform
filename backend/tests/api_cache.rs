//! C-02：快取命中不查 DB（預先植入哨兵資料，GET 應回傳哨兵而非空 DB 結果）

use actix_web::{test, web, App};
use novel_backend::cache::{books_list_key, rankings_key};
use novel_backend::handlers::configure_api_routes;
use novel_backend::AppState;
use serde_json::Value;

#[actix_web::test]
async fn test_cache_hit_skips_db() {
    let dir = std::env::temp_dir().join(format!("novel-test-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).expect("create temp dir");
    let state = AppState::init_with_paths(
        dir.join("novel.db").to_str().unwrap(),
        dir.join("redb_db").to_str().unwrap(),
        dir.join("book.dat").to_str().unwrap(),
        dir.join("zstd_dict.bin").to_str().unwrap(),
    )
    .await
    .expect("init test AppState");

    // 預先植入哨兵快取（DB 為空，若查 DB 只會回空陣列）
    state
        .cache
        .set_hot_books(
            &books_list_key(None, 20, 0),
            serde_json::json!([{"id": 999, "title": "CACHE-HIT"}]).to_string(),
        )
        .await;
    state
        .cache
        .set_hot_books(
            &rankings_key("weekly"),
            serde_json::json!([
                {"rank": 1, "id": 999, "title": "CACHE-RANK"},
                {"rank": 2, "id": 998, "title": "CACHE-RANK2"},
            ])
            .to_string(),
        )
        .await;

    let srv = test::init_service(
        App::new()
            .app_data(web::Data::new(state))
            .configure(configure_api_routes),
    )
    .await;

    // 書籍列表命中快取
    let req = test::TestRequest::get().uri("/api/books?limit=20&offset=0").to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 200);
    let body = test::read_body(resp).await;
    let json: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(json[0]["title"], "CACHE-HIT");

    // 排行榜命中快取（含 limit 切片）
    let req = test::TestRequest::get().uri("/api/rankings?type=weekly&limit=1").to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 200);
    let body = test::read_body(resp).await;
    let json: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(json.as_array().unwrap().len(), 1, "limit slicing should apply on cache hit");
    assert_eq!(json[0]["title"], "CACHE-RANK");
}

/// C-03：未命中回填快取；書籍異動後失效，後續讀取反映新資料。
#[actix_web::test]
async fn test_writeback_and_invalidation() {
    let dir = std::env::temp_dir().join(format!("novel-test-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).expect("create temp dir");
    let state = AppState::init_with_paths(
        dir.join("novel.db").to_str().unwrap(),
        dir.join("redb_db").to_str().unwrap(),
        dir.join("book.dat").to_str().unwrap(),
        dir.join("zstd_dict.bin").to_str().unwrap(),
    )
    .await
    .expect("init test AppState");
    let srv = test::init_service(
        App::new()
            .app_data(web::Data::new(state))
            .configure(configure_api_routes),
    )
    .await;

    // 註冊取得 token
    let req = test::TestRequest::post()
        .uri("/api/auth/register")
        .set_json(serde_json::json!({
            "username": "tester", "password": "secret123",
        }))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    let body = test::read_body(resp).await;
    let token = serde_json::from_slice::<Value>(&body).unwrap()["token"]
        .as_str()
        .unwrap()
        .to_string();
    let auth = ("Authorization", format!("Bearer {token}"));

    // 第一次讀取（未命中）→ 空陣列並回填快取
    let req = test::TestRequest::get().uri("/api/books?limit=20&offset=0").to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 200);
    let body = test::read_body(resp).await;
    assert_eq!(serde_json::from_slice::<Value>(&body).unwrap(), serde_json::json!([]));

    // 新增書籍（經 API，應失效快取）
    let req = test::TestRequest::post()
        .uri("/api/books")
        .insert_header(auth.clone())
        .set_json(serde_json::json!({
            "title": "新書", "author": "a", "status": "ongoing",
        }))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 201);

    // 再次讀取應含新書（輪詢因應連線池可見性）
    let mut found = false;
    for _ in 0..20 {
        let req = test::TestRequest::get().uri("/api/books?limit=20&offset=0").to_request();
        let resp = test::call_service(&srv, req).await;
        let body = test::read_body(resp).await;
        let json: Value = serde_json::from_slice(&body).unwrap();
        if json.as_array().map(|a| a.iter().any(|b| b["title"] == "新書")).unwrap_or(false) {
            found = true;
            break;
        }
    }
    assert!(found, "book list should reflect new book after invalidation");
}

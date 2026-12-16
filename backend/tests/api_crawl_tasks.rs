//! 爬蟲任務清除 API 測試
//!
//! `DELETE /api/admin/crawl/tasks` 只清除已完成（success）與失敗（failed）任務，
//! 排隊中（queued）與執行中（running）任務必須保留。

use actix_web::{test, web, App};
use novel_backend::handlers::configure_api_routes;
use novel_backend::AppState;
use serde_json::Value;

#[actix_web::test]
async fn clear_tasks_keeps_queued_and_running() {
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
    let db = state.db.clone();

    let srv = test::init_service(
        App::new()
            .app_data(web::Data::new(state))
            .configure(configure_api_routes),
    )
    .await;

    // 註冊管理員取得 token
    let req = test::TestRequest::post()
        .uri("/api/auth/register")
        .set_json(serde_json::json!({
            "username": "taskadmin", "password": "secret123",
        }))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert!(resp.status().is_success());
    let body = test::read_body(resp).await;
    let token = serde_json::from_slice::<Value>(&body).unwrap()["token"]
        .as_str()
        .unwrap()
        .to_string();
    let auth = ("Authorization", format!("Bearer {token}"));

    // 建立四種狀態的任務
    for status in ["queued", "running", "success", "failed"] {
        sqlx::query(
            "INSERT INTO crawl_tasks (book_id, chapter_index, target_url, content_selector, status, task_type)
             VALUES (1, 1, 'https://example.com/chapter/1', '#content', ?1, 'chapter')",
        )
        .bind(status)
        .execute(&db)
        .await
        .expect("insert crawl task");
    }

    // 未登入 → 401
    let req = test::TestRequest::delete()
        .uri("/api/admin/crawl/tasks")
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 401);

    // 登入後清除 → 只刪 success + failed
    let req = test::TestRequest::delete()
        .uri("/api/admin/crawl/tasks")
        .insert_header(auth.clone())
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 200);
    let body = test::read_body(resp).await;
    let json: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(json["deleted"], 2);

    // 剩餘任務只有 queued / running
    let remaining: Vec<String> =
        sqlx::query_scalar("SELECT status FROM crawl_tasks ORDER BY id")
            .fetch_all(&db)
            .await
            .expect("query remaining tasks");
    assert_eq!(remaining, vec!["queued", "running"]);

    // 任務列表只回傳剩餘兩筆
    let req = test::TestRequest::get()
        .uri("/api/admin/crawl/tasks")
        .insert_header(auth)
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 200);
    let body = test::read_body(resp).await;
    let json: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(json["total"], 2);
}

#[actix_web::test]
async fn concurrency_setting_roundtrip_and_validation() {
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
    let db = state.db.clone();
    let manager = state.crawler_manager.clone();

    let srv = test::init_service(
        App::new()
            .app_data(web::Data::new(state))
            .configure(configure_api_routes),
    )
    .await;

    let req = test::TestRequest::post()
        .uri("/api/auth/register")
        .set_json(serde_json::json!({
            "username": "concurrencyadmin", "password": "secret123",
        }))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert!(resp.status().is_success());
    let body = test::read_body(resp).await;
    let token = serde_json::from_slice::<Value>(&body).unwrap()["token"]
        .as_str()
        .unwrap()
        .to_string();
    let auth = ("Authorization", format!("Bearer {token}"));

    // 預設值 8，範圍 1–32
    let req = test::TestRequest::get()
        .uri("/api/admin/crawl/concurrency")
        .insert_header(auth.clone())
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 200);
    let body = test::read_body(resp).await;
    let json: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(json["concurrency"], 8);
    assert_eq!(json["min"], 1);
    assert_eq!(json["max"], 32);

    // 更新為 3，並持久化到 settings
    let req = test::TestRequest::put()
        .uri("/api/admin/crawl/concurrency")
        .insert_header(auth.clone())
        .set_json(serde_json::json!({ "concurrency": 3 }))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 200);
    let body = test::read_body(resp).await;
    let json: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(json["concurrency"], 3);
    assert_eq!(manager.concurrency(), 3);

    let setting: Option<String> = sqlx::query_scalar(
        "SELECT value FROM settings WHERE key = 'crawler_concurrency'",
    )
    .fetch_optional(&db)
    .await
    .expect("query setting");
    assert_eq!(setting.as_deref(), Some("3"));

    // 超出範圍 → 400
    for invalid in [0, 33] {
        let req = test::TestRequest::put()
            .uri("/api/admin/crawl/concurrency")
            .insert_header(auth.clone())
            .set_json(serde_json::json!({ "concurrency": invalid }))
            .to_request();
        let resp = test::call_service(&srv, req).await;
        assert_eq!(resp.status(), 400, "concurrency={invalid} should be rejected");
    }
    // 失敗的更新不應改變目前值
    assert_eq!(manager.concurrency(), 3);
}

#[actix_web::test]
async fn retry_failed_task_requeues_and_validates_state() {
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
    let db = state.db.clone();

    let srv = test::init_service(
        App::new()
            .app_data(web::Data::new(state))
            .configure(configure_api_routes),
    )
    .await;

    let req = test::TestRequest::post()
        .uri("/api/auth/register")
        .set_json(serde_json::json!({
            "username": "retryadmin", "password": "secret123",
        }))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert!(resp.status().is_success());
    let body = test::read_body(resp).await;
    let token = serde_json::from_slice::<Value>(&body).unwrap()["token"]
        .as_str()
        .unwrap()
        .to_string();
    let auth = ("Authorization", format!("Bearer {token}"));

    let failed_id: i32 = sqlx::query_scalar(
        "INSERT INTO crawl_tasks (book_id, chapter_index, target_url, content_selector, status, task_type, error_message)
         VALUES (1, 1, 'http://127.0.0.1:1/c1', '#content', 'failed', 'chapter', 'boom') RETURNING id",
    )
    .fetch_one(&db)
    .await
    .expect("insert failed task");
    let queued_id: i32 = sqlx::query_scalar(
        "INSERT INTO crawl_tasks (book_id, chapter_index, target_url, content_selector, status, task_type)
         VALUES (1, 2, 'http://127.0.0.1:1/c2', '#content', 'queued', 'chapter') RETURNING id",
    )
    .fetch_one(&db)
    .await
    .expect("insert queued task");
    let list_id: i32 = sqlx::query_scalar(
        "INSERT INTO crawl_tasks (book_id, chapter_index, target_url, content_selector, status, task_type)
         VALUES (1, 0, 'http://127.0.0.1:1/list', '#content', 'failed', 'list') RETURNING id",
    )
    .fetch_one(&db)
    .await
    .expect("insert list task");

    // 失敗的 chapter 任務可重試
    let req = test::TestRequest::post()
        .uri(&format!("/api/admin/crawl/tasks/{failed_id}/retry"))
        .insert_header(auth.clone())
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 200);
    let body = test::read_body(resp).await;
    let json: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(json["retried"], true);
    assert_eq!(json["task_id"], failed_id);
    assert_eq!(json["status"], "queued");

    // 非 failed 任務 → 409
    let req = test::TestRequest::post()
        .uri(&format!("/api/admin/crawl/tasks/{queued_id}/retry"))
        .insert_header(auth.clone())
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 409);

    // 無 crawl_book_id 的 list 任務缺少 list_selector → 400
    let req = test::TestRequest::post()
        .uri(&format!("/api/admin/crawl/tasks/{list_id}/retry"))
        .insert_header(auth.clone())
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 400);

    // 不存在的任務 → 404
    let req = test::TestRequest::post()
        .uri("/api/admin/crawl/tasks/999999/retry")
        .insert_header(auth)
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 404);
}

//! 自動排程器（Scheduler）集成測試
//!
//! 語義：`crawl_interval` 是「本書目前所有章節爬完後，下次回來檢查新章節」的間隔。
//! Scheduler 會為每本到期的書啟動一個 book session（BatchCrawler），
//! session 完成後才寫入 `next_crawl_at`。

use actix_web::{test, web, App};
use novel_backend::crawler::fetcher::set_sidecar_base;
use novel_backend::crawler::sidecar::SidecarState;
use novel_backend::handlers::configure_api_routes;
use novel_backend::AppState;
use serde_json::Value;
use tokio::time::{sleep, Duration};

/// 測試時停用 Sidecar 並指向不存在的埠，避免外部網路與長時間等待
fn isolate_sidecar() {
    set_sidecar_base("http://127.0.0.1:1");
    SidecarState::global().set_enabled(false);
}

#[actix_web::test]
async fn test_scheduler_starts_book_session_and_sets_next_crawl_at() {
    isolate_sidecar();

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
            .app_data(web::Data::new(state.clone()))
            .configure(configure_api_routes),
    )
    .await;

    let req = test::TestRequest::post()
        .uri("/api/auth/register")
        .set_json(serde_json::json!({
            "username": format!("sched_{}", uuid::Uuid::new_v4()),
            "password": "secret123",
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

    // 來源網站（content_selector 等不影響本次失敗路徑）
    sqlx::query(
        "INSERT INTO crawl_sources (id, name, base_url, content_selector, list_selector, is_enabled, use_sidecar, referer_mode, created_at, updated_at)
         VALUES (1, 'Test Source', 'http://127.0.0.1:1', '#content', 'a.chapter', 1, 0, 'list', datetime('now'), datetime('now'))",
    )
    .execute(&db)
    .await
    .expect("insert crawl_source");

    // 書籍與章節
    let book = sqlx::query(
        "INSERT INTO books (title, author, status) VALUES ('Scheduler Test Book', 'tester', 'ongoing')",
    )
    .execute(&db)
    .await
    .expect("insert book");
    let book_id = book.last_insert_rowid();

    sqlx::query(
        "INSERT INTO chapters (book_id, chapter_num, chapter_title) VALUES (?1, 1, '第一章')",
    )
    .bind(book_id)
    .execute(&db)
    .await
    .expect("insert chapter");

    // 已到期的 crawl_book；source_book_url 指向不可達位址，讓 session 快速失敗
    let past = chrono::Utc::now() - chrono::Duration::hours(2);
    let crawl_book = sqlx::query_as::<_, novel_backend::db::models::CrawlBook>(
        "INSERT INTO crawl_books (book_id, source_id, source_book_id, source_book_url, start_chapter_title, end_chapter_title, is_enabled, crawl_interval, next_crawl_at, last_crawled_chapter_num, crawl_count, created_at, updated_at)
         VALUES (?1, 1, 'test_source_001', 'http://127.0.0.1:1/book/1', NULL, NULL, 1, '2H', ?2, 0, 0, datetime('now'), datetime('now'))
         RETURNING *",
    )
    .bind(book_id)
    .bind(past.to_rfc3339())
    .fetch_one(&db)
    .await
    .expect("insert crawl_book");

    // 啟用排程器，透過 API 觸發掃描
    state.scheduler.set_enabled(true);

    let req = test::TestRequest::post()
        .uri("/api/admin/crawl/scheduler/scan")
        .insert_header(auth.clone())
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 200);
    let body = test::read_body(resp).await;
    let json: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(json["submitted"], 1, "should start exactly 1 book session");

    // session 在背景執行；輪詢直到 next_crawl_at 被更新為未來時間
    let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
    let mut updated_next: Option<String> = None;
    loop {
        let value: Option<String> =
            sqlx::query_scalar("SELECT next_crawl_at FROM crawl_books WHERE id = ?1")
                .bind(crawl_book.id)
                .fetch_one(&db)
                .await
                .expect("query next_crawl_at");

        if let Some(value) = value {
            if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(&value) {
                if dt.with_timezone(&chrono::Utc) > chrono::Utc::now() {
                    updated_next = Some(value);
                    break;
                }
            }
        }

        if tokio::time::Instant::now() >= deadline {
            break;
        }
        sleep(Duration::from_millis(200)).await;
    }

    let updated_next = updated_next.expect("next_crawl_at should be updated to a future time");
    let next_dt = chrono::DateTime::parse_from_rfc3339(&updated_next).unwrap();
    let diff_secs = (next_dt.with_timezone(&chrono::Utc) - chrono::Utc::now()).num_seconds();
    // session 失敗時會使用 30 分鐘重試；成功時使用 crawl_interval（2H）
    assert!(
        (diff_secs > 1500 && diff_secs < 1900) || (diff_secs > 3500 && diff_secs < 7300),
        "next_crawl_at should be ~30min (failure retry) or ~2H (success), diff={diff_secs}"
    );

    // 方案 B：排程器改為提交 list 任務，由兩階段流程建立章節記錄
    let task: Option<(String, i32)> = sqlx::query_as(
        "SELECT task_type, chapter_index FROM crawl_tasks ORDER BY id DESC LIMIT 1",
    )
    .fetch_optional(&db)
    .await
    .expect("query crawl_tasks");
    let (task_type, chapter_index) = task.expect("scheduler should submit a list task");
    assert_eq!(task_type, "list", "scheduler should submit a list task");
    assert_eq!(chapter_index, 0, "list task chapter_index should be 0");

    println!(
        "[Scheduler E2E] PASS: book session started, next_crawl_at in ~{}s",
        diff_secs
    );
}

#[actix_web::test]
async fn test_scheduler_disabled_does_not_start_session() {
    isolate_sidecar();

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
            .app_data(web::Data::new(state.clone()))
            .configure(configure_api_routes),
    )
    .await;

    let req = test::TestRequest::post()
        .uri("/api/auth/register")
        .set_json(serde_json::json!({
            "username": format!("sched_{}", uuid::Uuid::new_v4()),
            "password": "secret123",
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

    sqlx::query(
        "INSERT INTO crawl_sources (id, name, base_url, content_selector, list_selector, is_enabled, use_sidecar, referer_mode, created_at, updated_at)
         VALUES (2, 'Test Source 2', 'http://127.0.0.1:1', '#content', 'a.chapter', 1, 0, 'list', datetime('now'), datetime('now'))",
    )
    .execute(&db)
    .await
    .expect("insert crawl_source");

    let book = sqlx::query(
        "INSERT INTO books (title, author, status) VALUES ('Scheduler Disabled Book', 'tester', 'ongoing')",
    )
    .execute(&db)
    .await
    .expect("insert book");
    let book_id = book.last_insert_rowid();

    let past = chrono::Utc::now() - chrono::Duration::hours(2);
    let crawl_book = sqlx::query_as::<_, novel_backend::db::models::CrawlBook>(
        "INSERT INTO crawl_books (book_id, source_id, source_book_id, source_book_url, start_chapter_title, end_chapter_title, is_enabled, crawl_interval, next_crawl_at, last_crawled_chapter_num, crawl_count, created_at, updated_at)
         VALUES (?1, 2, 'test_source_002', 'http://127.0.0.1:1/book/2', NULL, NULL, 1, '2H', ?2, 0, 0, datetime('now'), datetime('now'))
         RETURNING *",
    )
    .bind(book_id)
    .bind(past.to_rfc3339())
    .fetch_one(&db)
    .await
    .expect("insert crawl_book");

    // 先關閉排程器（排程器預設為啟用）
    let req = test::TestRequest::put()
        .uri("/api/admin/crawl/scheduler/toggle")
        .insert_header(auth.clone())
        .set_json(serde_json::json!({ "enabled": false }))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 200);

    // 排程器關閉時，觸發掃描應啟動 0 個 session
    let req = test::TestRequest::post()
        .uri("/api/admin/crawl/scheduler/scan")
        .insert_header(auth.clone())
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 200);
    let body = test::read_body(resp).await;
    let json: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(json["submitted"], 0, "should start 0 sessions when disabled");

    // next_crawl_at 應保持原本的過去時間，不被更新
    let next: Option<String> =
        sqlx::query_scalar("SELECT next_crawl_at FROM crawl_books WHERE id = ?1")
            .bind(crawl_book.id)
            .fetch_one(&db)
            .await
            .expect("query next_crawl_at");
    assert_eq!(next.as_deref(), Some(past.to_rfc3339().as_str()));

    println!("[Scheduler E2E] PASS: disabled scheduler starts 0 sessions");
}

#[actix_web::test]
async fn test_scheduler_status_api() {
    isolate_sidecar();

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
            .app_data(web::Data::new(state.clone()))
            .configure(configure_api_routes),
    )
    .await;

    let req = test::TestRequest::post()
        .uri("/api/auth/register")
        .set_json(serde_json::json!({
            "username": format!("sched_{}", uuid::Uuid::new_v4()),
            "password": "secret123",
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

    // 預設狀態：enabled
    let req = test::TestRequest::get()
        .uri("/api/admin/crawl/scheduler/status")
        .insert_header(auth.clone())
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 200);
    let body = test::read_body(resp).await;
    let json: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(json["enabled"], true, "should be enabled by default");
    assert_eq!(json["scan_interval_secs"], 60);
    assert!(json["max_chapters_per_session"].is_number());

    // 關閉
    let req = test::TestRequest::put()
        .uri("/api/admin/crawl/scheduler/toggle")
        .insert_header(auth.clone())
        .set_json(serde_json::json!({ "enabled": false }))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 200);
    let body = test::read_body(resp).await;
    let json: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(json["enabled"], false, "should be disabled after toggle off");

    // 再次查詢確認狀態
    let req = test::TestRequest::get()
        .uri("/api/admin/crawl/scheduler/status")
        .insert_header(auth.clone())
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 200);
    let body = test::read_body(resp).await;
    let json: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(json["enabled"], false, "should remain disabled after re-query");

    // 開啟
    let req = test::TestRequest::put()
        .uri("/api/admin/crawl/scheduler/toggle")
        .insert_header(auth.clone())
        .set_json(serde_json::json!({ "enabled": true }))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 200);
    let body = test::read_body(resp).await;
    let json: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(json["enabled"], true, "should be enabled after toggle");

    println!("[Scheduler E2E] PASS: status API toggle works");
}

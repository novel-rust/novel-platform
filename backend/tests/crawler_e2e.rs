//! Phase 3 端對端測試：
//! `POST /api/admin/crawl` → 背景 Worker 抓取 → 清洗/本地化 → `.dat` + SQLite。

use actix_web::{test, web, App};
use novel_backend::handlers::configure_api_routes;
use novel_backend::AppState;
use serde_json::Value;
use std::time::Duration;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn long_content_html() -> String {
    format!(
        "<html><body><div id=\"content\">{}</div></body></html>",
        "端對端測試的章節正文內容，長度必須超過五十字元才能通過反爬檢查。".repeat(3)
    )
}

#[actix_web::test]
async fn crawl_api_persists_dat_and_sqlite() {
    let dir = std::env::temp_dir().join(format!("novel-test-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).expect("create temp dir");

    let db_path = dir.join("novel.db");
    let dat_path = dir.join("book.dat");
    let dict_path = dir.join("zstd_dict.bin");

    let state = AppState::init_with_paths(
        db_path.to_str().unwrap(),
        dir.join("redb_db").to_str().unwrap(),
        dat_path.to_str().unwrap(),
        dict_path.to_str().unwrap(),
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

    // 管理員登入取得 token
    let req = test::TestRequest::post()
        .uri("/api/auth/register")
        .set_json(serde_json::json!({
            "username": "crawler_admin", "password": "secret123",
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

    // 建立書籍與章節列（Worker 會 UPDATE 既有章節）
    let book = sqlx::query(
        "INSERT INTO books (title, author, status) VALUES ('端對端測試書', 'tester', 'ongoing')",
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

    // 模擬來源網站
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/chapter"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("content-type", "text/html; charset=utf-8")
                .set_body_string(long_content_html()),
        )
        .mount(&mock)
        .await;

    // 提交爬蟲任務
    let req = test::TestRequest::post()
        .uri("/api/admin/crawl")
        .insert_header(auth.clone())
        .set_json(serde_json::json!({
            "book_id": book_id as u64,
            "chapter_index": 1,
            "target_url": format!("{}/chapter", mock.uri()),
            "content_selector": "#content",
            "use_sidecar": false,
        }))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 202);
    let body = test::read_body(resp).await;
    let task_id = serde_json::from_slice::<Value>(&body).unwrap()["task_id"]
        .as_i64()
        .expect("task_id");

    // 等待背景 Worker 完成（含 1.5~4 秒 jitter）
    let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
    let final_status = loop {
        let (status,): (String,) = sqlx::query_as("SELECT status FROM crawl_tasks WHERE id = ?1")
            .bind(task_id)
            .fetch_one(&db)
            .await
            .expect("query crawl task");

        if status == "success" || status == "failed" {
            break status;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "任務逾時未完成，目前狀態={status}"
        );
        tokio::time::sleep(Duration::from_millis(200)).await;
    };

    assert_eq!(final_status, "success");

    // SQLite chapters 已更新
    let (offset, length, word_count): (i64, i64, i64) = sqlx::query_as(
        "SELECT content_offset, content_length, word_count FROM chapters WHERE book_id = ?1 AND chapter_num = 1",
    )
    .bind(book_id)
    .fetch_one(&db)
    .await
    .expect("query chapter");

    assert_eq!(offset, 0, "第一章應從 .dat 偏移 0 開始");
    assert!(length > 0, "content_length 應大於 0");
    assert!(word_count > 0, "word_count 應大於 0");

    // `.dat` 可讀回清洗後的正文
    let reader = novel_backend::storage::NovelStorage::new(
        dat_path.to_str().unwrap(),
        dict_path.to_str().unwrap(),
        dir.join("book.idx").to_str().unwrap(),
    )
    .expect("open storage reader");
    let content = reader
        .read_chapter(offset as usize, length as usize)
        .await
        .expect("read chapter from .dat");

    assert!(content.contains("端對端測試"), "content={content}");
    assert!(!content.starts_with("　　"), "不應再加段落首行縮進，content={content}");

    // 任務 API 回報 success 且 via_sidecar=false
    let req = test::TestRequest::get()
        .uri(&format!("/api/admin/crawl/tasks/{task_id}"))
        .insert_header(auth)
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 200);
    let body = test::read_body(resp).await;
    let task: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(task["status"], "success");
    assert_eq!(task["via_sidecar"], false);
}

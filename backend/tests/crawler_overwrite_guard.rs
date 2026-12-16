//! 防覆寫守衛整合測試
//!
//! 驗證 two-stage 清單爬取在章節已有正文時：
//! 1. 預設（`overwrite=false`）不建立章節任務、也不改動既有內容
//! 2. `overwrite=true` 才會重新抓取並覆寫

use actix_web::{test, web, App};
use novel_backend::crawler::fetcher::set_sidecar_base;
use novel_backend::crawler::sidecar::SidecarState;
use novel_backend::handlers::configure_api_routes;
use novel_backend::AppState;
use serde_json::Value;
use sqlx::sqlite::SqlitePool;
use std::time::Duration;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn isolate_sidecar() {
    set_sidecar_base("http://127.0.0.1:1");
    SidecarState::global().set_enabled(false);
}

fn chapter_page(title: &str, body: &str) -> String {
    format!(
        "<html><body><h1 class=\"title\">{title}</h1><div id=\"content\">{body}</div></body></html>"
    )
}

fn list_page(mock_uri: &str) -> String {
    format!(
        r#"<html><body>
            <div class="mulu_list">
                <ul>
                    <li><a href="{mock_uri}/chapter/1">第一章 開天</a></li>
                    <li><a href="{mock_uri}/chapter/2">第二章 闢地</a></li>
                </ul>
            </div>
        </body></html>"#
    )
}

/// 等待佇列中至少 `expected_total` 個任務全部結束（success 或 failed）
async fn wait_for_tasks(db: &SqlitePool, expected_total: i64) {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(60);
    loop {
        let (finished, failed): (i64, i64) = sqlx::query_as(
            "SELECT
                SUM(CASE WHEN status IN ('success', 'failed') THEN 1 ELSE 0 END),
                SUM(CASE WHEN status = 'failed' THEN 1 ELSE 0 END)
             FROM crawl_tasks",
        )
        .fetch_one(db)
        .await
        .expect("query crawl tasks");
        let (total,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM crawl_tasks")
            .fetch_one(db)
            .await
            .expect("count crawl tasks");

        if total >= expected_total && finished >= expected_total {
            assert_eq!(failed, 0, "不應有失敗的爬蟲任務");
            return;
        }

        assert!(
            tokio::time::Instant::now() < deadline,
            "爬蟲任務逾時未完成（total={total} finished={finished} expected={expected_total}）"
        );
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

#[actix_web::test]
async fn existing_chapter_content_is_not_overwritten_by_default() {
    isolate_sidecar();

    let dir = std::env::temp_dir().join(format!("novel-overwrite-{}", uuid::Uuid::new_v4()));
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
            "username": "overwrite_guard_admin", "password": "secret123",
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

    let book = sqlx::query(
        "INSERT INTO books (title, author, status) VALUES ('防覆寫測試書', 'tester', 'ongoing')",
    )
    .execute(&db)
    .await
    .expect("insert book");
    let book_id = book.last_insert_rowid();

    // 既有章節：已有正文（content_length > 0）且是人工標題
    sqlx::query(
        "INSERT INTO chapters (book_id, chapter_num, chapter_title, content_offset, content_length, word_count)
         VALUES (?1, 1, '人工編輯標題', 42, 100, 77)",
    )
    .bind(book_id)
    .execute(&db)
    .await
    .expect("insert existing chapter");

    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/book/1"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("content-type", "text/html; charset=utf-8")
                .set_body_string(list_page(&mock.uri())),
        )
        .mount(&mock)
        .await;
    for (num, title, body_text) in [
        (
            1,
            "第一章 開天",
            "第一章的正文內容，長度必須超過五十字元才能通過反爬檢查。",
        ),
        (
            2,
            "第二章 闢地",
            "第二章的正文內容，長度必須超過五十字元才能通過反爬檢查。",
        ),
    ] {
        Mock::given(method("GET"))
            .and(path(format!("/chapter/{num}")))
            .respond_with(
                ResponseTemplate::new(200)
                    .insert_header("content-type", "text/html; charset=utf-8")
                    .set_body_string(chapter_page(title, &body_text.repeat(3))),
            )
            .mount(&mock)
            .await;
    }

    let submit = |overwrite: bool| {
        test::TestRequest::post()
            .uri("/api/admin/crawl/list")
            .insert_header(auth.clone())
            .set_json(serde_json::json!({
                "book_id": book_id as u64,
                "list_url": format!("{}/book/1", mock.uri()),
                "list_selector": ".mulu_list li a",
                "content_selector": "#content",
                "title_selector": "h1.title",
                "use_sidecar": false,
                "overwrite": overwrite,
            }))
            .to_request()
    };

    // 第一次：預設不覆寫 → 只建立第二章任務
    let resp = test::call_service(&srv, submit(false)).await;
    assert_eq!(resp.status(), 202);
    wait_for_tasks(&db, 2).await;

    let (chapter1_length, chapter1_title): (i64, String) = sqlx::query_as(
        "SELECT content_length, chapter_title FROM chapters WHERE book_id = ?1 AND chapter_num = 1",
    )
    .bind(book_id)
    .fetch_one(&db)
    .await
    .expect("query chapter 1");
    assert_eq!(chapter1_length, 100, "既有正文不應被覆寫");
    assert_eq!(chapter1_title, "人工編輯標題", "既有標題不應被覆寫");

    let (chapter2_length,): (i64,) = sqlx::query_as(
        "SELECT content_length FROM chapters WHERE book_id = ?1 AND chapter_num = 2",
    )
    .bind(book_id)
    .fetch_one(&db)
    .await
    .expect("query chapter 2");
    assert!(chapter2_length > 0, "缺少正文的章節仍應被抓取");

    let (chapter_tasks,): (i64,) =
        sqlx::query_as("SELECT COUNT(*) FROM crawl_tasks WHERE task_type = 'chapter'")
            .fetch_one(&db)
            .await
            .expect("count chapter tasks");
    assert_eq!(chapter_tasks, 1, "只應建立 1 個章節任務（第二章）");

    // 第二次：overwrite=true → 重新抓取並覆寫第一章
    let resp = test::call_service(&srv, submit(true)).await;
    assert_eq!(resp.status(), 202);
    // 第一次 2 個任務 + 第二次 1 個列表 + 2 個章節 = 5
    wait_for_tasks(&db, 5).await;

    let (new_length, new_title): (i64, String) = sqlx::query_as(
        "SELECT content_length, chapter_title FROM chapters WHERE book_id = ?1 AND chapter_num = 1",
    )
    .bind(book_id)
    .fetch_one(&db)
    .await
    .expect("query chapter 1 after overwrite");
    assert_ne!(new_length, 100, "overwrite=true 應重新寫入內容");
    assert_eq!(new_title, "第一章 開天", "overwrite=true 應更新標題");

    let (chapter_tasks,): (i64,) =
        sqlx::query_as("SELECT COUNT(*) FROM crawl_tasks WHERE task_type = 'chapter'")
            .fetch_one(&db)
            .await
            .expect("count chapter tasks");
    assert_eq!(chapter_tasks, 3, "第二次應再建立 2 個章節任務");
}

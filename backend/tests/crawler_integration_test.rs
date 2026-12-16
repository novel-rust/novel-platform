//! 爬蟲功能整合測試：章節範圍與覆寫守衛
//!
//! 驗證：
//! 1. `crawl_books.start_chapter_title` 能正確過濾範圍（從指定章節開始）。
//! 2. 明確指定 `start_chapter_num` 時，會取代配置的開始章節標題。
//! 3. 一般模式會依 `last_crawled_chapter_num` 續爬，不會重爬。
//! 4. `overwrite=true` 才會從指定章節重新抓取並覆寫既有章節。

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
                    <li><a href="{mock_uri}/chapter/3">第三章 變革</a></li>
                    <li><a href="{mock_uri}/chapter/4">第四章 勝利</a></li>
                    <li><a href="{mock_uri}/chapter/5">第五章 結局</a></li>
                </ul>
            </div>
        </body></html>"#
    )
}

async fn wait_tasks(db: &SqlitePool, book_id: i64, expected: i64) {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(60);
    loop {
        let (finished, failed): (i64, i64) = sqlx::query_as(
            "SELECT SUM(CASE WHEN status IN ('success', 'failed', 'skipped') THEN 1 ELSE 0 END),
                    SUM(CASE WHEN status = 'failed' THEN 1 ELSE 0 END)
             FROM crawl_tasks WHERE book_id = ?1 AND task_type = 'chapter'",
        )
        .bind(book_id)
        .fetch_one(db)
        .await
        .unwrap();
        let (total,): (i64,) = sqlx::query_as(
            "SELECT COUNT(*) FROM crawl_tasks WHERE book_id = ?1 AND task_type = 'chapter'",
        )
        .bind(book_id)
        .fetch_one(db)
        .await
        .unwrap();
        if total >= expected && finished >= expected {
            assert_eq!(failed, 0, "不應有失敗的爬蟲任務");
            return;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "Timeout waiting for tasks (total={total} finished={finished} expected={expected})"
        );
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

/// 等待一段時間確認沒有新的章節任務產生
async fn assert_no_new_tasks(db: &SqlitePool, book_id: i64, expected: i64) {
    tokio::time::sleep(Duration::from_millis(800)).await;
    let (total,): (i64,) = sqlx::query_as(
        "SELECT COUNT(*) FROM crawl_tasks WHERE book_id = ?1 AND task_type = 'chapter'",
    )
    .bind(book_id)
    .fetch_one(db)
    .await
    .unwrap();
    assert_eq!(total, expected, "不應建立額外任務");
}

#[actix_web::test]
async fn test_chapter_range_and_overwrite_integration() {
    isolate_sidecar();

    let dir = std::env::temp_dir().join(format!("novel-integration-{}", uuid::Uuid::new_v4()));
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
            "username": "integration_admin", "password": "secret123",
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
        "INSERT INTO books (title, author, status) VALUES ('整合測試書', 'tester', 'ongoing')",
    )
    .execute(&db)
    .await
    .expect("insert book");
    let book_id = book.last_insert_rowid();

    // 模擬來源網站：章節列表 + 五個章節內容頁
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
        (
            3,
            "第三章 變革",
            "第三章的正文內容，長度必須超過五十字元才能通過反爬檢查。",
        ),
        (
            4,
            "第四章 勝利",
            "第四章的正文內容，長度必須超過五十字元才能通過反爬檢查。",
        ),
        (
            5,
            "第五章 結局",
            "第五章的正文內容，長度必須超過五十字元才能通過反爬檢查。",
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

    // 來源與爬取配置：start_chapter_title = 第三章（模擬使用者的「預設開始章節」）
    let source = sqlx::query(
        "INSERT INTO crawl_sources (name, base_url, content_selector, title_selector, list_selector)
         VALUES ('整合測試來源', ?1, '#content', 'h1.title', '.mulu_list li a')",
    )
    .bind(mock.uri())
    .execute(&db)
    .await
    .expect("insert crawl source");
    let source_id = source.last_insert_rowid();

    let crawl_book = sqlx::query(
        "INSERT INTO crawl_books (book_id, source_id, source_book_id, source_book_url, start_chapter_title, last_crawled_chapter_num)
         VALUES (?1, ?2, '1', ?3, '第三章', 0)",
    )
    .bind(book_id)
    .bind(source_id)
    .bind(format!("{}/book/1", mock.uri()))
    .execute(&db)
    .await
    .expect("insert crawl book");
    let crawl_book_id = crawl_book.last_insert_rowid();

    // 預先建立第 2 章（已有正文，供後續覆寫驗證）
    sqlx::query(
        "INSERT INTO chapters (book_id, chapter_num, chapter_title, content_offset, content_length, word_count)
         VALUES (?1, 2, '第二章 闢地', 10, 50, 20)",
    )
    .bind(book_id)
    .execute(&db)
    .await
    .expect("insert existing chapter");

    let submit = |overwrite: bool, start_chapter_num: Option<u32>| {
        let mut body = serde_json::json!({
            "crawl_book_id": crawl_book_id,
            "overwrite": overwrite,
        });
        if let Some(start_chapter_num) = start_chapter_num {
            body["start_chapter_num"] =
                serde_json::Value::Number(serde_json::Number::from(start_chapter_num));
        }
        test::TestRequest::post()
            .uri("/api/admin/crawl/list")
            .insert_header(auth.clone())
            .set_json(body)
            .to_request()
    };

    // ---------------------------------------------------------
    // 測試 1: 依配置的 start_chapter_title（第三章）只建立 3,4,5 任務
    // ---------------------------------------------------------
    let resp = test::call_service(&srv, submit(false, None)).await;
    assert_eq!(resp.status(), 202);

    wait_tasks(&db, book_id, 3).await;

    let count_1 = count_chapter_tasks(&db, book_id, 1).await;
    let count_2 = count_chapter_tasks(&db, book_id, 2).await;
    assert_eq!(count_1, 0, "第 1 章不應有任務");
    assert_eq!(count_2, 0, "第 2 章不應有任務");

    let (last_num,): (i64,) =
        sqlx::query_as("SELECT last_crawled_chapter_num FROM crawl_books WHERE id = ?1")
            .bind(crawl_book_id)
            .fetch_one(&db)
            .await
            .unwrap();
    assert_eq!(last_num, 5, "爬取進度應推進到第 5 章");

    // ---------------------------------------------------------
    // 測試 2: 一般模式 + start_chapter_num=1 → 受既有進度限制，不重爬
    // ---------------------------------------------------------
    let resp = test::call_service(&srv, submit(false, Some(1))).await;
    assert_eq!(resp.status(), 202);
    assert_no_new_tasks(&db, book_id, 3).await;

    // ---------------------------------------------------------
    // 測試 3: overwrite=true + start_chapter_num=1 → 從第 1 章重爬，覆寫第 2 章
    // ---------------------------------------------------------
    let resp = test::call_service(&srv, submit(true, Some(1))).await;
    assert_eq!(resp.status(), 202);

    wait_tasks(&db, book_id, 8).await;

    let (chapter2_length,): (i64,) = sqlx::query_as(
        "SELECT content_length FROM chapters WHERE book_id = ?1 AND chapter_num = 2",
    )
    .bind(book_id)
    .fetch_one(&db)
    .await
    .unwrap();
    assert_ne!(chapter2_length, 50, "overwrite=true 應重新寫入第 2 章內容");

    let (ch2_status,): (String,) = sqlx::query_as(
        "SELECT status FROM crawl_logs WHERE crawl_book_id = ?1 AND chapter_num = 2 ORDER BY id DESC LIMIT 1",
    )
    .bind(crawl_book_id)
    .fetch_one(&db)
    .await
    .unwrap();
    assert_eq!(ch2_status, "success", "第 2 章應重新抓取成功");
}

async fn count_chapter_tasks(db: &SqlitePool, book_id: i64, chapter_index: i64) -> i64 {
    let (count,): (i64,) = sqlx::query_as(
        "SELECT COUNT(*) FROM crawl_tasks WHERE book_id = ?1 AND chapter_index = ?2",
    )
    .bind(book_id)
    .bind(chapter_index)
    .fetch_one(db)
    .await
    .unwrap();
    count
}

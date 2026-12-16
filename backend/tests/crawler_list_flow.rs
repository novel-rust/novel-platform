//! 「章節列表 → 章節內容」兩階段爬取流程整合測試
//!
//! 驗證 `POST /api/admin/crawl/list` 的完整流程：
//! 1. 抓取章節列表頁（使用章節列表選擇器 `.mulu_list li a`）
//! 2. 由列表解析出章節 URL 與標題，自動建立章節記錄
//! 3. 逐章抓取章節內容頁（使用正文選擇器 `#content`、標題選擇器 `h1.title`）
//! 4. 章節正文寫入 `.dat`，標題回寫 `chapters.chapter_title`

use actix_web::{test, web, App};
use novel_backend::crawler::fetcher::set_sidecar_base;
use novel_backend::crawler::sidecar::SidecarState;
use novel_backend::handlers::configure_api_routes;
use novel_backend::AppState;
use serde_json::Value;
use std::time::Duration;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

/// 測試時停用 Sidecar 並指向不存在的埠，避免外部網路與長時間等待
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

#[actix_web::test]
async fn list_task_creates_chapters_and_crawls_each_chapter() {
    isolate_sidecar();

    let dir = std::env::temp_dir().join(format!("novel-test-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).expect("create temp dir");

    let dat_path = dir.join("book.dat");
    let dict_path = dir.join("zstd_dict.bin");

    let state = AppState::init_with_paths(
        dir.join("novel.db").to_str().unwrap(),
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
            "username": "list_flow_admin", "password": "secret123",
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

    // 建立書籍（章節記錄由列表階段自動建立）
    let book = sqlx::query(
        "INSERT INTO books (title, author, status) VALUES ('兩階段測試書', 'tester', 'ongoing')",
    )
    .execute(&db)
    .await
    .expect("insert book");
    let book_id = book.last_insert_rowid();

    // 模擬來源網站：章節列表頁 + 兩個章節內容頁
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
    Mock::given(method("GET"))
        .and(path("/chapter/1"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("content-type", "text/html; charset=utf-8")
                .set_body_string(chapter_page(
                    "第一章 開天",
                    &"第一章的正文內容，長度必須超過五十字元才能通過反爬檢查。".repeat(3),
                )),
        )
        .mount(&mock)
        .await;
    Mock::given(method("GET"))
        .and(path("/chapter/2"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("content-type", "text/html; charset=utf-8")
                .set_body_string(chapter_page(
                    "第二章 闢地",
                    &"第二章的正文內容，長度必須超過五十字元才能通過反爬檢查。".repeat(3),
                )),
        )
        .mount(&mock)
        .await;

    // 提交「章節列表 → 章節內容」兩階段任務
    let req = test::TestRequest::post()
        .uri("/api/admin/crawl/list")
        .insert_header(auth.clone())
        .set_json(serde_json::json!({
            "book_id": book_id as u64,
            "list_url": format!("{}/book/1", mock.uri()),
            "list_selector": ".mulu_list li a",
            "content_selector": "#content",
            "title_selector": "h1.title",
            "use_sidecar": false,
        }))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 202);
    let body = test::read_body(resp).await;
    let list_task_id = serde_json::from_slice::<Value>(&body).unwrap()["task_id"]
        .as_i64()
        .expect("list task_id");

    // 等待章節任務完成（列表任務 + 2 個章節任務）
    let deadline = tokio::time::Instant::now() + Duration::from_secs(30);
    loop {
        let (finished, failed): (i64, i64) = sqlx::query_as(
            "SELECT
                SUM(CASE WHEN status = 'success' THEN 1 ELSE 0 END),
                SUM(CASE WHEN status = 'failed' THEN 1 ELSE 0 END)
             FROM crawl_tasks",
        )
        .fetch_one(&db)
        .await
        .expect("query crawl tasks");
        let (total,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM crawl_tasks")
            .fetch_one(&db)
            .await
            .expect("count crawl tasks");

        if total >= 3 && finished + failed >= 3 {
            assert_eq!(failed, 0, "不應有失敗的爬蟲任務");
            break;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "兩階段任務逾時未完成（total={total} success={finished} failed={failed}）"
        );
        tokio::time::sleep(Duration::from_millis(200)).await;
    }

    // 章節記錄已由列表階段自動建立，且內容與標題都已寫入
    let rows: Vec<(i32, String, i64, i64, i64)> = sqlx::query_as(
        "SELECT chapter_num, chapter_title, content_offset, content_length, word_count
         FROM chapters WHERE book_id = ?1 ORDER BY chapter_num",
    )
    .bind(book_id)
    .fetch_all(&db)
    .await
    .expect("query chapters");

    assert_eq!(rows.len(), 2, "應建立 2 筆章節記錄：{rows:?}");
    assert_eq!(rows[0].0, 1);
    assert_eq!(rows[1].0, 2);
    assert_eq!(rows[0].1, "第一章 開天", "標題應由標題選擇器擷取");
    assert_eq!(rows[1].1, "第二章 闢地", "標題應由標題選擇器擷取");
    for row in &rows {
        assert!(row.3 > 0, "content_length 應大於 0：{row:?}");
        assert!(row.4 > 0, "word_count 應大於 0：{row:?}");
    }

    // `.dat` 可讀回清洗後的正文
    let reader = novel_backend::storage::NovelStorage::new(
        dat_path.to_str().unwrap(),
        dict_path.to_str().unwrap(),
        dir.join("book.idx").to_str().unwrap(),
    )
    .expect("open storage reader");
    let content = reader
        .read_chapter(rows[0].2 as usize, rows[0].3 as usize)
        .await
        .expect("read chapter from .dat");
    assert!(content.contains("第一章的正文內容"), "content={content}");

    // 章節任務各自成功
    let req = test::TestRequest::get()
        .uri("/api/admin/crawl/tasks")
        .insert_header(auth)
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 200);
    let body = test::read_body(resp).await;
    let json: Value = serde_json::from_slice(&body).unwrap();
    let items = json["items"].as_array().expect("items");
    assert_eq!(items.len(), 3, "應有 1 個列表任務 + 2 個章節任務");

    let list_task = items
        .iter()
        .find(|t| t["id"] == list_task_id)
        .expect("list task");
    assert_eq!(list_task["status"], "success");
    assert_eq!(list_task["task_type"], "list");
    assert_eq!(list_task["target_url"], format!("{}/book/1", mock.uri()));

    // 章節任務的 task_type 應為 chapter
    let chapter_tasks: Vec<&Value> = items
        .iter()
        .filter(|t| t["task_type"] == "chapter")
        .collect();
    assert_eq!(chapter_tasks.len(), 2, "應有 2 個章節任務");
}

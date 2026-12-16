//! 書籍刪除連帶清理測試
//!
//! `DELETE /api/books/:id` 必須同步刪除 chapters 與所有關聯資料，
//! 避免留下孤兒記錄。

use actix_web::{test, web, App};
use novel_backend::handlers::configure_api_routes;
use novel_backend::AppState;
use serde_json::Value;

#[actix_web::test]
async fn delete_book_cascades_chapters_and_relations() {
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
            "username": "deletecascadeadmin", "password": "secret123",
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

    let book_id: i32 = sqlx::query_scalar(
        "INSERT INTO books (title, author, status) VALUES ('待刪除書', '作者', 'ongoing') RETURNING id",
    )
    .fetch_one(&db)
    .await
    .expect("insert book");
    let keep_book_id: i32 = sqlx::query_scalar(
        "INSERT INTO books (title, author, status) VALUES ('保留書', '作者', 'ongoing') RETURNING id",
    )
    .fetch_one(&db)
    .await
    .expect("insert keep book");

    novel_backend::db::repository::create_chapter(
        &db, book_id, 1, "第一章", 0, 0, 100, "第一卷",
    )
    .await
    .expect("create chapter");
    novel_backend::db::repository::create_chapter(
        &db, keep_book_id, 1, "保留章", 0, 0, 200, "第一卷",
    )
    .await
    .expect("create keep chapter");

    // 標籤關聯
    let tag_id: i32 = sqlx::query_scalar("SELECT id FROM tags LIMIT 1")
        .fetch_one(&db)
        .await
        .expect("get tag");
    sqlx::query("INSERT INTO book_tags (book_id, tag_id) VALUES (?1, ?2)")
        .bind(book_id)
        .bind(tag_id)
        .execute(&db)
        .await
        .expect("insert book_tag");

    // 精選榜單
    sqlx::query("INSERT INTO curated_items (list_type, book_id, sort_order) VALUES ('new', ?1, 0)")
        .bind(book_id)
        .execute(&db)
        .await
        .expect("insert curated");

    // 書架
    sqlx::query("INSERT INTO users (username, password_hash) VALUES ('shelfreader', 'x')")
        .execute(&db)
        .await
        .expect("insert user");
    let user_id: i32 = sqlx::query_scalar("SELECT id FROM users WHERE username = 'shelfreader'")
        .fetch_one(&db)
        .await
        .expect("get user");
    sqlx::query("INSERT INTO book_shelves (user_id, book_id) VALUES (?1, ?2)")
        .bind(user_id)
        .bind(book_id)
        .execute(&db)
        .await
        .expect("insert bookshelf");

    // 爬蟲配置 / 日誌 / 任務
    let source_id: i32 = sqlx::query_scalar(
        "INSERT INTO crawl_sources (name, base_url, content_selector, list_selector, is_enabled)
         VALUES ('刪除測試來源', 'https://example.com', '#content', '.list a', 1) RETURNING id",
    )
    .fetch_one(&db)
    .await
    .expect("insert source");
    let crawl_book_id: i32 = sqlx::query_scalar(
        "INSERT INTO crawl_books (book_id, source_id, source_book_id, is_enabled)
         VALUES (?1, ?2, 'src-1', 1) RETURNING id",
    )
    .bind(book_id)
    .bind(source_id)
    .fetch_one(&db)
    .await
    .expect("insert crawl_book");
    sqlx::query("INSERT INTO crawl_logs (crawl_book_id, chapter_num, status) VALUES (?1, 1, 'success')")
        .bind(crawl_book_id)
        .execute(&db)
        .await
        .expect("insert crawl_log");
    sqlx::query(
        "INSERT INTO crawl_tasks (book_id, chapter_index, target_url, content_selector, crawl_book_id, status, task_type)
         VALUES (?1, 1, 'https://example.com/c/1', '#content', ?2, 'success', 'chapter')",
    )
    .bind(book_id)
    .bind(crawl_book_id)
    .execute(&db)
    .await
    .expect("insert crawl_task");

    // 刪除書籍
    let req = test::TestRequest::delete()
        .uri(&format!("/api/books/{book_id}"))
        .insert_header(auth)
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 200);
    let body = test::read_body(resp).await;
    let json: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(json["deleted"], true);

    // 所有關聯資料皆已清除
    let remaining: (i64, i64, i64, i64, i64, i64, i64, i64) = sqlx::query_as(
        "SELECT
            (SELECT COUNT(*) FROM books WHERE id = ?1),
            (SELECT COUNT(*) FROM chapters WHERE book_id = ?1),
            (SELECT COUNT(*) FROM book_tags WHERE book_id = ?1),
            (SELECT COUNT(*) FROM curated_items WHERE book_id = ?1),
            (SELECT COUNT(*) FROM book_shelves WHERE book_id = ?1),
            (SELECT COUNT(*) FROM crawl_books WHERE book_id = ?1),
            (SELECT COUNT(*) FROM crawl_tasks WHERE book_id = ?1),
            (SELECT COUNT(*) FROM crawl_logs WHERE crawl_book_id = ?2)",
    )
    .bind(book_id)
    .bind(crawl_book_id)
    .fetch_one(&db)
    .await
    .expect("query remaining relations");
    assert_eq!(remaining, (0, 0, 0, 0, 0, 0, 0, 0));

    // 其他書籍與章節不受影響
    let keep_chapters: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM chapters WHERE book_id = ?1")
            .bind(keep_book_id)
            .fetch_one(&db)
            .await
            .expect("query keep chapters");
    assert_eq!(keep_chapters, 1);
}

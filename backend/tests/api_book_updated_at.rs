//! 書籍「更新時間」語意整合測試
//!
//! - 後台編輯書籍資訊（書名等）不得改變 `books.updated_at`
//! - 新增／編輯章節內容才更新 `books.updated_at`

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

macro_rules! register_admin {
    ($srv:expr) => {{
        let req = test::TestRequest::post()
            .uri("/api/auth/register")
            .set_json(serde_json::json!({
                "username": "timestampadmin", "password": "{{SECRET_ts9x2kq4}}",
            }))
            .to_request();
        let resp = test::call_service(&$srv, req).await;
        assert!(resp.status().is_success());
        let body = test::read_body(resp).await;
        let json: Value = serde_json::from_slice(&body).unwrap();
        json["token"].as_str().unwrap().to_string()
    }};
}

macro_rules! create_book {
    ($srv:expr, $auth:expr) => {{
        let req = test::TestRequest::post()
            .uri("/api/books")
            .insert_header($auth.clone())
            .set_json(serde_json::json!({
                "title": "時間測試書", "author": "測試作者", "status": "ongoing",
            }))
            .to_request();
        let resp = test::call_service(&$srv, req).await;
        assert_eq!(resp.status(), 201);
        let body = test::read_body(resp).await;
        let json: Value = serde_json::from_slice(&body).unwrap();
        json["id"].as_i64().unwrap()
    }};
}

#[actix_web::test]
async fn book_updated_at_only_changes_on_chapter_content() {
    const PINNED: &str = "2000-01-01 00:00:00";

    let state = test_state!();
    let db = state.db.clone();
    let srv = test::init_service(
        App::new()
            .app_data(web::Data::new(state))
            .configure(configure_api_routes),
    )
    .await;
    let token = register_admin!(srv);
    let auth = ("Authorization", format!("Bearer {token}"));
    let book_id = create_book!(srv, auth);

    sqlx::query("UPDATE books SET updated_at = ?1 WHERE id = ?2")
        .bind(PINNED)
        .bind(book_id)
        .execute(&db)
        .await
        .unwrap();

    // 1. 後台編輯書籍資訊：updated_at 不得變動
    let req = test::TestRequest::put()
        .uri(&format!("/api/books/{book_id}"))
        .insert_header(auth.clone())
        .set_json(serde_json::json!({
            "title": "改過書名的時間測試書",
            "status": "completed",
            "is_hidden": false,
            "is_adult": false,
        }))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 200);

    let after_edit: String = sqlx::query_scalar("SELECT updated_at FROM books WHERE id = ?1")
        .bind(book_id)
        .fetch_one(&db)
        .await
        .unwrap();
    assert_eq!(after_edit, PINNED, "書籍資訊編輯不應改變 updated_at");

    // 2. 新增章節內容：updated_at 應更新
    let req = test::TestRequest::post()
        .uri(&format!("/api/books/{book_id}/chapters"))
        .insert_header(auth.clone())
        .set_json(serde_json::json!({
            "chapter_num": 1,
            "chapter_title": "第一章 內容",
            "content": "這是一段章節正文。",
        }))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 201);

    let after_create: String = sqlx::query_scalar("SELECT updated_at FROM books WHERE id = ?1")
        .bind(book_id)
        .fetch_one(&db)
        .await
        .unwrap();
    assert_ne!(after_create, PINNED, "新增章節內容應更新 updated_at");

    // 3. 編輯章節內容：updated_at 應再次更新
    sqlx::query("UPDATE books SET updated_at = ?1 WHERE id = ?2")
        .bind(PINNED)
        .bind(book_id)
        .execute(&db)
        .await
        .unwrap();

    let req = test::TestRequest::put()
        .uri(&format!("/api/chapters/{book_id}/1"))
        .insert_header(auth.clone())
        .set_json(serde_json::json!({
            "chapter_title": "第一章 修改後",
            "content": "修改後的章節正文。",
        }))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 200);

    let after_update: String = sqlx::query_scalar("SELECT updated_at FROM books WHERE id = ?1")
        .bind(book_id)
        .fetch_one(&db)
        .await
        .unwrap();
    assert_ne!(after_update, PINNED, "編輯章節內容應更新 updated_at");
}

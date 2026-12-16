//! 書籍／章節隱藏功能整合測試
//!
//! 涵蓋：
//! - `PUT /api/books/{id}` 設定 `is_hidden`
//! - `PUT /api/chapters/{book_id}/{chapter_num}` 設定 `is_hidden`
//! - 後台列表仍回傳隱藏項目（含旗標）
//! - 前台可見性過濾：`list_new_books`、`list_visible_chapters_by_book`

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
    ($srv:expr, $username:expr) => {{
        let req = test::TestRequest::post()
            .uri("/api/auth/register")
            .set_json(serde_json::json!({
                "username": $username, "password": "secret123",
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
    ($srv:expr, $auth:expr, $title:expr) => {{
        let req = test::TestRequest::post()
            .uri("/api/books")
            .insert_header($auth.clone())
            .set_json(serde_json::json!({
                "title": $title, "author": "測試作者", "status": "ongoing",
            }))
            .to_request();
        let resp = test::call_service(&$srv, req).await;
        assert_eq!(resp.status(), 201);
        let body = test::read_body(resp).await;
        let json: Value = serde_json::from_slice(&body).unwrap();
        let id = json["id"].as_i64().unwrap();
        let public_id = json["public_id"].as_i64().unwrap();
        (id, public_id)
    }};
}

#[actix_web::test]
async fn hide_book_and_chapter_roundtrip() {
    let state = test_state!();
    let db = state.db.clone();
    let srv = test::init_service(
        App::new()
            .app_data(web::Data::new(state))
            .configure(configure_api_routes),
    )
    .await;
    let token = register_admin!(srv, "hiddenadmin");
    let auth = ("Authorization", format!("Bearer {token}"));
    let (book_id, _public_id) = create_book!(srv, auth, "隱藏測試書");

    // 建立章節
    let req = test::TestRequest::post()
        .uri(&format!("/api/books/{book_id}/chapters"))
        .insert_header(auth.clone())
        .set_json(serde_json::json!({
            "chapter_num": 1,
            "chapter_title": "第一章 測試",
            "content": "章節內容",
        }))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 201);

    // 隱藏書籍
    let req = test::TestRequest::put()
        .uri(&format!("/api/books/{book_id}"))
        .insert_header(auth.clone())
        .set_json(serde_json::json!({ "is_hidden": true }))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 200);
    let body = test::read_body(resp).await;
    let json: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(json["is_hidden"], true);

    // 後台書籍列表仍看得到，且旗標為 true
    let req = test::TestRequest::get().uri("/api/books").to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 200);
    let body = test::read_body(resp).await;
    let books: Value = serde_json::from_slice(&body).unwrap();
    let book = books
        .as_array()
        .unwrap()
        .iter()
        .find(|b| b["id"].as_i64() == Some(book_id))
        .expect("book should still be visible in admin list");
    assert_eq!(book["is_hidden"], true);

    // 隱藏章節
    let req = test::TestRequest::put()
        .uri(&format!("/api/chapters/{book_id}/1"))
        .insert_header(auth.clone())
        .set_json(serde_json::json!({ "is_hidden": true }))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 200);
    let body = test::read_body(resp).await;
    let json: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(json["is_hidden"], true);

    // 後台章節列表仍看得到，且旗標為 true
    let req = test::TestRequest::get()
        .uri(&format!("/api/books/{book_id}/chapters"))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 200);
    let body = test::read_body(resp).await;
    let chapters: Value = serde_json::from_slice(&body).unwrap();
    let chapter = chapters
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["chapter_num"].as_i64() == Some(1))
        .expect("chapter should still be visible in admin list");
    assert_eq!(chapter["is_hidden"], true);

    // 資料庫旗標已寫入
    let hidden: (bool, bool) = sqlx::query_as(
        "SELECT b.is_hidden, c.is_hidden FROM books b JOIN chapters c ON c.book_id = b.id
         WHERE b.id = ?1 AND c.chapter_num = 1",
    )
    .bind(book_id as i32)
    .fetch_one(&db)
    .await
    .expect("query hidden flags");
    assert!(hidden.0);
    assert!(hidden.1);
}

#[actix_web::test]
async fn repository_visibility_filters() {
    let state = test_state!();
    let db = state.db.clone();

    let book_id: i32 = sqlx::query_scalar(
        "INSERT INTO books (title, author, status) VALUES ('新書過濾測試', '作者', 'ongoing') RETURNING id",
    )
    .fetch_one(&db)
    .await
    .expect("insert book");
    sqlx::query("INSERT INTO curated_items (list_type, book_id, sort_order) VALUES ('new', ?1, 0)")
        .bind(book_id)
        .execute(&db)
        .await
        .expect("insert curated");
    sqlx::query(
        "INSERT INTO chapters (book_id, chapter_num, chapter_title) VALUES (?1, 1, '第一章'), (?1, 2, '第二章')",
    )
    .bind(book_id)
    .execute(&db)
    .await
    .expect("insert chapters");

    // 顯示狀態：新書精選與兩個章節皆可見
    let new_books = novel_backend::db::repository::list_new_books(&db)
        .await
        .expect("list new books");
    assert!(new_books.iter().any(|b| b.id == book_id));
    assert_eq!(
        novel_backend::db::repository::list_visible_chapters_by_book(&db, book_id)
            .await
            .expect("visible chapters")
            .len(),
        2
    );

    // 隱藏書籍 → 新書精選排除
    sqlx::query("UPDATE books SET is_hidden = 1 WHERE id = ?1")
        .bind(book_id)
        .execute(&db)
        .await
        .expect("hide book");
    let new_books = novel_backend::db::repository::list_new_books(&db)
        .await
        .expect("list new books after hide");
    assert!(!new_books.iter().any(|b| b.id == book_id));

    // 隱藏第一章 → 前台可見章節排除，後台完整列表仍保留
    sqlx::query("UPDATE chapters SET is_hidden = 1 WHERE book_id = ?1 AND chapter_num = 1")
        .bind(book_id)
        .execute(&db)
        .await
        .expect("hide chapter");
    let visible = novel_backend::db::repository::list_visible_chapters_by_book(&db, book_id)
        .await
        .expect("visible chapters after hide");
    assert_eq!(visible.len(), 1);
    assert_eq!(visible[0].chapter_num, 2);

    let all = novel_backend::db::repository::list_chapters_by_book(&db, book_id)
        .await
        .expect("all chapters");
    assert_eq!(all.len(), 2);
    assert!(all.iter().any(|c| c.chapter_num == 1 && c.is_hidden));
}

#[actix_web::test]
async fn crawler_created_chapter_defaults_hidden_and_manual_defaults_visible() {
    let state = test_state!();
    let db = state.db.clone();

    let book_id: i32 = sqlx::query_scalar(
        "INSERT INTO books (title, author, status) VALUES ('預設隱藏測試', '作者', 'ongoing') RETURNING id",
    )
    .fetch_one(&db)
    .await
    .expect("insert book");

    // 爬蟲新建章節：固定隱藏
    let crawler_chapter = novel_backend::db::repository::create_chapter_with_visibility(
        &db, book_id, 1, "爬蟲章節", 0, 0, 0, "", true,
    )
    .await
    .expect("create crawler chapter");
    assert!(crawler_chapter.is_hidden);

    // 手動新增章節：預設顯示
    let manual_chapter =
        novel_backend::db::repository::create_chapter(&db, book_id, 2, "手動章節", 0, 0, 0, "")
            .await
            .expect("create manual chapter");
    assert!(!manual_chapter.is_hidden);

    // 手動更新爬蟲章節（不帶 is_hidden）應保留隱藏狀態
    let updated = novel_backend::db::repository::update_chapter(
        &db,
        crawler_chapter.id,
        1,
        Some("爬蟲章節（已編輯）"),
        None,
        None,
        None,
        None,
        None,
    )
    .await
    .expect("update crawler chapter");
    assert!(updated.is_hidden);
}

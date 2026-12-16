//! 書籍統計累加整合測試
//!
//! 涵蓋：
//! - `POST /api/books/{id}/view`：點擊數累加（公開）
//! - `POST /api/books/{id}/recommend`：推薦數累加（公開）
//! - `POST/DELETE /api/users/{user_id}/bookshelf/{book_id}`：收藏／取消收藏，
//!   收藏數以 `book_shelves` 實際筆數重算（冪等）。

use actix_web::{test, web, App};
use actix_web::cookie::Cookie;
use novel_backend::handlers::configure_api_routes;
use novel_backend::AppState;
use serde_json::Value;

macro_rules! test_app_with_reader {
    () => {{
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

        // 前端會員（users 表）目前沒有註冊端點，測試直接寫入一筆
        sqlx::query("INSERT INTO users (username, password_hash) VALUES ('reader', 'x')")
            .execute(&state.db)
            .await
            .expect("insert reader");
        let reader_id: i32 = sqlx::query_scalar("SELECT id FROM users WHERE username = 'reader'")
            .fetch_one(&state.db)
            .await
            .expect("reader id");

        let srv = test::init_service(
            App::new()
                .app_data(web::Data::new(state))
                .configure(configure_api_routes),
        )
        .await;
        (srv, reader_id)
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
        (json["id"].as_i64().unwrap(), json["public_id"].as_i64().unwrap())
    }};
}

#[actix_web::test]
async fn test_view_and_recommend_counters() {
    let (srv, _reader_id) = test_app_with_reader!();
    let token = register_admin!(srv, "statsadmin");
    let auth = ("Authorization", format!("Bearer {token}"));
    let (book_id, public_id) = create_book!(srv, auth, "計數測試書");

    // 點擊數：公開端點；同一 client 10 分鐘內去重，不同 client 累加（不區分遊客／會員）
    let uri = format!("/api/books/{public_id}/view");

    // 第一次（無 visitor cookie，以 IP 去重）→ 實際計數
    let req = test::TestRequest::post().uri(&uri).to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 200);
    let json: Value = serde_json::from_slice(&test::read_body(resp).await).unwrap();
    assert_eq!(json["view_count"], 1);
    assert_eq!(json["recorded"], true);

    // 第二次（同一 client，10 分鐘內）→ 去重，不累加
    let req = test::TestRequest::post().uri(&uri).to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 200);
    let json: Value = serde_json::from_slice(&test::read_body(resp).await).unwrap();
    assert_eq!(json["view_count"], 1);
    assert_eq!(json["recorded"], false);

    // 第三次（不同 visitor cookie）→ 不同 client，累加
    let req = test::TestRequest::post()
        .uri(&uri)
        .cookie(Cookie::new("visitor_id", "other-visitor"))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 200);
    let json: Value = serde_json::from_slice(&test::read_body(resp).await).unwrap();
    assert_eq!(json["view_count"], 2);
    assert_eq!(json["recorded"], true);

    // 推薦數：每次 +1，以內部 id 呼叫（向下相容）
    let uri = format!("/api/books/{book_id}/recommend");
    let req = test::TestRequest::post().uri(&uri).to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 200);
    let body = test::read_body(resp).await;
    assert_eq!(serde_json::from_slice::<Value>(&body).unwrap()["recommend_count"], 1);

    // 詳情端點回傳最新計數
    let req = test::TestRequest::get()
        .uri(&format!("/api/books/{book_id}"))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 200);
    let body = test::read_body(resp).await;
    let json: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(json["view_count"], 2);
    assert_eq!(json["recommend_count"], 1);
    assert_eq!(json["favorite_count"], 0);

    // 不存在的書籍 → 404
    let req = test::TestRequest::post().uri("/api/books/999999/view").to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 404);
}

#[actix_web::test]
async fn test_favorite_count_follows_bookshelf_rows() {
    let (srv, reader_id) = test_app_with_reader!();
    let token = register_admin!(srv, "shelfadmin");
    let auth = ("Authorization", format!("Bearer {token}"));
    let (book_id, _public_id) = create_book!(srv, auth, "收藏測試書");
    let uri = format!("/api/users/{reader_id}/bookshelf/{book_id}");

    // 未登入 → 401
    let req = test::TestRequest::post().uri(&uri).to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 401);

    // 加入收藏 → favorite_count = 1
    let req = test::TestRequest::post()
        .uri(&uri)
        .insert_header(auth.clone())
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 200);
    let body = test::read_body(resp).await;
    let json: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(json["favorited"], true);
    assert_eq!(json["favorite_count"], 1);

    // 重複加入（冪等）→ 仍為 1，書架僅一筆
    let req = test::TestRequest::post()
        .uri(&uri)
        .insert_header(auth.clone())
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 200);
    let body = test::read_body(resp).await;
    assert_eq!(serde_json::from_slice::<Value>(&body).unwrap()["favorite_count"], 1);

    // 取消收藏 → favorite_count = 0
    let req = test::TestRequest::delete()
        .uri(&uri)
        .insert_header(auth.clone())
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 200);
    let body = test::read_body(resp).await;
    let json: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(json["favorited"], false);
    assert_eq!(json["removed"], true);
    assert_eq!(json["favorite_count"], 0);

    // 重複移除（冪等）→ removed=false，計數仍為 0
    let req = test::TestRequest::delete()
        .uri(&uri)
        .insert_header(auth.clone())
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 200);
    let body = test::read_body(resp).await;
    let json: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(json["removed"], false);
    assert_eq!(json["favorite_count"], 0);

    // 不存在的會員 → 404
    let req = test::TestRequest::post()
        .uri(&format!("/api/users/999999/bookshelf/{book_id}"))
        .insert_header(auth.clone())
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 404);

    // 不存在的書籍 → 404
    let req = test::TestRequest::post()
        .uri(&format!("/api/users/{reader_id}/bookshelf/999999"))
        .insert_header(auth)
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 404);
}

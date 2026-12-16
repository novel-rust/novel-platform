//! D-02：統計端點整合測試 — 受保護且計數與 DB 一致

use actix_web::{test, web, App};
use novel_backend::handlers::configure_api_routes;
use novel_backend::AppState;
use serde_json::Value;

#[actix_web::test]
async fn test_stats_requires_token_and_returns_counts() {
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
    // stats 的 users 計數來自前端會員表，不是 admin_users
    let db = state.db.clone();
    let srv = test::init_service(
        App::new()
            .app_data(web::Data::new(state))
            .configure(configure_api_routes),
    )
    .await;

    // 未登入 → 401
    let req = test::TestRequest::get().uri("/api/stats").to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 401);

    // 註冊取得 token
    let req = test::TestRequest::post()
        .uri("/api/auth/register")
        .set_json(serde_json::json!({
            "username": "tester", "password": "secret123", "email": "t@t.local",
        }))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert!(resp.status().is_success());
    let body = test::read_body(resp).await;
    let token = serde_json::from_slice::<Value>(&body).unwrap()["token"]
        .as_str()
        .unwrap()
        .to_string();

    // 已登入 → 200 且 users=1（前端會員），books=0
    sqlx::query(
        "INSERT INTO users (username, password_hash, email, status) VALUES ('member', 'x', NULL, 'active')",
    )
    .execute(&db)
    .await
    .expect("insert member user");

    let req = test::TestRequest::get()
        .uri("/api/stats")
        .insert_header(("Authorization", format!("Bearer {token}")))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 200);
    let body = test::read_body(resp).await;
    let json: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(json["users"], 1);
    assert_eq!(json["books"], 0);
    assert_eq!(json["chapters"], 0);
}

/// D-04：新增書籍後 books 遞增，刪除後遞減。
#[actix_web::test]
async fn test_stats_reflects_book_create_and_delete() {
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
            .app_data(web::Data::new(state))
            .configure(configure_api_routes),
    )
    .await;

    // 註冊取得 token
    let req = test::TestRequest::post()
        .uri("/api/auth/register")
        .set_json(serde_json::json!({
            "username": "tester", "password": "secret123", "email": "t@t.local",
        }))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    let body = test::read_body(resp).await;
    let token = serde_json::from_slice::<Value>(&body).unwrap()["token"]
        .as_str()
        .unwrap()
        .to_string();
    let auth = ("Authorization", format!("Bearer {token}"));

    // 新增書籍 → books=1
    let req = test::TestRequest::post()
        .uri("/api/books")
        .insert_header(auth.clone())
        .set_json(serde_json::json!({
            "title": "統計書", "author": "a", "status": "ongoing",
        }))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 201);
    let body = test::read_body(resp).await;
    let book_id = serde_json::from_slice::<Value>(&body).unwrap()["id"]
        .as_i64()
        .unwrap();

    let req = test::TestRequest::get()
        .uri("/api/stats")
        .insert_header(auth.clone())
        .to_request();
    let resp = test::call_service(&srv, req).await;
    let body = test::read_body(resp).await;
    assert_eq!(serde_json::from_slice::<Value>(&body).unwrap()["books"], 1);

    // 刪除書籍 → books=0
    let delete_uri = format!("/api/books/{book_id}");
    let req = test::TestRequest::delete()
        .uri(&delete_uri)
        .insert_header(auth.clone())
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 200);

    let req = test::TestRequest::get()
        .uri("/api/stats")
        .insert_header(auth)
        .to_request();
    let resp = test::call_service(&srv, req).await;
    let body = test::read_body(resp).await;
    assert_eq!(serde_json::from_slice::<Value>(&body).unwrap()["books"], 0);
}

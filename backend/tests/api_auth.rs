//! B-05：後端整合測試 — 受保護端點認證行為
//!
//! - 受保護端點無 Token → 401
//! - 受保護端點帶有效 Token → 成功
//! - 公開端點無 Token → 成功
//! - 錯誤 Token → 401

use actix_web::{test, web, App};
use novel_backend::handlers::configure_api_routes;
use novel_backend::AppState;
use serde_json::Value;

/// 建立隔離的測試服務（獨立 temp 目錄的 SQLite/Redb/儲存）。
macro_rules! test_app {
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
        test::init_service(
            App::new()
                .app_data(web::Data::new(state))
                .configure(configure_api_routes),
        )
        .await
    }};
}

/// 註冊測試用戶並回傳 token（需先以 `test_app!()` 建立 srv）。
macro_rules! register_token {
    ($srv:expr) => {{
        let req = test::TestRequest::post()
            .uri("/api/auth/register")
            .set_json(serde_json::json!({
                "username": "tester",
                "password": "secret123",
                "email": "tester@test.local",
            }))
            .to_request();
        let resp = test::call_service(&$srv, req).await;
        assert!(resp.status().is_success(), "register should succeed");
        let body = test::read_body(resp).await;
        let json: Value = serde_json::from_slice(&body).expect("register json");
        json["token"].as_str().expect("token field").to_string()
    }};
}

#[actix_web::test]
async fn test_public_endpoint_without_token_succeeds() {
    let srv = test_app!();
    let req = test::TestRequest::get().uri("/api/books").to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 200, "public GET /api/books should succeed without token");
}

#[actix_web::test]
async fn test_protected_endpoint_without_token_is_unauthorized() {
    let srv = test_app!();
    let req = test::TestRequest::post()
        .uri("/api/books")
        .set_json(serde_json::json!({
            "title": "未授權", "author": "x", "status": "ongoing",
        }))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 401, "protected POST without token should be 401");
    let body = test::read_body(resp).await;
    let json: Value = serde_json::from_slice(&body).expect("error json");
    assert_eq!(json["error"], "unauthorized");
    assert!(json.get("message").is_some(), "error shape should contain message");
    assert!(json.get("detail").is_none(), "error shape should not contain detail");
}

#[actix_web::test]
async fn test_protected_endpoint_with_invalid_token_is_unauthorized() {
    let srv = test_app!();
    let req = test::TestRequest::post()
        .uri("/api/books")
        .insert_header(("Authorization", "Bearer invalid-token"))
        .set_json(serde_json::json!({
            "title": "x", "author": "y", "status": "ongoing",
        }))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 401);
}

#[actix_web::test]
async fn test_protected_endpoint_with_valid_token_succeeds() {
    let srv = test_app!();
    let token = register_token!(srv);

    let req = test::TestRequest::post()
        .uri("/api/books")
        .insert_header(("Authorization", format!("Bearer {token}")))
        .set_json(serde_json::json!({
            "title": "已授權書", "author": "y", "status": "ongoing",
        }))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 201, "protected POST with valid token should succeed");
}

#[actix_web::test]
async fn test_public_registration_disabled_after_first_admin() {
    let srv = test_app!();
    let token = register_token!(srv);

    // 第一位管理員建立後，公開註冊一律 403
    let req = test::TestRequest::post()
        .uri("/api/auth/register")
        .set_json(serde_json::json!({
            "username": "second",
            "password": "secret123",
        }))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 403, "public registration should be disabled");
    let body = test::read_body(resp).await;
    let json: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(json["error"], "forbidden");

    // 未登入不得新增管理員
    let req = test::TestRequest::post()
        .uri("/api/admin/users")
        .set_json(serde_json::json!({
            "username": "second",
            "password": "secret123",
        }))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 401);

    // 已登入管理員可從管理頁新增
    let req = test::TestRequest::post()
        .uri("/api/admin/users")
        .insert_header(("Authorization", format!("Bearer {token}")))
        .set_json(serde_json::json!({
            "username": "second",
            "password": "secret123",
            "email": "second@test.local",
        }))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 201, "admin should create new admins");
    let body = test::read_body(resp).await;
    let json: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(json["username"], "second");
    assert!(json.get("password_hash").is_none());
}

#[actix_web::test]
async fn test_users_endpoint_requires_token() {
    let srv = test_app!();

    // 無 Token → 401
    let req = test::TestRequest::get().uri("/api/users").to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 401);

    // 有效 Token → 200
    let token = register_token!(srv);
    let req = test::TestRequest::get()
        .uri("/api/users")
        .insert_header(("Authorization", format!("Bearer {token}")))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 200);
}

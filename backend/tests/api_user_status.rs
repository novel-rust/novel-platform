//! F-03/F-04：用戶詳情、狀態切換與禁用登入整合測試
//!
//! 注意：`/api/auth/register` 僅供首次安裝建立第一個管理員；
//! 後續管理員一律以已登入管理員呼叫 `POST /api/admin/users` 新增。
//! `/api/users/:id` 操作的是前端會員（users）。兩者已分離。

use actix_web::{test, web, App};
use novel_backend::handlers::configure_api_routes;
use novel_backend::AppState;
use serde_json::Value;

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
        let db = state.db.clone();
        let srv = test::init_service(
            App::new()
                .app_data(web::Data::new(state))
                .configure(configure_api_routes),
        )
        .await;
        (srv, db)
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
        (
            json["token"].as_str().unwrap().to_string(),
            json["user"]["id"].as_i64().unwrap(),
        )
    }};
}

macro_rules! create_admin {
    ($srv:expr, $auth:expr, $username:expr) => {{
        let req = test::TestRequest::post()
            .uri("/api/admin/users")
            .insert_header($auth.clone())
            .set_json(serde_json::json!({
                "username": $username, "password": "secret123",
            }))
            .to_request();
        let resp = test::call_service(&$srv, req).await;
        assert_eq!(resp.status(), 201, "admin create should succeed");
        let body = test::read_body(resp).await;
        let json: Value = serde_json::from_slice(&body).unwrap();
        json["id"].as_i64().unwrap()
    }};
}

macro_rules! insert_member {
    ($db:expr, $username:expr) => {{
        let result = sqlx::query(
            "INSERT INTO users (username, password_hash, email, status) VALUES (?1, 'x', NULL, 'active')",
        )
        .bind($username)
        .execute(&$db)
        .await
        .expect("insert member user");
        result.last_insert_rowid()
    }};
}

#[actix_web::test]
async fn test_user_detail_and_status_toggle() {
    let (srv, db) = test_app!();
    let (admin_token, _admin_id) = register_admin!(srv, "admin1");
    let target_id = insert_member!(db, "target1");
    let auth = ("Authorization", format!("Bearer {admin_token}"));

    // 詳情：200 且含 status=active、無 password_hash
    let uri = format!("/api/users/{target_id}");
    let req = test::TestRequest::get()
        .uri(&uri)
        .insert_header(auth.clone())
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 200);
    let body = test::read_body(resp).await;
    let json: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(json["status"], "active");
    assert!(json.get("password_hash").is_none());

    // 不存在 → 404
    let req = test::TestRequest::get()
        .uri("/api/users/999999")
        .insert_header(auth.clone())
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 404);

    // 非法狀態 → 400
    let uri = format!("/api/users/{target_id}/status");
    let req = test::TestRequest::put()
        .uri(&uri)
        .insert_header(auth.clone())
        .set_json(serde_json::json!({"status": "banned"}))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 400);

    // 切換 disabled → 200 且 status=disabled
    let req = test::TestRequest::put()
        .uri(&uri)
        .insert_header(auth.clone())
        .set_json(serde_json::json!({"status": "disabled"}))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 200);
    let body = test::read_body(resp).await;
    assert_eq!(
        serde_json::from_slice::<Value>(&body).unwrap()["status"],
        "disabled"
    );

    // 未登入切換 → 401
    let req = test::TestRequest::put()
        .uri(&uri)
        .set_json(serde_json::json!({"status": "active"}))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 401);
}

/// F-04：禁用管理員帳號登入回 403，啟用後恢復。
/// 前端會員登入不在 `/api/auth/login`（該端點只處理 admin_users）。
#[actix_web::test]
async fn test_disabled_user_cannot_login() {
    let (srv, _db) = test_app!();
    let (admin_token, _admin_id) = register_admin!(srv, "admin2");
    let auth = ("Authorization", format!("Bearer {admin_token}"));
    let target_id = create_admin!(srv, auth, "target2");

    // 禁用目標管理員
    let uri = format!("/api/admin/users/{target_id}/status");
    let req = test::TestRequest::put()
        .uri(&uri)
        .insert_header(auth.clone())
        .set_json(serde_json::json!({"status": "disabled"}))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 200);

    // 禁用後登入 → 403
    let req = test::TestRequest::post()
        .uri("/api/auth/login")
        .set_json(serde_json::json!({"username": "target2", "password": "secret123"}))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 403);
    let body = test::read_body(resp).await;
    let json: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(json["error"], "forbidden");

    // 啟用後登入 → 200
    let req = test::TestRequest::put()
        .uri(&uri)
        .insert_header(auth.clone())
        .set_json(serde_json::json!({"status": "active"}))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 200);

    let req = test::TestRequest::post()
        .uri("/api/auth/login")
        .set_json(serde_json::json!({"username": "target2", "password": "secret123"}))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 200);
}

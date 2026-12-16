//! 前台會員認證整合測試
//!
//! 涵蓋：
//! - 註冊 / 登入 / session / logout
//! - httpOnly cookie 與 Bearer 兩種憑證
//! - 角色隔離：member token 不可打管理 API、admin token 不可打會員 API
//! - 停用帳號阻擋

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

fn first_cookie(headers: &actix_web::http::header::HeaderMap) -> String {
    headers
        .get("set-cookie")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.split(';').next())
        .unwrap_or_default()
        .to_string()
}

#[actix_web::test]
async fn member_auth_flow_and_role_isolation() {
    let state = test_state!();
    let db = state.db.clone();
    let srv = test::init_service(
        App::new()
            .app_data(web::Data::new(state))
            .configure(configure_api_routes),
    )
    .await;

    // 註冊會員
    let req = test::TestRequest::post()
        .uri("/api/reader/auth/register")
        .set_json(serde_json::json!({
            "username": "reader1",
            "password": "secret123",
            "email": "reader1@example.com",
            "nickname": "小讀者",
        }))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 201);
    let cookie = first_cookie(resp.headers());
    assert!(cookie.starts_with("reader_session="));
    let body = test::read_body(resp).await;
    let json: Value = serde_json::from_slice(&body).unwrap();
    let member_token = json["token"].as_str().unwrap().to_string();
    assert_eq!(json["user"]["username"], "reader1");
    assert_eq!(json["user"]["nickname"], "小讀者");
    assert_eq!(json["user"]["email"], "reader1@example.com");
    assert_eq!(json["tokenType"], "bearer");
    let member_id = json["user"]["id"].as_i64().unwrap();

    // 重複註冊 → 409
    let req = test::TestRequest::post()
        .uri("/api/reader/auth/register")
        .set_json(serde_json::json!({
            "username": "reader1", "password": "secret123",
        }))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 409);

    // 未帶憑證的 session → 401
    let req = test::TestRequest::get()
        .uri("/api/reader/auth/session")
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 401);

    // Cookie session → 200
    let req = test::TestRequest::get()
        .uri("/api/reader/auth/session")
        .insert_header(("Cookie", cookie.clone()))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 200);
    let body = test::read_body(resp).await;
    let json: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(json["user"]["username"], "reader1");

    // Bearer session → 200
    let req = test::TestRequest::get()
        .uri("/api/reader/auth/session")
        .insert_header(("Authorization", format!("Bearer {member_token}")))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 200);

    // 錯誤密碼 → 401
    let req = test::TestRequest::post()
        .uri("/api/reader/auth/login")
        .set_json(serde_json::json!({
            "username": "reader1", "password": "wrong-password",
        }))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 401);

    // 正確登入 → 200 + cookie
    let req = test::TestRequest::post()
        .uri("/api/reader/auth/login")
        .set_json(serde_json::json!({
            "username": "reader1", "password": "secret123",
        }))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 200);
    assert!(first_cookie(resp.headers()).starts_with("reader_session="));

    // 管理員 token 不可用於會員 session → 403
    let req = test::TestRequest::post()
        .uri("/api/auth/register")
        .set_json(serde_json::json!({
            "username": "admin1", "password": "adminpass",
        }))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert!(resp.status().is_success());
    let body = test::read_body(resp).await;
    let admin_token = serde_json::from_slice::<Value>(&body).unwrap()["token"]
        .as_str()
        .unwrap()
        .to_string();

    let req = test::TestRequest::get()
        .uri("/api/reader/auth/session")
        .insert_header(("Authorization", format!("Bearer {admin_token}")))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 403);

    // 會員 token 不可用於管理寫入 → 403
    let req = test::TestRequest::post()
        .uri("/api/books")
        .insert_header(("Authorization", format!("Bearer {member_token}")))
        .set_json(serde_json::json!({
            "title": "不該建立", "author": "x", "status": "ongoing",
        }))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 403);

    // 停用會員：登入與舊 cookie 都應被擋
    sqlx::query("UPDATE users SET status = 'disabled' WHERE id = ?1")
        .bind(member_id as i32)
        .execute(&db)
        .await
        .unwrap();

    let req = test::TestRequest::post()
        .uri("/api/reader/auth/login")
        .set_json(serde_json::json!({
            "username": "reader1", "password": "secret123",
        }))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 403);

    let req = test::TestRequest::get()
        .uri("/api/reader/auth/session")
        .insert_header(("Cookie", cookie))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 403);

    // 重新啟用後登出：清除 cookie
    sqlx::query("UPDATE users SET status = 'active' WHERE id = ?1")
        .bind(member_id as i32)
        .execute(&db)
        .await
        .unwrap();

    let req = test::TestRequest::post()
        .uri("/api/reader/auth/logout")
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 200);
    let set_cookie = resp
        .headers()
        .get("set-cookie")
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default()
        .to_lowercase();
    assert!(set_cookie.contains("max-age=0"), "logout should expire cookie: {set_cookie}");
}

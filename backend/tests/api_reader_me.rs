//! 前台會員 API 整合測試
//!
//! 涵蓋：
//! - 會員登入 / session / 登出
//! - 個人資料讀取與修改、密碼變更
//! - 書架加入／列表／移出
//! - 閱讀歷史寫入／列表／移除
//! - 訊息列表／標記已讀／刪除
//! - 推薦好書投稿
//! - 未登入存取受保護端點 → 401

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
    ($srv:expr, $username:expr, $password:expr) => {{
        let req = test::TestRequest::post()
            .uri("/api/auth/register")
            .set_json(serde_json::json!({
                "username": $username, "password": $password,
            }))
            .to_request();
        let resp = test::call_service(&$srv, req).await;
        assert!(resp.status().is_success());
        let body = test::read_body(resp).await;
        let json: Value = serde_json::from_slice(&body).unwrap();
        let token = json["token"].as_str().unwrap().to_string();
        ("Authorization", format!("Bearer {token}"))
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
        (
            json["id"].as_i64().unwrap(),
            json["public_id"].as_i64().unwrap(),
        )
    }};
}

macro_rules! register_member {
    ($srv:expr, $username:expr, $password:expr) => {{
        let req = test::TestRequest::post()
            .uri("/api/reader/auth/register")
            .set_json(serde_json::json!({
                "username": $username, "password": $password,
                "email": concat!($username, "@example.com"),
                "nickname": $username,
            }))
            .to_request();
        let resp = test::call_service(&$srv, req).await;
        assert_eq!(resp.status(), 201);
        let cookie = resp
            .headers()
            .get("set-cookie")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.split(';').next())
            .unwrap_or_default()
            .to_string();
        let body = test::read_body(resp).await;
        let json: Value = serde_json::from_slice(&body).unwrap();
        let token = json["token"].as_str().unwrap().to_string();
        (cookie, token)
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

macro_rules! get_json {
    ($srv:expr, $uri:expr, $cookie:expr) => {{
        let req = test::TestRequest::get()
            .uri($uri)
            .insert_header(("Cookie", $cookie.clone()))
            .to_request();
        let resp = test::call_service(&$srv, req).await;
        let status = resp.status().as_u16();
        let body = test::read_body(resp).await;
        let json: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
        (status, json)
    }};
}

macro_rules! post_json {
    ($srv:expr, $uri:expr, $cookie:expr, $body:expr) => {{
        let req = test::TestRequest::post()
            .uri($uri)
            .insert_header(("Cookie", $cookie.clone()))
            .insert_header(("Content-Type", "application/json"))
            .set_json($body)
            .to_request();
        let resp = test::call_service(&$srv, req).await;
        let status = resp.status().as_u16();
        let body = test::read_body(resp).await;
        let json: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
        (status, json)
    }};
}

macro_rules! put_json {
    ($srv:expr, $uri:expr, $cookie:expr, $body:expr) => {{
        let req = test::TestRequest::put()
            .uri($uri)
            .insert_header(("Cookie", $cookie.clone()))
            .insert_header(("Content-Type", "application/json"))
            .set_json($body)
            .to_request();
        let resp = test::call_service(&$srv, req).await;
        let status = resp.status().as_u16();
        let body = test::read_body(resp).await;
        let json: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
        (status, json)
    }};
}

macro_rules! patch_json {
    ($srv:expr, $uri:expr, $cookie:expr, $body:expr) => {{
        let req = test::TestRequest::patch()
            .uri($uri)
            .insert_header(("Cookie", $cookie.clone()))
            .insert_header(("Content-Type", "application/json"))
            .set_json($body)
            .to_request();
        let resp = test::call_service(&$srv, req).await;
        let status = resp.status().as_u16();
        let body = test::read_body(resp).await;
        let json: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
        (status, json)
    }};
}

macro_rules! delete_req {
    ($srv:expr, $uri:expr, $cookie:expr) => {{
        let req = test::TestRequest::delete()
            .uri($uri)
            .insert_header(("Cookie", $cookie.clone()))
            .to_request();
        let resp = test::call_service(&$srv, req).await;
        (resp.status().as_u16(), first_cookie(resp.headers()))
    }};
}

#[actix_web::test]
async fn member_me_api_flow() {
    let state = test_state!();
    let db = state.db.clone();
    let srv = test::init_service(
        App::new()
            .app_data(web::Data::new(state.clone()))
            .configure(configure_api_routes),
    )
    .await;

    // 建立書籍
    let auth = register_admin!(srv, "meadmin", "{{SECRET_mead1}}");
    let (book_a_id, book_a_pid) = create_book!(srv, auth, "歷史測試書");
    let (_book_b_id, book_b_pid) = create_book!(srv, auth, "書架測試書");

    let req = test::TestRequest::post()
        .uri(&format!("/api/books/{book_a_id}/chapters"))
        .insert_header(auth.clone())
        .set_json(serde_json::json!({
            "chapter_num": 1, "chapter_title": "第一章", "content": "內容",
        }))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 201);

    // 註冊會員 A
    let (cookie_a, token_a) = register_member!(srv, "meuser_a", "{{SECRET_mea1}}");

    // 未登入存取 → 401
    let req = test::TestRequest::get().uri("/api/reader/me").to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 401);

    // session → 200
    let (status, json) = get_json!(srv, "/api/reader/me", cookie_a);
    assert_eq!(status, 200);
    assert_eq!(json["username"], "meuser_a");
    assert_eq!(json["nickname"], "meuser_a");

    // 修改個人資料
    let (status, _) = patch_json!(
        srv,
        "/api/reader/me",
        cookie_a,
        serde_json::json!({ "nickname": "新暱稱", "email": "new@example.com" })
    );
    assert_eq!(status, 200);
    let (status, json) = get_json!(srv, "/api/reader/me", cookie_a);
    assert_eq!(status, 200);
    assert_eq!(json["nickname"], "新暱稱");
    assert_eq!(json["email"], "new@example.com");

    // 修改密碼
    let (status, _) = put_json!(
        srv,
        "/api/reader/me/password",
        cookie_a,
        serde_json::json!({
            "currentPassword": "{{SECRET_mea1}}",
            "newPassword": "Abcd1234!",
        })
    );
    assert_eq!(status, 200);
    // 舊密碼應失效
    let req = test::TestRequest::post()
        .uri("/api/reader/auth/login")
        .set_json(serde_json::json!({
            "username": "meuser_a", "password": "{{SECRET_mea1}}",
        }))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 401);

    // --- 書架 ---
    let (status, _) = post_json!(
        srv,
        &format!("/api/reader/me/bookshelf/{book_b_pid}"),
        cookie_a,
        serde_json::json!({})
    );
    assert_eq!(status, 201);

    let (status, json) = get_json!(srv, "/api/reader/me/bookshelf?page=1&pageSize=20", cookie_a);
    assert_eq!(status, 200);
    assert_eq!(json["pagination"]["total"], 1);
    assert_eq!(json["items"][0]["id"], book_b_pid.to_string());
    assert_eq!(json["items"][0]["title"], "書架測試書");

    // 重複加入（冪等，仍 201）
    let (status, _) = post_json!(
        srv,
        &format!("/api/reader/me/bookshelf/{book_b_pid}"),
        cookie_a,
        serde_json::json!({})
    );
    assert_eq!(status, 201);

    // 移出
    let (status, _) = delete_req!(
        srv,
        &format!("/api/reader/me/bookshelf/{book_b_pid}"),
        cookie_a
    );
    assert_eq!(status, 200);
    let (status, json) = get_json!(srv, "/api/reader/me/bookshelf?page=1&pageSize=20", cookie_a);
    assert_eq!(status, 200);
    assert_eq!(json["pagination"]["total"], 0);

    // --- 閱讀歷史 ---
    let (status, _) = put_json!(
        srv,
        &format!("/api/reader/me/history/{book_a_pid}"),
        cookie_a,
        serde_json::json!({ "chapterNum": 1, "progress": 50 })
    );
    assert_eq!(status, 200);

    // 閱讀進度先寫入記憶體緩衝；手動觸發批量落盤後再查詢。
    state
        .stats
        .flush_reading_progress(&db)
        .await
        .expect("flush reading progress");

    let (status, json) = get_json!(srv, "/api/reader/me/history?page=1&pageSize=20", cookie_a);
    assert_eq!(status, 200);
    assert_eq!(json["pagination"]["total"], 1);
    assert_eq!(json["items"][0]["id"], book_a_pid.to_string());
    assert_eq!(json["items"][0]["title"], "歷史測試書");
    assert_eq!(json["items"][0]["chapterNum"], 1);
    assert_eq!(json["items"][0]["progress"], 50);

    let (status, _) = delete_req!(
        srv,
        &format!("/api/reader/me/history/{book_a_pid}"),
        cookie_a
    );
    assert_eq!(status, 200);
    let (status, json) = get_json!(srv, "/api/reader/me/history?page=1&pageSize=20", cookie_a);
    assert_eq!(status, 200);
    assert_eq!(json["pagination"]["total"], 0);

    // --- 訊息（直接插入測試資料）---
    // 從 token 解碼取得 user_id
    use jsonwebtoken::{decode, DecodingKey, Validation};
    let claims = decode::<novel_backend::handlers::auth_guard::Claims>(
        &token_a,
        &DecodingKey::from_secret("dev-only-hmac-secret-change-in-production".as_bytes()),
        &Validation::new(jsonwebtoken::Algorithm::HS256),
    )
    .expect("decode token");
    let user_id = claims.claims.sub as i32;

    sqlx::query(
        "INSERT INTO messages (user_id, type, title, content, is_read) VALUES \
         (?1, 'system', '歡迎', '歡迎加入', 0), \
         (?1, 'reply', '回覆', '有人回覆你了', 1)",
    )
    .bind(user_id)
    .execute(&db)
    .await
    .unwrap();

    let (status, json) = get_json!(srv, "/api/reader/me/messages?page=1&pageSize=20", cookie_a);
    assert_eq!(status, 200);
    assert_eq!(json["pagination"]["total"], 2);
    let items = json["items"].as_array().unwrap();
    let unread = items
        .iter()
        .find(|m| m["isRead"] == false)
        .expect("應有未讀訊息");
    let read = items
        .iter()
        .find(|m| m["isRead"] == true)
        .expect("應有已讀訊息");
    let msg_id = unread["id"].as_i64().unwrap() as i32;
    let other_msg_id = read["id"].as_i64().unwrap() as i32;

    // 標記已讀
    let (status, _) = patch_json!(
        srv,
        &format!("/api/reader/me/messages/{msg_id}"),
        cookie_a,
        serde_json::json!({})
    );
    assert_eq!(status, 200);

    // 刪除另一筆
    let (status, _) = delete_req!(
        srv,
        &format!("/api/reader/me/messages/{other_msg_id}"),
        cookie_a
    );
    assert_eq!(status, 200);

    // --- 推薦投稿 ---
    let (status, _) = post_json!(
        srv,
        "/api/reader/recommendations",
        cookie_a,
        serde_json::json!({
            "title": "推薦這本書",
            "author": "某作者",
            "description": "很好看",
            "sourceUrl": "https://example.com",
        })
    );
    assert_eq!(status, 201);

    // 未登入投稿 → 401
    let req = test::TestRequest::post()
        .uri("/api/reader/recommendations")
        .set_json(serde_json::json!({ "title": "x", "author": "y" }))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 401);

    // --- 登出 ---
    let req = test::TestRequest::post()
        .uri("/api/reader/auth/logout")
        .insert_header(("Cookie", cookie_a.clone()))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 200);
    let logout_cookie = resp
        .headers()
        .get("set-cookie")
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default()
        .to_lowercase();
    assert!(
        logout_cookie.contains("max-age=0"),
        "登出應清除 cookie: {logout_cookie}"
    );
}

#[actix_web::test]
async fn member_isolation() {
    let state = test_state!();
    let srv = test::init_service(
        App::new()
            .app_data(web::Data::new(state))
            .configure(configure_api_routes),
    )
    .await;

    let (_cookie_a, _) = register_member!(srv, "iso_a", "{{SECRET_isoa}}");
    let (cookie_b, _) = register_member!(srv, "iso_b", "{{SECRET_isob}}");

    // A 沒有書架資料，B 也不應該看到 A 的資料（兩者都獨立）
    let (status, json) = get_json!(srv, "/api/reader/me/bookshelf?page=1&pageSize=20", cookie_b);
    assert_eq!(status, 200);
    assert_eq!(json["pagination"]["total"], 0);
}

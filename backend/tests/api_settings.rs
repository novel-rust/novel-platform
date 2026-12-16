//! G-03：設置端點整合測試 — 受保護、讀寫、驗證

use actix_web::{test, web, App};
use novel_backend::handlers::configure_api_routes;
use novel_backend::AppState;
use serde_json::Value;

#[actix_web::test]
async fn test_settings_get_put() {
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

    // 未登入 → 401
    let req = test::TestRequest::get().uri("/api/settings").to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 401);

    // 註冊取得 token
    let req = test::TestRequest::post()
        .uri("/api/auth/register")
        .set_json(serde_json::json!({
            "username": "tester", "password": "secret123",
        }))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    let body = test::read_body(resp).await;
    let token = serde_json::from_slice::<Value>(&body).unwrap()["token"]
        .as_str()
        .unwrap()
        .to_string();
    let auth = ("Authorization", format!("Bearer {token}"));

    // GET 初始為空物件
    let req = test::TestRequest::get().uri("/api/settings").insert_header(auth.clone()).to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 200);
    let body = test::read_body(resp).await;
    assert_eq!(serde_json::from_slice::<Value>(&body).unwrap(), serde_json::json!({}));

    // PUT 寫入 → 回傳更新後全部
    let req = test::TestRequest::put()
        .uri("/api/settings")
        .insert_header(auth.clone())
        .set_json(serde_json::json!({"site_title": "小說站", "site_description": "描述"}))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 200);
    let body = test::read_body(resp).await;
    let json: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(json["site_title"], "小說站");

    // GET 讀回
    let req = test::TestRequest::get().uri("/api/settings").insert_header(auth.clone()).to_request();
    let resp = test::call_service(&srv, req).await;
    let body = test::read_body(resp).await;
    let json: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(json["site_description"], "描述");

    // 非字串值 → 400
    let req = test::TestRequest::put()
        .uri("/api/settings")
        .insert_header(auth.clone())
        .set_json(serde_json::json!({"site_title": 123}))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 400);

    // 空物件 → 400
    let req = test::TestRequest::put()
        .uri("/api/settings")
        .insert_header(auth.clone())
        .set_json(serde_json::json!({}))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 400);
}

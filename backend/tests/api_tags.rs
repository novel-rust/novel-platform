//! 標籤端點整合測試 — 種子、CRUD、書籍關聯全量取代

use actix_web::{test, web, App};
use novel_backend::handlers::configure_api_routes;
use novel_backend::AppState;
use serde_json::Value;

#[actix_web::test]
async fn test_tags_flow() {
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

    // 種子標籤存在且含分組
    let req = test::TestRequest::get().uri("/api/tags").to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 200);
    let body = test::read_body(resp).await;
    let tags: Value = serde_json::from_slice(&body).unwrap();
    assert!(tags.as_array().unwrap().len() >= 40, "seed tags should be many");
    assert!(tags.as_array().unwrap().iter().any(|t| t["name"] == "都市" && t["group_name"] == "題材"));

    // 未登入新增 → 401
    let req = test::TestRequest::post()
        .uri("/api/tags")
        .set_json(serde_json::json!({"name": "新標籤", "group_name": "題材"}))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 401);

    // 新增標籤
    let req = test::TestRequest::post()
        .uri("/api/tags")
        .insert_header(auth.clone())
        .set_json(serde_json::json!({"name": "新標籤", "group_name": "題材"}))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 201);
    let body = test::read_body(resp).await;
    let new_tag_id = serde_json::from_slice::<Value>(&body).unwrap()["id"].as_i64().unwrap();

    // 建立書籍並設定標籤
    let req = test::TestRequest::post()
        .uri("/api/books")
        .insert_header(auth.clone())
        .set_json(serde_json::json!({
            "title": "標籤書", "author": "a", "status": "ongoing",
        }))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    let body = test::read_body(resp).await;
    let book_id = serde_json::from_slice::<Value>(&body).unwrap()["id"].as_i64().unwrap();

    let uri = format!("/api/books/{book_id}/tags");
    let req = test::TestRequest::put()
        .uri(&uri)
        .insert_header(auth.clone())
        .set_json(serde_json::json!({"tag_ids": [new_tag_id]}))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 200);
    let body = test::read_body(resp).await;
    let saved: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(saved.as_array().unwrap().len(), 1);
    assert_eq!(saved[0]["name"], "新標籤");

    // GET 讀回
    let req = test::TestRequest::get().uri(&uri).to_request();
    let resp = test::call_service(&srv, req).await;
    let body = test::read_body(resp).await;
    assert_eq!(serde_json::from_slice::<Value>(&body).unwrap().as_array().unwrap().len(), 1);

    // 全量取代為空
    let req = test::TestRequest::put()
        .uri(&uri)
        .insert_header(auth.clone())
        .set_json(serde_json::json!({"tag_ids": []}))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    let body = test::read_body(resp).await;
    assert_eq!(serde_json::from_slice::<Value>(&body).unwrap(), serde_json::json!([]));

    // 刪除標籤
    let uri = format!("/api/tags/{new_tag_id}");
    let req = test::TestRequest::delete().uri(&uri).insert_header(auth).to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 200);
}

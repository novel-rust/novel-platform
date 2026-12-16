//! 精選榜單整合測試 — 加入、排序、移除

use actix_web::{test, web, App};
use novel_backend::handlers::configure_api_routes;
use novel_backend::AppState;
use serde_json::Value;

#[actix_web::test]
async fn test_curated_flow() {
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

    // 非法 list_type → 400
    let req = test::TestRequest::get().uri("/api/curated?list_type=bad").to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 400);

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

    // 建兩本書
    let mut book_ids = Vec::new();
    for title in ["書A", "書B"] {
        let req = test::TestRequest::post()
            .uri("/api/books")
            .insert_header(auth.clone())
            .set_json(serde_json::json!({
                "title": title, "author": "a", "status": "ongoing",
            }))
            .to_request();
        let resp = test::call_service(&srv, req).await;
        assert_eq!(resp.status(), 201);
        let body = test::read_body(resp).await;
        book_ids.push(serde_json::from_slice::<Value>(&body).unwrap()["id"].as_i64().unwrap());
    }

    // 未登入加入 → 401
    let req = test::TestRequest::post()
        .uri("/api/curated")
        .set_json(serde_json::json!({"list_type": "strongly", "book_id": book_ids[0]}))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 401);

    // 加入兩本
    for id in &book_ids {
        let req = test::TestRequest::post()
            .uri("/api/curated")
            .insert_header(auth.clone())
            .set_json(serde_json::json!({"list_type": "strongly", "book_id": id}))
            .to_request();
        let resp = test::call_service(&srv, req).await;
        assert_eq!(resp.status(), 201);
    }

    // 重複加入 → 409
    let req = test::TestRequest::post()
        .uri("/api/curated")
        .insert_header(auth.clone())
        .set_json(serde_json::json!({"list_type": "strongly", "book_id": book_ids[0]}))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 409);

    // 列表依加入順序
    let req = test::TestRequest::get().uri("/api/curated?list_type=strongly").to_request();
    let resp = test::call_service(&srv, req).await;
    let body = test::read_body(resp).await;
    let list: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(list.as_array().unwrap().len(), 2);
    assert_eq!(list[0]["book_id"], book_ids[0]);
    let first_item_id = list[0]["id"].as_i64().unwrap();

    // 反轉排序
    let req = test::TestRequest::put()
        .uri("/api/curated/reorder")
        .insert_header(auth.clone())
        .set_json(serde_json::json!({"list_type": "strongly", "book_ids": [book_ids[1], book_ids[0]]}))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 200);
    let body = test::read_body(resp).await;
    let list: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(list[0]["book_id"], book_ids[1]);

    // 移除第一筆
    let uri = format!("/api/curated/{first_item_id}");
    let req = test::TestRequest::delete().uri(&uri).insert_header(auth.clone()).to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 200);

    let req = test::TestRequest::get().uri("/api/curated?list_type=strongly").to_request();
    let resp = test::call_service(&srv, req).await;
    let body = test::read_body(resp).await;
    assert_eq!(serde_json::from_slice::<Value>(&body).unwrap().as_array().unwrap().len(), 1);
}

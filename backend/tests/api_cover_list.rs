//! 封面管理整合測試 — 列表含關聯、僅刪無關聯

use actix_web::{test, web, App};
use novel_backend::handlers::configure_api_routes;
use novel_backend::AppState;
use serde_json::Value;

fn multipart_body(filename: &str, data: &[u8]) -> Vec<u8> {
    let boundary = "----TestBoundary1234";
    let mut body = Vec::new();
    body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
    body.extend_from_slice(
        format!(
            "Content-Disposition: form-data; name=\"file\"; filename=\"{filename}\"\r\nContent-Type: image/png\r\n\r\n"
        )
        .as_bytes(),
    );
    body.extend_from_slice(data);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    body
}

#[actix_web::test]
async fn test_cover_list_and_delete() {
    let dir = std::env::temp_dir().join(format!("novel-test-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).expect("create temp dir");
    // 封面檔案存放於相對路徑 data/covers，切換工作目錄以隔離其他測試，
    // 避免平行測試共用真實 data/covers 目錄造成互相刪除
    std::env::set_current_dir(&dir).expect("chdir to temp dir");
    // AppState 使用預設 data/ 相對路徑，本測試僅測路由邏輯（列表讀 data/covers 目錄）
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

    // 上傳封面（存至 data/covers，測試用真實目錄）
    let png = [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 9, 9];
    let req = test::TestRequest::post()
        .uri("/api/covers")
        .insert_header(auth.clone())
        .insert_header((
            "Content-Type",
            "multipart/form-data; boundary=----TestBoundary1234",
        ))
        .set_payload(multipart_body("c.png", &png))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 200);
    let body = test::read_body(resp).await;
    let json: Value = serde_json::from_slice(&body).unwrap();
    let filename = json["filename"].as_str().unwrap().to_string();
    let url = json["url"].as_str().unwrap().to_string();

    // 列表含該封面且無關聯
    let req = test::TestRequest::get()
        .uri("/api/covers")
        .insert_header(auth.clone())
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 200);
    let body = test::read_body(resp).await;
    let list: Value = serde_json::from_slice(&body).unwrap();
    let found = list["covers"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["filename"] == filename);
    assert!(found.is_some(), "uploaded cover should be listed");
    assert_eq!(found.unwrap()["url"], url);
    assert_eq!(found.unwrap()["books"], serde_json::json!([]));

    // 建立書籍並關聯封面
    let req = test::TestRequest::post()
        .uri("/api/books")
        .insert_header(auth.clone())
        .set_json(serde_json::json!({
            "title": "封面書", "author": "a", "status": "ongoing", "cover": url,
        }))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 201);

    // 列表顯示關聯書籍
    let req = test::TestRequest::get()
        .uri("/api/covers")
        .insert_header(auth.clone())
        .to_request();
    let resp = test::call_service(&srv, req).await;
    let body = test::read_body(resp).await;
    let list: Value = serde_json::from_slice(&body).unwrap();
    let found = list["covers"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["filename"] == filename)
        .unwrap();
    assert_eq!(found["books"].as_array().unwrap().len(), 1);
    assert_eq!(found["books"][0]["title"], "封面書");

    // 有關聯者刪除 → 409
    let uri = format!("/api/covers/{filename}");
    let req = test::TestRequest::delete()
        .uri(&uri)
        .insert_header(auth.clone())
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 409);

    // 建立無關聯封面並刪除 → 200
    let req = test::TestRequest::post()
        .uri("/api/covers")
        .insert_header(auth.clone())
        .insert_header((
            "Content-Type",
            "multipart/form-data; boundary=----TestBoundary1234",
        ))
        .set_payload(multipart_body("orphan.png", &png))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    let body = test::read_body(resp).await;
    let orphan = serde_json::from_slice::<Value>(&body).unwrap()["filename"]
        .as_str()
        .unwrap()
        .to_string();
    let uri = format!("/api/covers/{orphan}");
    let req = test::TestRequest::delete()
        .uri(&uri)
        .insert_header(auth.clone())
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 200);

    // 未登入列表 → 401
    let req = test::TestRequest::get().uri("/api/covers").to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 401);
}

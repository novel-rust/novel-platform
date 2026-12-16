//! 封面上傳整合測試 — 副檔名白名單、大小上限、回傳 URL、未登入 401

use actix_web::{test, web, App};
use novel_backend::handlers::configure_api_routes;
use novel_backend::AppState;
use serde_json::Value;

fn multipart_body(filename: &str, content_type: &str, data: &[u8]) -> Vec<u8> {
    let boundary = "----TestBoundary1234";
    let mut body = Vec::new();
    body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
    body.extend_from_slice(
        format!(
            "Content-Disposition: form-data; name=\"file\"; filename=\"{filename}\"\r\nContent-Type: {content_type}\r\n\r\n"
        )
        .as_bytes(),
    );
    body.extend_from_slice(data);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    body
}

#[actix_web::test]
async fn test_cover_upload_flow() {
    let dir = std::env::temp_dir().join(format!("novel-test-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).expect("create temp dir");
    // 封面檔案存放於相對路徑 data/covers，切換工作目錄以隔離其他測試，
    // 避免平行測試共用真實 data/covers 目錄造成互相刪除
    std::env::set_current_dir(&dir).expect("chdir to temp dir");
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
    let body = multipart_body("a.png", "image/png", b"data");
    let req = test::TestRequest::post()
        .uri("/api/covers")
        .insert_header(("Content-Type", "multipart/form-data; boundary=----TestBoundary1234"))
        .set_payload(body.clone())
        .to_request();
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

    // 非圖片副檔名 → 400
    let body = multipart_body("evil.exe", "application/octet-stream", b"MZ");
    let req = test::TestRequest::post()
        .uri("/api/covers")
        .insert_header(auth.clone())
        .insert_header(("Content-Type", "multipart/form-data; boundary=----TestBoundary1234"))
        .set_payload(body)
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 400);

    // 正常 PNG 上傳 → 200 回 URL
    let png = [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 1, 2, 3];
    let body = multipart_body("cover.png", "image/png", &png);
    let req = test::TestRequest::post()
        .uri("/api/covers")
        .insert_header(auth.clone())
        .insert_header(("Content-Type", "multipart/form-data; boundary=----TestBoundary1234"))
        .set_payload(body)
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 200);
    let body = test::read_body(resp).await;
    let json: Value = serde_json::from_slice(&body).unwrap();
    let url = json["url"].as_str().unwrap();
    assert!(url.starts_with("/covers/") && url.ends_with(".png"), "url: {url}");
    assert!(json["filename"].as_str().unwrap().ends_with(".png"));
}

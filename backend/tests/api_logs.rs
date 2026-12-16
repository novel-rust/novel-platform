//! 系統日誌 API 整合測試

use actix_web::{test, web, App};
use argon2::{Argon2, PasswordHash};
use novel_backend::handlers::configure_api_routes;
use novel_backend::AppState;
use serde_json::Value;

#[actix_web::test]
async fn logs_api_list_read_download() {
    let dir = std::env::temp_dir().join(format!("novel-log-test-{}", uuid::Uuid::new_v4()));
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

    // 註冊後台管理員
    let req = test::TestRequest::post()
        .uri("/api/auth/register")
        .set_json(serde_json::json!({"username":"admin","password":"Admin123!"}))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert!(resp.status().is_success(), "register should succeed");
    let body = test::read_body(resp).await;
    let token: Value = serde_json::from_slice(&body).unwrap();
    let token = token["token"].as_str().unwrap().to_string();
    let auth = ("Authorization", format!("Bearer {token}"));

    // 手動塞一筆假日誌讓列表不為空
    let date = chrono::Local::now().date_naive();
    std::fs::create_dir_all("data/logs").unwrap();
    std::fs::write(
        format!("data/logs/server-{}.log", date),
        "2026-01-01 00:00:00.000 [INFO] test line one\n2026-01-01 00:00:01.000 [INFO] test line two\n",
    )
    .unwrap();

    // 列表
    let req = test::TestRequest::get()
        .uri("/api/admin/logs")
        .insert_header(auth.clone())
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 200);
    let body = test::read_body(resp).await;
    let j: Value = serde_json::from_slice(&body).unwrap();
    assert!(j["files"].as_array().unwrap().len() >= 1);

    // 讀取當日日誌尾部
    let req = test::TestRequest::get()
        .uri(&format!("/api/admin/logs/{}", date))
        .insert_header(auth.clone())
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 200);
    let body = test::read_body(resp).await;
    assert!(String::from_utf8_lossy(&body).contains("test line one"));

    // 下載 raw
    let req = test::TestRequest::get()
        .uri(&format!("/api/admin/logs/{}/download?format=raw", date))
        .insert_header(auth.clone())
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 200);
    let headers = resp.headers().clone();
    assert!(headers.get("content-disposition").unwrap().to_str().unwrap().contains("server-"));

    // 下載 zst（會現場壓縮 .log）
    let req = test::TestRequest::get()
        .uri(&format!("/api/admin/logs/{}/download?format=zst", date))
        .insert_header(auth)
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 200);
    let headers = resp.headers().clone();
    assert_eq!(headers.get("content-type").unwrap().to_str().unwrap(), "application/zstd");

    // 清理臨時日誌，避免汙染 dev 資料
    let _ = std::fs::remove_file(format!("data/logs/server-{}.log", date));
    let _ = std::fs::remove_file(format!("data/logs/server-{}.log.zst", date));
}

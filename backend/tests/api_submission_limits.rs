//! 每日提交上限測試
//!
//! - 錯誤回報：會員每日 5 條、訪客（同 IP）1 條
//! - 推薦投稿：會員每日 5 條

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

macro_rules! call_json {
    ($srv:expr, $req:expr $(,)?) => {{
        let resp = test::call_service(&$srv, $req).await;
        let status = resp.status().as_u16();
        let body = test::read_body(resp).await;
        let json: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
        (status, json)
    }};
}

#[actix_web::test]
async fn daily_submission_limits() {
    let state = test_state!();
    let srv = test::init_service(
        App::new()
            .app_data(web::Data::new(state))
            .configure(configure_api_routes),
    )
    .await;

    // 管理員 + 書籍 + 章節
    let (_, admin) = call_json!(
        srv,
        test::TestRequest::post()
            .uri("/api/auth/register")
            .set_json(serde_json::json!({
                "username": "limitadmin", "password": "{{SECRET_l1m1tadm1n}}",
            }))
            .to_request(),
    );
    let admin_auth = ("Authorization", format!("Bearer {}", admin["token"].as_str().unwrap()));

    let (_, book) = call_json!(
        srv,
        test::TestRequest::post()
            .uri("/api/books")
            .insert_header(admin_auth.clone())
            .set_json(serde_json::json!({
                "title": "上限測試書", "author": "作者", "status": "ongoing",
            }))
            .to_request(),
    );
    let book_id = book["id"].as_i64().unwrap();
    let book_public_id = book["public_id"].as_i64().unwrap();
    let (_, chapter) = call_json!(
        srv,
        test::TestRequest::post()
            .uri(&format!("/api/books/{book_id}/chapters"))
            .insert_header(admin_auth)
            .set_json(serde_json::json!({
                "chapter_num": 1, "chapter_title": "第一章", "content": "內容",
            }))
            .to_request(),
    );
    let chapter_public_id = chapter["public_id"].as_i64().unwrap();

    let report_body = serde_json::json!({
        "bookId": book_public_id.to_string(),
        "chapterId": chapter_public_id.to_string(),
        "reason": "測試回報",
    });

    // 訪客：第 1 次成功，第 2 次 429
    let (status, _) = call_json!(
        srv,
        test::TestRequest::post()
            .uri("/api/reader/error-reports")
            .set_json(report_body.clone())
            .to_request(),
    );
    assert_eq!(status, 201);
    let (status, _) = call_json!(
        srv,
        test::TestRequest::post()
            .uri("/api/reader/error-reports")
            .set_json(report_body.clone())
            .to_request(),
    );
    assert_eq!(status, 429);

    // 會員：錯誤回報每日 5 次
    let (_, member) = call_json!(
        srv,
        test::TestRequest::post()
            .uri("/api/auth/member/register")
            .set_json(serde_json::json!({
                "username": "limitmember", "password": "{{SECRET_l1m1tm3mber}}",
            }))
            .to_request(),
    );
    let member_auth = (
        "Authorization",
        format!("Bearer {}", member["token"].as_str().unwrap()),
    );

    for _ in 0..5 {
        let (status, _) = call_json!(
            srv,
            test::TestRequest::post()
                .uri("/api/reader/error-reports")
                .insert_header(member_auth.clone())
                .set_json(report_body.clone())
                .to_request(),
        );
        assert_eq!(status, 201);
    }
    let (status, _) = call_json!(
        srv,
        test::TestRequest::post()
            .uri("/api/reader/error-reports")
            .insert_header(member_auth.clone())
            .set_json(report_body)
            .to_request(),
    );
    assert_eq!(status, 429);

    // 會員：推薦投稿每日 5 次
    for index in 0..5 {
        let (status, _) = call_json!(
            srv,
            test::TestRequest::post()
                .uri("/api/reader/recommendations")
                .insert_header(member_auth.clone())
                .set_json(serde_json::json!({
                    "title": format!("推薦書{index}"),
                    "author": "作者",
                    "description": "簡介",
                    "sourceUrl": "https://example.com",
                }))
                .to_request(),
        );
        assert_eq!(status, 201);
    }
    let (status, _) = call_json!(
        srv,
        test::TestRequest::post()
            .uri("/api/reader/recommendations")
            .insert_header(member_auth)
            .set_json(serde_json::json!({
                "title": "超額推薦", "author": "作者",
                "description": "簡介", "sourceUrl": "https://example.com",
            }))
            .to_request(),
    );
    assert_eq!(status, 429);
}

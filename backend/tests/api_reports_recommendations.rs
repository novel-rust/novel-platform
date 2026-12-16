//! 錯誤回報與推薦投稿整合測試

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

macro_rules! read_json {
    ($srv:expr, $req:expr $(,)?) => {{
        let resp = test::call_service(&$srv, $req).await;
        assert!(resp.status().is_success(), "status: {}", resp.status());
        let body = test::read_body(resp).await;
        serde_json::from_slice::<Value>(&body).unwrap()
    }};
}

#[actix_web::test]
async fn error_report_and_recommendation_lifecycle() {
    let state = test_state!();
    let srv = test::init_service(
        App::new()
            .app_data(web::Data::new(state))
            .configure(configure_api_routes),
    )
    .await;

    // 管理員
    let admin = read_json!(
        srv,
        test::TestRequest::post()
            .uri("/api/auth/register")
            .set_json(serde_json::json!({
                "username": "reportadmin", "password": "{{SECRET_repa5dm1n}}",
            }))
            .to_request(),
    );
    let admin_auth = (
        "Authorization",
        format!("Bearer {}", admin["token"].as_str().unwrap()),
    );

    // 書籍 + 章節
    let book = read_json!(
        srv,
        test::TestRequest::post()
            .uri("/api/books")
            .insert_header(admin_auth.clone())
            .set_json(serde_json::json!({
                "title": "回報測試書", "author": "作者", "status": "ongoing",
            }))
            .to_request(),
    );
    let book_id = book["id"].as_i64().unwrap();
    let book_public_id = book["public_id"].as_i64().unwrap();
    let chapter = read_json!(
        srv,
        test::TestRequest::post()
            .uri(&format!("/api/books/{book_id}/chapters"))
            .insert_header(admin_auth.clone())
            .set_json(serde_json::json!({
                "chapter_num": 1, "chapter_title": "第一章", "content": "章節內容",
            }))
            .to_request(),
    );
    let chapter_public_id = chapter["public_id"].as_i64().unwrap();

    // 公開提交錯誤回報
    read_json!(
        srv,
        test::TestRequest::post()
            .uri("/api/reader/error-reports")
            .set_json(serde_json::json!({
                "bookId": book_public_id.to_string(),
                "chapterId": chapter_public_id.to_string(),
                "reason": "這段落有錯字",
            }))
            .to_request(),
    );

    let list = read_json!(
        srv,
        test::TestRequest::get()
            .uri("/api/error-reports")
            .insert_header(admin_auth.clone())
            .to_request(),
    );
    assert_eq!(list["pagination"]["total"], 1);
    assert_eq!(list["items"][0]["bookTitle"], "回報測試書");
    assert_eq!(list["items"][0]["chapterTitle"], "第一章");
    assert_eq!(list["items"][0]["status"], "pending");
    let report_id = list["items"][0]["id"].as_i64().unwrap();

    // 標記已處理 → 刪除
    read_json!(
        srv,
        test::TestRequest::patch()
            .uri(&format!("/api/error-reports/{report_id}"))
            .insert_header(admin_auth.clone())
            .set_json(serde_json::json!({ "status": "resolved" }))
            .to_request(),
    );
    let list = read_json!(
        srv,
        test::TestRequest::get()
            .uri("/api/error-reports?status=resolved")
            .insert_header(admin_auth.clone())
            .to_request(),
    );
    assert_eq!(list["pagination"]["total"], 1);

    read_json!(
        srv,
        test::TestRequest::delete()
            .uri(&format!("/api/error-reports/{report_id}"))
            .insert_header(admin_auth.clone())
            .to_request(),
    );
    let list = read_json!(
        srv,
        test::TestRequest::get()
            .uri("/api/error-reports")
            .insert_header(admin_auth.clone())
            .to_request(),
    );
    assert_eq!(list["pagination"]["total"], 0);

    // 會員提交推薦
    let member = read_json!(
        srv,
        test::TestRequest::post()
            .uri("/api/auth/member/register")
            .set_json(serde_json::json!({
                "username": "recmember", "password": "{{SECRET_recm3mber}}",
            }))
            .to_request(),
    );
    let member_auth = (
        "Authorization",
        format!("Bearer {}", member["token"].as_str().unwrap()),
    );
    // 會員回報錯誤 → 管理員確認處理 → 會員收到通知
    read_json!(
        srv,
        test::TestRequest::post()
            .uri("/api/reader/error-reports")
            .insert_header(member_auth.clone())
            .set_json(serde_json::json!({
                "bookId": book_public_id.to_string(),
                "chapterId": chapter_public_id.to_string(),
                "reason": "會員回報的錯誤",
            }))
            .to_request(),
    );

    let reports = read_json!(
        srv,
        test::TestRequest::get()
            .uri("/api/error-reports")
            .insert_header(admin_auth.clone())
            .to_request(),
    );
    let member_report_id = reports["items"][0]["id"].as_i64().unwrap();
    assert_eq!(reports["items"][0]["userId"].as_i64(), Some(member["user"]["id"].as_i64().unwrap()));

    read_json!(
        srv,
        test::TestRequest::patch()
            .uri(&format!("/api/error-reports/{member_report_id}"))
            .insert_header(admin_auth.clone())
            .set_json(serde_json::json!({ "status": "resolved" }))
            .to_request(),
    );

    let messages = read_json!(
        srv,
        test::TestRequest::get()
            .uri("/api/reader/me/messages")
            .insert_header(member_auth.clone())
            .to_request(),
    );
    assert_eq!(messages["pagination"]["total"], 1);
    assert_eq!(messages["items"][0]["title"], "錯誤回報已處理");

    read_json!(
        srv,
        test::TestRequest::post()
            .uri("/api/reader/recommendations")
            .insert_header(member_auth.clone())
            .set_json(serde_json::json!({
                "title": "被推薦的書", "author": "推薦作者",
                "description": "很好看的書", "sourceUrl": "https://example.com/book",
            }))
            .to_request(),
    );

    let list = read_json!(
        srv,
        test::TestRequest::get()
            .uri("/api/recommendations")
            .insert_header(admin_auth.clone())
            .to_request(),
    );
    assert_eq!(list["pagination"]["total"], 1);
    assert_eq!(list["items"][0]["status"], "pending");
    let recommendation_id = list["items"][0]["id"].as_i64().unwrap();

    read_json!(
        srv,
        test::TestRequest::patch()
            .uri(&format!("/api/recommendations/{recommendation_id}"))
            .insert_header(admin_auth.clone())
            .set_json(serde_json::json!({ "status": "approved" }))
            .to_request(),
    );
    let list = read_json!(
        srv,
        test::TestRequest::get()
            .uri("/api/recommendations?status=approved")
            .insert_header(admin_auth.clone())
            .to_request(),
    );
    assert_eq!(list["pagination"]["total"], 1);

    // 通過後會員收到第二則通知；改回待處理不得再發訊息
    let messages = read_json!(
        srv,
        test::TestRequest::get()
            .uri("/api/reader/me/messages")
            .insert_header(member_auth.clone())
            .to_request(),
    );
    assert_eq!(messages["pagination"]["total"], 2);
    assert_eq!(messages["items"][0]["title"], "推薦投稿已通過");

    read_json!(
        srv,
        test::TestRequest::patch()
            .uri(&format!("/api/recommendations/{recommendation_id}"))
            .insert_header(admin_auth.clone())
            .set_json(serde_json::json!({ "status": "pending" }))
            .to_request(),
    );
    let messages = read_json!(
        srv,
        test::TestRequest::get()
            .uri("/api/reader/me/messages")
            .insert_header(member_auth.clone())
            .to_request(),
    );
    assert_eq!(messages["pagination"]["total"], 2, "改回待處理不應發訊息");

    read_json!(
        srv,
        test::TestRequest::delete()
            .uri(&format!("/api/recommendations/{recommendation_id}"))
            .insert_header(admin_auth.clone())
            .to_request(),
    );
    let list = read_json!(
        srv,
        test::TestRequest::get()
            .uri("/api/recommendations")
            .insert_header(admin_auth)
            .to_request(),
    );
    assert_eq!(list["pagination"]["total"], 0);
}

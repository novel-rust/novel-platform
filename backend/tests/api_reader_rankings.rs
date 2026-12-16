//! 讀者端排行榜 API 整合測試
//!
//! 涵蓋 `GET /api/reader/rankings`：
//! - 四種榜單（recommend / new / click / completed）
//! - 三種期間（weekly / monthly / all）
//! - 分頁、rank 連續編號、隱藏書排除、非法參數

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
    ($srv:expr) => {{
        let req = test::TestRequest::post()
            .uri("/api/auth/register")
            .set_json(serde_json::json!({
                "username": "rankadmin", "password": "{{SECRET_rank9x2a}}",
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
    ($srv:expr, $auth:expr, $title:expr, $status:expr) => {{
        let req = test::TestRequest::post()
            .uri("/api/books")
            .insert_header($auth.clone())
            .set_json(serde_json::json!({
                "title": $title, "author": "排行作者", "status": $status,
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

macro_rules! get_json {
    ($srv:expr, $uri:expr) => {{
        let req = test::TestRequest::get().uri($uri).to_request();
        let resp = test::call_service(&$srv, req).await;
        let status = resp.status().as_u16();
        let body = test::read_body(resp).await;
        let json: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
        (status, json)
    }};
}

macro_rules! add_chapter {
    ($srv:expr, $auth:expr, $book_id:expr, $num:expr) => {{
        let req = test::TestRequest::post()
            .uri(&format!("/api/books/{}/chapters", $book_id))
            .insert_header($auth.clone())
            .set_json(serde_json::json!({
                "chapter_num": $num,
                "chapter_title": format!("第{}章 測試", $num),
                "content": "內容",
            }))
            .to_request();
        let resp = test::call_service(&$srv, req).await;
        assert_eq!(resp.status(), 201);
    }};
}

#[actix_web::test]
async fn reader_rankings_types_periods_and_pagination() {
    let state = test_state!();
    let db = state.db.clone();
    let srv = test::init_service(
        App::new()
            .app_data(web::Data::new(state))
            .configure(configure_api_routes),
    )
    .await;
    let auth = register_admin!(srv);

    let (id_a, pid_a) = create_book!(srv, auth, "推薦之王", "ongoing");
    let (id_b, pid_b) = create_book!(srv, auth, "點擊之王", "ongoing");
    let (id_c, pid_c) = create_book!(srv, auth, "完結之作", "completed");
    let (id_d, _pid_d) = create_book!(srv, auth, "隱藏之作", "ongoing");

    // A: 推薦高、點擊中、最近建立
    sqlx::query(
        "UPDATE books SET recommend_count = 50, view_count = 500, favorite_count = 5, \
         created_at = datetime('now', '-1 day') WHERE id = ?1",
    )
    .bind(id_a)
    .execute(&db)
    .await
    .unwrap();
    // B: 點擊高、推薦中、建立較久
    sqlx::query(
        "UPDATE books SET recommend_count = 30, view_count = 900, favorite_count = 9, \
         created_at = datetime('now', '-40 days') WHERE id = ?1",
    )
    .bind(id_b)
    .execute(&db)
    .await
    .unwrap();
    // C: 完結、數字最低、最近建立
    sqlx::query(
        "UPDATE books SET recommend_count = 10, view_count = 100, favorite_count = 2, \
         created_at = datetime('now', '-2 days') WHERE id = ?1",
    )
    .bind(id_c)
    .execute(&db)
    .await
    .unwrap();
    // D: 隱藏但數字最高，任何榜單都不該出現
    sqlx::query(
        "UPDATE books SET recommend_count = 999, view_count = 9999, is_hidden = 1 WHERE id = ?1",
    )
    .bind(id_d)
    .execute(&db)
    .await
    .unwrap();

    // A、B 在期間內有章節更新；C 沒有（週榜/月榜會排除 C）
    add_chapter!(srv, auth, id_a, 1);
    add_chapter!(srv, auth, id_b, 1);

    // 推薦榜（全期間）
    let (status, json) = get_json!(srv, "/api/reader/rankings?type=recommend&period=all");
    assert_eq!(status, 200);
    let items = json["items"].as_array().unwrap();
    assert_eq!(items.len(), 3);
    assert_eq!(items[0]["id"], pid_a.to_string());
    assert_eq!(items[0]["rank"], 1);
    assert_eq!(items[0]["metric"], 50);
    assert_eq!(items[1]["id"], pid_b.to_string());
    assert_eq!(items[2]["id"], pid_c.to_string());

    // 點擊榜（全期間）
    let (_, json) = get_json!(srv, "/api/reader/rankings?type=click&period=all");
    assert_eq!(json["items"][0]["id"], pid_b.to_string());
    assert_eq!(json["items"][0]["metric"], 900);

    // 完結榜（全期間）只含 completed
    let (_, json) = get_json!(srv, "/api/reader/rankings?type=completed&period=all");
    assert_eq!(json["pagination"]["total"], 1);
    assert_eq!(json["items"][0]["id"], pid_c.to_string());

    // 新書榜（週期間）：A（1 天前）在 C（2 天前）之前；B（40 天前）被排除
    let (_, json) = get_json!(srv, "/api/reader/rankings?type=new&period=weekly");
    assert_eq!(json["pagination"]["total"], 2);
    assert_eq!(json["items"][0]["id"], pid_a.to_string());
    assert_eq!(json["items"][1]["id"], pid_c.to_string());

    // 推薦榜（週期間）：C 沒有近期章節，被排除
    let (_, json) = get_json!(srv, "/api/reader/rankings?type=recommend&period=weekly");
    assert_eq!(json["pagination"]["total"], 2);
    assert_eq!(json["items"][0]["id"], pid_a.to_string());
    assert_eq!(json["items"][1]["id"], pid_b.to_string());

    // 分頁與 rank 連續
    let (_, json) = get_json!(
        srv,
        "/api/reader/rankings?type=recommend&period=all&page=2&pageSize=1"
    );
    assert_eq!(json["pagination"]["page"], 2);
    assert_eq!(json["pagination"]["pageSize"], 1);
    assert_eq!(json["pagination"]["total"], 3);
    assert_eq!(json["pagination"]["totalPages"], 3);
    assert_eq!(json["items"][0]["rank"], 2);
    assert_eq!(json["items"][0]["id"], pid_b.to_string());

    // 非法參數
    let (status, json) = get_json!(srv, "/api/reader/rankings?type=drop");
    assert_eq!(status, 400);
    assert_eq!(json["error"], "bad_request");

    let (status, _) = get_json!(srv, "/api/reader/rankings?period=yearly");
    assert_eq!(status, 400);
}

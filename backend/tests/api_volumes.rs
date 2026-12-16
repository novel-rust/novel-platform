//! 整卷重新命名 API 測試

use actix_web::{test, web, App};
use novel_backend::handlers::configure_api_routes;
use novel_backend::AppState;
use serde_json::Value;

#[actix_web::test]
async fn rename_volume_updates_all_chapters_in_volume() {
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
    let db = state.db.clone();

    let srv = test::init_service(
        App::new()
            .app_data(web::Data::new(state))
            .configure(configure_api_routes),
    )
    .await;

    let req = test::TestRequest::post()
        .uri("/api/auth/register")
        .set_json(serde_json::json!({
            "username": "volumeadmin", "password": "secret123",
        }))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert!(resp.status().is_success());
    let body = test::read_body(resp).await;
    let token = serde_json::from_slice::<Value>(&body).unwrap()["token"]
        .as_str()
        .unwrap()
        .to_string();
    let auth = ("Authorization", format!("Bearer {token}"));

    let book_id: i32 = sqlx::query_scalar(
        "INSERT INTO books (title, author, status) VALUES ('卷名測試', '作者', 'ongoing') RETURNING id",
    )
    .fetch_one(&db)
    .await
    .expect("insert book");

    // 第一卷：2 章；第二卷：1 章
    novel_backend::db::repository::create_chapter(
        &db, book_id, 1, "第一章", 0, 0, 0, "第一卷",
    )
    .await
    .expect("create chapter 1");
    novel_backend::db::repository::create_chapter(
        &db, book_id, 2, "第二章", 0, 0, 0, "第一卷",
    )
    .await
    .expect("create chapter 2");
    novel_backend::db::repository::create_chapter(
        &db, book_id, 3, "第三章", 0, 0, 0, "第二卷",
    )
    .await
    .expect("create chapter 3");

    // 重新命名第一卷
    let req = test::TestRequest::put()
        .uri(&format!("/api/books/{book_id}/volumes"))
        .insert_header(auth.clone())
        .set_json(serde_json::json!({
            "old_name": "第一卷",
            "new_name": "第一卷（新）",
        }))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 200);
    let body = test::read_body(resp).await;
    let json: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(json["renamed"], 2);
    assert_eq!(json["new_name"], "第一卷（新）");

    let volumes: Vec<(i32, String)> = sqlx::query_as(
        "SELECT chapter_num, volume_name FROM chapters WHERE book_id = ?1 ORDER BY chapter_num",
    )
    .bind(book_id)
    .fetch_all(&db)
    .await
    .expect("query chapters");
    assert_eq!(
        volumes,
        vec![
            (1, "第一卷（新）".to_string()),
            (2, "第一卷（新）".to_string()),
            (3, "第二卷".to_string()),
        ]
    );

    // 改名為已存在的卷 → 409
    let req = test::TestRequest::put()
        .uri(&format!("/api/books/{book_id}/volumes"))
        .insert_header(auth.clone())
        .set_json(serde_json::json!({
            "old_name": "第一卷（新）",
            "new_name": "第二卷",
        }))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 409);

    // 空舊卷名 → 400
    let req = test::TestRequest::put()
        .uri(&format!("/api/books/{book_id}/volumes"))
        .insert_header(auth.clone())
        .set_json(serde_json::json!({
            "old_name": "",
            "new_name": "新卷",
        }))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 400);

    // 不存在的卷 → 404
    let req = test::TestRequest::put()
        .uri(&format!("/api/books/{book_id}/volumes"))
        .insert_header(auth)
        .set_json(serde_json::json!({
            "old_name": "不存在",
            "new_name": "新卷",
        }))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 404);
}

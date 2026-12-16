//! 章節批量隱藏／顯示／刪除 API 測試

use actix_web::{test, web, App};
use novel_backend::handlers::configure_api_routes;
use novel_backend::AppState;
use serde_json::Value;

#[actix_web::test]
async fn batch_hide_show_delete_chapters() {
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
            "username": "batchadmin", "password": "secret123",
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
        "INSERT INTO books (title, author, status) VALUES ('批量章節測試', '作者', 'ongoing') RETURNING id",
    )
    .fetch_one(&db)
    .await
    .expect("insert book");

    let ch1 = novel_backend::db::repository::create_chapter(
        &db, book_id, 1, "第一章", 0, 0, 10, "第一卷",
    )
    .await
    .expect("create ch1");
    let ch2 = novel_backend::db::repository::create_chapter(
        &db, book_id, 2, "第二章", 0, 0, 20, "第一卷",
    )
    .await
    .expect("create ch2");
    let ch3 = novel_backend::db::repository::create_chapter(
        &db, book_id, 3, "第三章", 0, 0, 30, "第二卷",
    )
    .await
    .expect("create ch3");

    // 批量隱藏 ch1 + ch2
    let req = test::TestRequest::post()
        .uri("/api/chapters/batch")
        .insert_header(auth.clone())
        .set_json(serde_json::json!({
            "ids": [ch1.id, ch2.id],
            "action": "hide",
        }))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 200);
    let body = test::read_body(resp).await;
    let json: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(json["affected"], 2);

    let hidden: Vec<bool> =
        sqlx::query_scalar("SELECT is_hidden FROM chapters WHERE book_id = ?1 ORDER BY chapter_num")
            .bind(book_id)
            .fetch_all(&db)
            .await
            .expect("query hidden");
    assert_eq!(hidden, vec![true, true, false]);

    // 批量顯示 ch1
    let req = test::TestRequest::post()
        .uri("/api/chapters/batch")
        .insert_header(auth.clone())
        .set_json(serde_json::json!({
            "ids": [ch1.id],
            "action": "show",
        }))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 200);
    let body = test::read_body(resp).await;
    let json: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(json["affected"], 1);

    // 批量硬刪除 ch2 + ch3
    let req = test::TestRequest::post()
        .uri("/api/chapters/batch")
        .insert_header(auth.clone())
        .set_json(serde_json::json!({
            "ids": [ch2.id, ch3.id],
            "action": "delete",
        }))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 200);
    let body = test::read_body(resp).await;
    let json: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(json["affected"], 2);

    // 只剩 ch1，書籍字數重算為 10
    let remaining: Vec<(i32, i32)> = sqlx::query_as(
        "SELECT chapter_num, word_count FROM chapters WHERE book_id = ?1 ORDER BY chapter_num",
    )
    .bind(book_id)
    .fetch_all(&db)
    .await
    .expect("query remaining");
    assert_eq!(remaining, vec![(1, 10)]);

    let book_word_count: i64 =
        sqlx::query_scalar("SELECT word_count FROM books WHERE id = ?1")
            .bind(book_id)
            .fetch_one(&db)
            .await
            .expect("query book word count");
    assert_eq!(book_word_count, 10);

    // 非法 action → 400
    let req = test::TestRequest::post()
        .uri("/api/chapters/batch")
        .insert_header(auth.clone())
        .set_json(serde_json::json!({ "ids": [ch1.id], "action": "unknown" }))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 400);

    // 空 ids → 400
    let req = test::TestRequest::post()
        .uri("/api/chapters/batch")
        .insert_header(auth)
        .set_json(serde_json::json!({ "ids": [], "action": "hide" }))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 400);
}

#[actix_web::test]
async fn batch_move_volume_updates_chapter_volume() {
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
            "username": "moveadmin", "password": "secret123",
        }))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert!(resp.status().is_success());
    let body = test::read_body(resp).await;
    let token: Value = serde_json::from_slice(&body).unwrap();
    let token = token["token"].as_str().unwrap().to_string();
    let auth = ("Authorization", format!("Bearer {token}"));

    let book_id: i32 = sqlx::query_scalar(
        "INSERT INTO books (title, author, status) VALUES ('移動卷測試', '作者', 'ongoing') RETURNING id",
    )
    .fetch_one(&db)
    .await
    .expect("insert book");

    let ch1 = novel_backend::db::repository::create_chapter(
        &db, book_id, 1, "第一章", 0, 0, 10, "第一卷",
    )
    .await
    .expect("create ch1");
    let ch2 = novel_backend::db::repository::create_chapter(
        &db, book_id, 2, "第二章", 0, 0, 20, "第一卷",
    )
    .await
    .expect("create ch2");
    let ch3 = novel_backend::db::repository::create_chapter(
        &db, book_id, 3, "第三章", 0, 0, 30, "第二卷",
    )
    .await
    .expect("create ch3");

    // 批量遷移 ch1 + ch2 到第二卷
    let req = test::TestRequest::post()
        .uri("/api/chapters/batch/move-volume")
        .insert_header(auth.clone())
        .set_json(serde_json::json!({
            "ids": [ch1.id, ch2.id],
            "volume_name": "第二卷",
        }))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 200);
    let body = test::read_body(resp).await;
    let json: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(json["affected"], 2);
    assert_eq!(json["action"], "move-volume");
    assert_eq!(json["volume_name"], "第二卷");

    // 驗證 ch1、ch2 卷名已變更，ch3 不變
    let volumes: Vec<(i32, String)> = sqlx::query_as(
        "SELECT chapter_num, volume_name FROM chapters WHERE book_id = ?1 ORDER BY chapter_num",
    )
    .bind(book_id)
    .fetch_all(&db)
    .await
    .expect("query chapter volumes");
    assert_eq!(
        volumes,
        vec![
            (1, "第二卷".to_string()),
            (2, "第二卷".to_string()),
            (3, "第二卷".to_string()),
        ]
    );

    // 書籍字數應不變（30+20+10=60）
    let book_word_count: i64 =
        sqlx::query_scalar("SELECT word_count FROM books WHERE id = ?1")
            .bind(book_id)
            .fetch_one(&db)
            .await
            .expect("query book word count");
    assert_eq!(book_word_count, 60);

    // 遷移到空卷名（未分卷）
    let req = test::TestRequest::post()
        .uri("/api/chapters/batch/move-volume")
        .insert_header(auth.clone())
        .set_json(serde_json::json!({
            "ids": [ch3.id],
            "volume_name": "",
        }))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 200);
    let body = test::read_body(resp).await;
    let json: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(json["affected"], 1);

    let vol3: Option<String> =
        sqlx::query_scalar("SELECT volume_name FROM chapters WHERE id = ?1")
            .bind(ch3.id)
            .fetch_one(&db)
            .await
            .expect("query ch3 volume");
    assert_eq!(vol3, Some("".to_string()));

    // 空 ids → 400
    let req = test::TestRequest::post()
        .uri("/api/chapters/batch/move-volume")
        .insert_header(auth)
        .set_json(serde_json::json!({ "ids": [], "volume_name": "X" }))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 400);
}

#[actix_web::test]
async fn debug_move_volume() {
    let dir = std::env::temp_dir().join(format!("novel-debug-{}", uuid::Uuid::new_v4()));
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
        .set_json(serde_json::json!({"username":"dbgadmin","password":"secret123"}))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert!(resp.status().is_success());
    let body = test::read_body(resp).await;
    let token: Value = serde_json::from_slice(&body).unwrap();
    let token = token["token"].as_str().unwrap().to_string();
    let auth = ("Authorization", format!("Bearer {token}"));

    let book_id: i32 = sqlx::query_scalar(
        "INSERT INTO books (title, author, status) VALUES ('debug book', 'author', 'ongoing') RETURNING id",
    )
    .fetch_one(&db)
    .await
    .expect("insert book");
    let ch1 = novel_backend::db::repository::create_chapter(
        &db, book_id, 1, "第一章", 0, 0, 10, "第一卷",
    )
    .await
    .expect("create ch1");

    // 直接调用 repository 函数测试
    let result = novel_backend::db::repository::update_chapters_volume_by_ids(
        &db, &[ch1.id], "新卷",
    ).await;
    match result {
        Ok(n) => println!("repository result: affected={}", n),
        Err(e) => println!("repository error: {:?}", e),
    }

    // 通过 API 调用
    let req = test::TestRequest::post()
        .uri("/api/chapters/batch/move-volume")
        .insert_header(auth.clone())
        .set_json(serde_json::json!({
            "ids": [ch1.id],
            "volume_name": "新卷",
        }))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    println!("API status: {}", resp.status());
    let body = test::read_body(resp).await;
    println!("API body: {}", String::from_utf8_lossy(&body));
}

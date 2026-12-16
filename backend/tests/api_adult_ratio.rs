//! 成人內容比例計算與整書重新統計測試

use actix_web::{test, web, App};
use novel_backend::handlers::configure_api_routes;
use novel_backend::AppState;
use serde_json::Value;

fn first_tier1_term() -> &'static str {
    include_str!("../src/content_auditor/dict_tier1.txt")
        .lines()
        .find(|line| !line.trim().is_empty())
        .expect("tier1 dictionary should not be empty")
        .trim()
}

#[actix_web::test]
async fn adult_ratio_is_saved_and_recalculated() {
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
            "username": "adultadmin", "password": "secret123",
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
        "INSERT INTO books (title, author, status) VALUES ('成人比例測試', '作者', 'ongoing') RETURNING id",
    )
    .fetch_one(&db)
    .await
    .expect("insert book");

    let term = first_tier1_term();
    let adult_content = format!("這是一段測試內容，包含{term}這個詞。");

    // 新增章節：應立即計算並保存比例
    let req = test::TestRequest::post()
        .uri(&format!("/api/books/{book_id}/chapters"))
        .insert_header(auth.clone())
        .set_json(serde_json::json!({
            "chapter_num": 1,
            "chapter_title": "第一章",
            "content": adult_content,
        }))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 201);
    let body = test::read_body(resp).await;
    let chapter: Value = serde_json::from_slice(&body).unwrap();
    assert!(
        chapter["adult_ratio"].as_i64().unwrap_or(0) > 0,
        "chapter={chapter}"
    );
    assert!(chapter["effective_char_count"].as_i64().unwrap_or(0) > 0);

    // 書籍加權平均應同步更新
    let req = test::TestRequest::get()
        .uri(&format!("/api/books/{book_id}"))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 200);
    let body = test::read_body(resp).await;
    let book: Value = serde_json::from_slice(&body).unwrap();
    assert!(book["adult_ratio_avg"].as_i64().unwrap_or(0) > 0);

    // 手動把章節統計歸零，再呼叫重新統計 API
    sqlx::query(
        "UPDATE chapters SET adult_ratio = 0, effective_char_count = 0, adult_effective_char_count = 0
         WHERE book_id = ?1",
    )
    .bind(book_id)
    .execute(&db)
    .await
    .expect("zero chapter stats");
    sqlx::query("UPDATE books SET adult_ratio_avg = 0 WHERE id = ?1")
        .bind(book_id)
        .execute(&db)
        .await
        .expect("zero book avg");

    // 先讀一次列表，讓 /api/books 快取舊的 0%
    let req = test::TestRequest::get()
        .uri("/api/books?limit=100")
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 200);
    let body = test::read_body(resp).await;
    let books: Value = serde_json::from_slice(&body).unwrap();
    let cached_book = books
        .as_array()
        .unwrap()
        .iter()
        .find(|b| b["id"].as_i64() == Some(book_id as i64))
        .expect("book should be in list");
    assert_eq!(cached_book["adult_ratio_avg"], 0);

    let req = test::TestRequest::post()
        .uri(&format!("/api/books/{book_id}/recalculate-adult-ratio"))
        .insert_header(auth.clone())
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 200);
    let body = test::read_body(resp).await;
    let json: Value = serde_json::from_slice(&body).unwrap();
    assert!(json["updated"].as_i64().unwrap_or(0) >= 1);
    assert!(json["adult_ratio_avg"].as_i64().unwrap_or(0) > 0);

    // 重新統計後，書籍列表快取必須失效並回傳新值
    let req = test::TestRequest::get()
        .uri("/api/books?limit=100")
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 200);
    let body = test::read_body(resp).await;
    let books: Value = serde_json::from_slice(&body).unwrap();
    let updated_book = books
        .as_array()
        .unwrap()
        .iter()
        .find(|b| b["id"].as_i64() == Some(book_id as i64))
        .expect("book should be in list");
    assert!(
        updated_book["adult_ratio_avg"].as_i64().unwrap_or(0) > 0,
        "book list cache should be invalidated after recalculation"
    );

    let restored: i64 =
        sqlx::query_scalar("SELECT adult_ratio FROM chapters WHERE book_id = ?1 AND chapter_num = 1")
            .bind(book_id)
            .fetch_one(&db)
            .await
            .expect("query restored ratio");
    assert!(restored > 0);

    // 改成普通內容：比例應歸零，書籍平均也歸零
    let req = test::TestRequest::put()
        .uri(&format!("/api/chapters/{book_id}/1"))
        .insert_header(auth)
        .set_json(serde_json::json!({
            "chapter_title": "第一章",
            "content": "今天天氣很好，適合出門散步。",
        }))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 200);
    let body = test::read_body(resp).await;
    let chapter: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(chapter["adult_ratio"], 0);

    let avg: i64 = sqlx::query_scalar("SELECT adult_ratio_avg FROM books WHERE id = ?1")
        .bind(book_id)
        .fetch_one(&db)
        .await
        .expect("query book avg");
    assert_eq!(avg, 0);
}

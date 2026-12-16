//! 讀者端「猜你喜歡」API 整合測試
//!
//! 涵蓋：
//! - 遊客（無 token）→ 全站熱榜降級，回傳 `BookSummary[]`
//! - 會員有閱讀歷史 → 依標籤相似度個人化，且排除已讀
//! - `limit` 裁切與空資料形狀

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
                "username": "foryouadmin", "password": "admin-pass-123",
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
    ($srv:expr, $auth:expr, $title:expr, $author:expr) => {{
        let req = test::TestRequest::post()
            .uri("/api/books")
            .insert_header($auth.clone())
            .set_json(serde_json::json!({
                "title": $title, "author": $author, "status": "ongoing",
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

macro_rules! register_member {
    ($srv:expr, $username:expr) => {{
        let req = test::TestRequest::post()
            .uri("/api/reader/auth/register")
            .set_json(serde_json::json!({
                "username": $username,
                "password": "admin-pass-123",
                "email": concat!($username, "@example.com"),
            }))
            .to_request();
        let resp = test::call_service(&$srv, req).await;
        assert_eq!(resp.status(), 201);
        let body = test::read_body(resp).await;
        let json: Value = serde_json::from_slice(&body).unwrap();
        json["token"].as_str().unwrap().to_string()
    }};
}

#[actix_web::test]
async fn guest_gets_empty_hot_fallback() {
    let state = test_state!();
    let srv = test::init_service(
        App::new()
            .app_data(web::Data::new(state))
            .configure(configure_api_routes),
    )
    .await;

    let req = test::TestRequest::get()
        .uri("/api/reader/for-you?limit=5")
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 200);

    let body = test::read_body(resp).await;
    let json: Value = serde_json::from_slice(&body).unwrap();
    assert!(json.is_array());
    assert_eq!(json.as_array().unwrap().len(), 0);
}

#[actix_web::test]
async fn member_recommendations_prefer_shared_tags_and_exclude_read() {
    let state = test_state!();
    let db = state.db.clone();
    let srv = test::init_service(
        App::new()
            .app_data(web::Data::new(state))
            .configure(configure_api_routes),
    )
    .await;

    let auth = register_admin!(srv);
    let (id_a, pid_a) = create_book!(srv, auth, "已讀玄幻", "作者甲");
    let (id_b, pid_b) = create_book!(srv, auth, "同類玄幻", "作者乙");
    let (id_c, pid_c) = create_book!(srv, auth, "超熱都市", "作者丙");
    let (_id_d, _pid_d) = create_book!(srv, auth, "無標籤書", "作者丁");

    // 標籤沿用 migration 內建資料：玄幻（題材）、都市（題材）
    let tag_id = |name: &'static str| {
        let db = db.clone();
        async move {
            sqlx::query_scalar::<_, i32>("SELECT id FROM tags WHERE name = ?1")
                .bind(name)
                .fetch_one(&db)
                .await
                .expect("tag exists")
        }
    };
    let xuanhuan = tag_id("玄幻").await;
    let dushi = tag_id("都市").await;

    for (book_id, tag) in [(id_a, xuanhuan), (id_b, xuanhuan), (id_c, dushi)] {
        sqlx::query("INSERT INTO book_tags (book_id, tag_id) VALUES (?1, ?2)")
            .bind(book_id)
            .bind(tag)
            .execute(&db)
            .await
            .expect("insert book tag");
    }

    // 都市書熱度遠高於同類書，用來驗證標籤相似度能勝過純熱度
    sqlx::query("UPDATE books SET view_count = 1000000, favorite_count = 5000 WHERE id = ?1")
        .bind(id_c)
        .execute(&db)
        .await
        .expect("bump hot book");

    let token = register_member!(srv, "foryoureader");
    let user_id: i32 = sqlx::query_scalar("SELECT id FROM users WHERE username = ?1")
        .bind("foryoureader")
        .fetch_one(&db)
        .await
        .expect("member id");

    // 會員讀過 A 且進度過半（權重 3）
    sqlx::query(
        "INSERT INTO reading_history (user_id, book_id, chapter_num, progress, last_read_at) \
         VALUES (?1, ?2, 5, 80, datetime('now'))",
    )
    .bind(user_id)
    .bind(id_a)
    .execute(&db)
    .await
    .expect("insert reading history");

    let req = test::TestRequest::get()
        .uri("/api/reader/for-you?limit=3")
        .insert_header(("Authorization", format!("Bearer {token}")))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 200);

    let body = test::read_body(resp).await;
    let json: Value = serde_json::from_slice(&body).unwrap();
    let items = json.as_array().expect("array response");
    assert!(!items.is_empty(), "personalized list should not be empty");

    let ids: Vec<String> = items
        .iter()
        .map(|item| item["id"].as_str().unwrap().to_string())
        .collect();
    // limit < 12 時不會觸發「已讀補位」，因此已讀書仍應被排除
    assert!(
        !ids.contains(&pid_a.to_string()),
        "already-read book must be excluded when the list is already full"
    );
    assert_eq!(ids[0], pid_b.to_string(), "shared-tag book should rank first");
    assert!(
        ids.contains(&pid_c.to_string()),
        "hot book should be kept as candidate/backfill"
    );

    // 契約形狀：BookSummary camelCase 欄位
    assert!(items[0].get("isAdult").is_some());
    assert!(items[0].get("stats").is_some());
}

#[actix_web::test]
async fn admin_token_falls_back_to_hot_list() {
    let state = test_state!();
    let db = state.db.clone();
    let srv = test::init_service(
        App::new()
            .app_data(web::Data::new(state))
            .configure(configure_api_routes),
    )
    .await;

    let auth = register_admin!(srv);
    let (id_a, pid_a) = create_book!(srv, auth, "熱門一", "作者甲");
    let (id_b, pid_b) = create_book!(srv, auth, "熱門二", "作者乙");
    for (id, views) in [(id_a, 10), (id_b, 100)] {
        sqlx::query("UPDATE books SET view_count = ?1 WHERE id = ?2")
            .bind(views)
            .bind(id)
            .execute(&db)
            .await
            .expect("update views");
    }

    // 管理員 token 不是 member → 視為遊客，不應 401
    let req = test::TestRequest::get()
        .uri("/api/reader/for-you?limit=5")
        .insert_header(auth)
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 200);

    let body = test::read_body(resp).await;
    let json: Value = serde_json::from_slice(&body).unwrap();
    let ids: Vec<String> = json
        .as_array()
        .expect("array")
        .iter()
        .map(|item| item["id"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(ids, vec![pid_b.to_string(), pid_a.to_string()]);
}

#[actix_web::test]
async fn sparse_results_are_filled_from_read_history() {
    let state = test_state!();
    let db = state.db.clone();
    let srv = test::init_service(
        App::new()
            .app_data(web::Data::new(state))
            .configure(configure_api_routes),
    )
    .await;

    let auth = register_admin!(srv);
    let tag_id: i32 = sqlx::query_scalar("SELECT id FROM tags WHERE name = '玄幻'")
        .fetch_one(&db)
        .await
        .expect("tag exists");

    // 14 本已讀、且全部可見；排除已讀後候選為 0，必須由已讀補滿 12 本
    let mut read_public_ids = Vec::new();
    let mut read_ids = Vec::new();
    for index in 0..14 {
        let (book_id, public_id) = create_book!(
            srv,
            auth,
            format!("已讀玄幻{index}"),
            format!("作者{index}")
        );
        read_ids.push(book_id);
        read_public_ids.push(public_id.to_string());
        sqlx::query("INSERT INTO book_tags (book_id, tag_id) VALUES (?1, ?2)")
            .bind(book_id)
            .bind(tag_id)
            .execute(&db)
            .await
            .expect("insert book tag");
    }

    let token = register_member!(srv, "foryoufillreader");
    let user_id: i32 = sqlx::query_scalar("SELECT id FROM users WHERE username = ?1")
        .bind("foryoufillreader")
        .fetch_one(&db)
        .await
        .expect("member id");

    for book_id in &read_ids {
        sqlx::query(
            "INSERT INTO reading_history (user_id, book_id, chapter_num, progress, last_read_at) \
             VALUES (?1, ?2, 5, 80, datetime('now'))",
        )
        .bind(user_id)
        .bind(book_id)
        .execute(&db)
        .await
        .expect("insert reading history");
    }

    let req = test::TestRequest::get()
        .uri("/api/reader/for-you?limit=12")
        .insert_header(("Authorization", format!("Bearer {token}")))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 200);

    let body = test::read_body(resp).await;
    let json: Value = serde_json::from_slice(&body).unwrap();
    let ids: Vec<String> = json
        .as_array()
        .expect("array response")
        .iter()
        .map(|item| item["id"].as_str().unwrap().to_string())
        .collect();

    assert_eq!(ids.len(), 12, "sparse personalized list should be topped up to 12");
    let mut unique = ids.clone();
    unique.sort();
    unique.dedup();
    assert_eq!(unique.len(), 12, "fill must not contain duplicates");
    assert!(
        ids.iter().all(|id| read_public_ids.contains(id)),
        "filled items must come from the member's reading history"
    );
}

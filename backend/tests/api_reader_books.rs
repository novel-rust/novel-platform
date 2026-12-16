//! 讀者端書庫 API 整合測試
//!
//! 涵蓋：
//! - `GET /api/reader/books`：可見性、標籤／狀態篩選、排序、分頁、錯誤參數
//! - `GET /api/reader/tags`：精選標籤、分組標籤
//! - 前台 DTO 形狀（camelCase、public_id 字串、latestChapter、stats）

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
                "username": "readeradmin", "password": "admin-pass-123",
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
                "title": $title, "author": "測試作者", "status": $status,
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

#[actix_web::test]
async fn reader_books_empty_shape() {
    let state = test_state!();
    let srv = test::init_service(
        App::new()
            .app_data(web::Data::new(state))
            .configure(configure_api_routes),
    )
    .await;

    let (status, json) = get_json!(srv, "/api/reader/books");
    assert_eq!(status, 200);
    assert_eq!(json["items"].as_array().unwrap().len(), 0);
    assert_eq!(json["pagination"]["page"], 1);
    assert_eq!(json["pagination"]["pageSize"], 20);
    assert_eq!(json["pagination"]["total"], 0);
    assert_eq!(json["pagination"]["totalPages"], 0);
}

#[actix_web::test]
async fn reader_books_filters_sorts_and_paginates() {
    let state = test_state!();
    let db = state.db.clone();
    let srv = test::init_service(
        App::new()
            .app_data(web::Data::new(state))
            .configure(configure_api_routes),
    )
    .await;
    let auth = register_admin!(srv);

    let (id_a, pid_a) = create_book!(srv, auth, "熱門書", "ongoing");
    let (id_b, pid_b) = create_book!(srv, auth, "字數書", "completed");
    let (id_c, pid_c) = create_book!(srv, auth, "隱藏書", "ongoing");

    // 設定排序指標
    for (id, views, words, favorites) in [
        (id_a, 900, 1_000, 10),
        (id_b, 100, 9_000, 50),
        (id_c, 5_000, 500, 99),
    ] {
        sqlx::query(
            "UPDATE books SET view_count = ?1, word_count = ?2, favorite_count = ?3 WHERE id = ?4",
        )
        .bind(views)
        .bind(words)
        .bind(favorites)
        .bind(id)
        .execute(&db)
        .await
        .unwrap();
    }

    // 隱藏 id_c
    sqlx::query("UPDATE books SET is_hidden = 1 WHERE id = ?1")
        .bind(id_c)
        .execute(&db)
        .await
        .unwrap();

    // 插入一本 public_id 為 NULL 的書，前台必須忽略
    sqlx::query("INSERT INTO books (title, author, status) VALUES ('無 public_id', 'x', 'ongoing')")
        .execute(&db)
        .await
        .unwrap();

    // 建立章節（給 id_a 最新章節）
    let req = test::TestRequest::post()
        .uri(&format!("/api/books/{id_a}/chapters"))
        .insert_header(auth.clone())
        .set_json(serde_json::json!({
            "chapter_num": 1,
            "chapter_title": "第一章 開始",
            "content": "內容",
        }))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 201);

    // 預設 hot：view_count DESC；隱藏與 NULL public_id 不計入
    let (status, json) = get_json!(srv, "/api/reader/books?sort=hot&page=1&pageSize=1");
    assert_eq!(status, 200);
    assert_eq!(json["pagination"]["total"], 2);
    assert_eq!(json["pagination"]["totalPages"], 2);
    assert_eq!(json["items"].as_array().unwrap().len(), 1);
    assert_eq!(json["items"][0]["id"], pid_a.to_string());
    assert_eq!(json["items"][0]["latestChapter"]["num"], 1);
    assert_eq!(json["items"][0]["stats"]["views"], 900);

    // 第二頁
    let (_, json) = get_json!(srv, "/api/reader/books?sort=hot&page=2&pageSize=1");
    assert_eq!(json["items"][0]["id"], pid_b.to_string());

    // 字數排序
    let (_, json) = get_json!(srv, "/api/reader/books?sort=word_count");
    assert_eq!(json["items"][0]["id"], pid_b.to_string());

    // 收藏排序
    let (_, json) = get_json!(srv, "/api/reader/books?sort=collections");
    assert_eq!(json["items"][0]["id"], pid_b.to_string());

    // 狀態篩選
    let (_, json) = get_json!(srv, "/api/reader/books?status=completed");
    assert_eq!(json["pagination"]["total"], 1);
    assert_eq!(json["items"][0]["id"], pid_b.to_string());

    let (_, json) = get_json!(srv, "/api/reader/books?status=ongoing");
    assert_eq!(json["pagination"]["total"], 1);
    assert_eq!(json["items"][0]["id"], pid_a.to_string());

    // 非法參數
    let (status, json) = get_json!(srv, "/api/reader/books?sort=drop_table");
    assert_eq!(status, 400);
    assert_eq!(json["error"], "bad_request");

    let (status, _) = get_json!(srv, "/api/reader/books?status=unknown");
    assert_eq!(status, 400);

    // 確保未使用的 public_id 變數不警告
    assert_ne!(pid_c, pid_a);
}

#[actix_web::test]
async fn reader_books_tag_filter_and_tags_endpoints() {
    let state = test_state!();
    let db = state.db.clone();
    let srv = test::init_service(
        App::new()
            .app_data(web::Data::new(state))
            .configure(configure_api_routes),
    )
    .await;
    let auth = register_admin!(srv);

    let (id_a, pid_a) = create_book!(srv, auth, "有標籤的書", "ongoing");
    let (_id_b, pid_b) = create_book!(srv, auth, "沒標籤的書", "ongoing");

    let tag_id: i32 = sqlx::query_scalar(
        "INSERT INTO tags (name, group_name, is_featured, is_enabled, sort_order, group_sort_order) \
         VALUES ('測試精選題材', '測試分組', 1, 1, 0, 0) RETURNING id",
    )
    .fetch_one(&db)
    .await
    .unwrap();

    sqlx::query("INSERT INTO book_tags (book_id, tag_id) VALUES (?1, ?2)")
        .bind(id_a)
        .bind(tag_id)
        .execute(&db)
        .await
        .unwrap();

    // 標籤過濾
    let (status, json) = get_json!(srv, &format!("/api/reader/books?tag={tag_id}"));
    assert_eq!(status, 200);
    assert_eq!(json["pagination"]["total"], 1);
    assert_eq!(json["items"][0]["id"], pid_a.to_string());
    assert_eq!(json["items"][0]["category"], "測試精選題材");
    assert_eq!(json["items"][0]["categoryTagId"], tag_id);
    assert!(json["items"][0]["tags"]
        .as_array()
        .unwrap()
        .iter()
        .any(|t| t == "測試精選題材"));

    // 精選標籤
    let (status, json) = get_json!(srv, "/api/reader/tags?featured=true");
    assert_eq!(status, 200);
    let tag = json
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["name"] == "測試精選題材")
        .expect("featured tag should be returned");
    assert_eq!(tag["groupName"], "測試分組");
    assert_eq!(tag["featured"], true);

    // 分組標籤
    let (status, json) = get_json!(srv, "/api/reader/tags?grouped=true");
    assert_eq!(status, 200);
    let group = json
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["name"] == "測試分組")
        .expect("group should exist");
    assert!(group["tags"]
        .as_array()
        .unwrap()
        .iter()
        .any(|t| t["name"] == "測試精選題材"));

    // 未使用的 pid_b 仍應存在於列表（無標籤不影響可見性）
    let (_, json) = get_json!(srv, "/api/reader/books");
    assert!(json["items"]
        .as_array()
        .unwrap()
        .iter()
        .any(|b| b["id"] == pid_b.to_string()));
}

#[actix_web::test]
async fn reader_book_exposes_adult_cover_flag() {
    let state = test_state!();
    let srv = test::init_service(
        App::new()
            .app_data(web::Data::new(state))
            .configure(configure_api_routes),
    )
    .await;
    let auth = register_admin!(srv);

    let (id, pid) = create_book!(srv, auth, "18+書籍", "ongoing");

    // 預設關閉
    let (_, json) = get_json!(srv, "/api/reader/books");
    assert_eq!(json["items"][0]["isAdult"], false);

    // 後台切換 18+
    let req = test::TestRequest::put()
        .uri(&format!("/api/books/{id}"))
        .insert_header(auth.clone())
        .set_json(serde_json::json!({ "is_adult": true }))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 200);
    let body = test::read_body(resp).await;
    let book: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(book["is_adult"], true);

    // 列表、詳情皆回傳 camelCase isAdult
    let (_, json) = get_json!(srv, "/api/reader/books");
    assert_eq!(json["items"][0]["id"], pid.to_string());
    assert_eq!(json["items"][0]["isAdult"], true);

    let uri = format!("/api/reader/books/{pid}");
    let (status, detail) = get_json!(srv, &uri);
    assert_eq!(status, 200);
    assert_eq!(detail["isAdult"], true);
}

#[actix_web::test]
async fn reader_books_filters_classic_flag() {
    let state = test_state!();
    let db = state.db.clone();
    let srv = test::init_service(
        App::new()
            .app_data(web::Data::new(state))
            .configure(configure_api_routes),
    )
    .await;
    let auth = register_admin!(srv);

    let (id_a, pid_a) = create_book!(srv, auth, "經典之書", "ongoing");
    let (_id_b, _pid_b) = create_book!(srv, auth, "普通之書", "ongoing");

    sqlx::query("UPDATE books SET is_classic = 1 WHERE id = ?1")
        .bind(id_a)
        .execute(&db)
        .await
        .unwrap();

    let (status, json) = get_json!(srv, "/api/reader/books?classic=1");
    assert_eq!(status, 200);
    assert_eq!(json["pagination"]["total"], 1);
    assert_eq!(json["items"][0]["id"], pid_a.to_string());

    let (_, json) = get_json!(srv, "/api/reader/books");
    assert_eq!(json["pagination"]["total"], 2);
}

#[actix_web::test]
async fn reader_search_uses_fts_for_description_and_tags() {
    let state = test_state!();
    let db = state.db.clone();
    let srv = test::init_service(
        App::new()
            .app_data(web::Data::new(state))
            .configure(configure_api_routes),
    )
    .await;
    let auth = register_admin!(srv);

    let (id_a, pid_a) = create_book!(srv, auth, "簡介書", "ongoing");
    let (id_b, pid_b) = create_book!(srv, auth, "標籤書", "ongoing");

    // 簡介：走後台更新 API，確保 FTS 索引同步刷新
    let req = test::TestRequest::put()
        .uri(&format!("/api/books/{id_a}"))
        .insert_header(auth.clone())
        .set_json(serde_json::json!({ "description": "uniquedescword" }))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 200);

    // 標籤：建立後透過設定標籤 API 綁定，索引同步刷新
    let req = test::TestRequest::post()
        .uri("/api/tags")
        .insert_header(auth.clone())
        .set_json(serde_json::json!({
            "name": "uniquetagword", "group_name": "測試分組",
        }))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 201);
    let body = test::read_body(resp).await;
    let tag_id = serde_json::from_slice::<Value>(&body).unwrap()["id"]
        .as_i64()
        .unwrap();

    let req = test::TestRequest::put()
        .uri(&format!("/api/books/{id_b}/tags"))
        .insert_header(auth.clone())
        .set_json(serde_json::json!({ "tag_ids": [tag_id] }))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 200);

    for (keyword, expected_pid) in [
        ("uniquedescword", pid_a),
        ("uniquetagword", pid_b),
    ] {
        let (status, json) = get_json!(srv, &format!("/api/reader/search?q={keyword}"));
        assert_eq!(status, 200, "keyword {keyword}");
        assert_eq!(json["pagination"]["total"], 1, "keyword {keyword}");
        assert_eq!(
            json["items"][0]["id"],
            expected_pid.to_string(),
            "keyword {keyword}"
        );
    }

    // 章節標題不列入全文檢索（僅書名／作者／簡介／標籤）
    let req = test::TestRequest::post()
        .uri(&format!("/api/books/{id_a}/chapters"))
        .insert_header(auth.clone())
        .set_json(serde_json::json!({
            "chapter_num": 1,
            "chapter_title": "uniquetitleword",
            "content": "章節內容",
        }))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 201);

    let (_, json) = get_json!(srv, "/api/reader/search?q=uniquetitleword");
    assert_eq!(json["pagination"]["total"], 0);
}

#[actix_web::test]
async fn related_books_are_cached_in_moka() {
    let state = test_state!();
    let db = state.db.clone();
    let srv = test::init_service(
        App::new()
            .app_data(web::Data::new(state))
            .configure(configure_api_routes),
    )
    .await;
    let auth = register_admin!(srv);

    let (id_a, pid_a) = create_book!(srv, auth, "相似主書", "ongoing");
    let (_id_b, pid_b) = create_book!(srv, auth, "相似書B", "ongoing");

    let tag_id: i32 = sqlx::query_scalar(
        "INSERT INTO tags (name, group_name, is_featured, is_enabled, sort_order, group_sort_order) \
         VALUES ('相似測試標籤', '測試分組', 0, 1, 0, 0) RETURNING id",
    )
    .fetch_one(&db)
    .await
    .unwrap();

    for id in [id_a, _id_b] {
        let req = test::TestRequest::put()
            .uri(&format!("/api/books/{id}/tags"))
            .insert_header(auth.clone())
            .set_json(serde_json::json!({ "tag_ids": [tag_id] }))
            .to_request();
        let resp = test::call_service(&srv, req).await;
        assert_eq!(resp.status(), 200);
    }

    let uri = format!("/api/reader/books/{pid_a}/related?limit=10");
    let (status, first) = get_json!(srv, &uri);
    assert_eq!(status, 200);
    assert_eq!(first.as_array().unwrap().len(), 1);
    assert_eq!(first[0]["id"], pid_b.to_string());

    // 新增第三本同標籤書籍；若快取生效，第二次仍回傳原本的 1 筆
    let (id_c, _) = create_book!(srv, auth, "相似書C", "ongoing");
    let req = test::TestRequest::put()
        .uri(&format!("/api/books/{id_c}/tags"))
        .insert_header(auth.clone())
        .set_json(serde_json::json!({ "tag_ids": [tag_id] }))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 200);

    let (_, second) = get_json!(srv, &uri);
    assert_eq!(second.as_array().unwrap().len(), 1, "第二次應命中 Moka 快取");
}

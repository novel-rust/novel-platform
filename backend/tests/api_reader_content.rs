//! 讀者端內容／首頁 API 整合測試
//!
//! 涵蓋：
//! - `GET /api/reader/books/{id}`、`/catalogue`、`/chapters/{n}`、`/related`、`/search`
//! - `GET /api/reader/banners`、`/curated/{type}`、`/updates`、`/home`
//! - 隱藏書／隱藏章節排除、DTO 形狀、錯誤參數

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
                "username": "contentadmin", "password": "{{SECRET_content8a}}",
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
    ($srv:expr, $auth:expr, $title:expr) => {{
        let req = test::TestRequest::post()
            .uri("/api/books")
            .insert_header($auth.clone())
            .set_json(serde_json::json!({
                "title": $title,
                "author": "內容作者",
                "status": "ongoing",
                "description": "這是一段測試簡介。",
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

macro_rules! create_chapter {
    ($srv:expr, $auth:expr, $book_id:expr, $num:expr, $volume:expr, $content:expr) => {{
        let req = test::TestRequest::post()
            .uri(&format!("/api/books/{}/chapters", $book_id))
            .insert_header($auth.clone())
            .set_json(serde_json::json!({
                "chapter_num": $num,
                "chapter_title": format!("第{}章 測試", $num),
                "volume_name": $volume,
                "content": $content,
            }))
            .to_request();
        let resp = test::call_service(&$srv, req).await;
        assert_eq!(resp.status(), 201);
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
async fn reader_content_and_home_flow() {
    let state = test_state!();
    let db = state.db.clone();
    let srv = test::init_service(
        App::new()
            .app_data(web::Data::new(state))
            .configure(configure_api_routes),
    )
    .await;
    let auth = register_admin!(srv);

    let (id_a, pid_a) = create_book!(srv, auth, "內容測試書");
    let (id_b, pid_b) = create_book!(srv, auth, "相關作品");
    let (id_c, pid_c) = create_book!(srv, auth, "隱藏內容書");

    // 共享標籤（作品題材）
    let tag_id: i32 = sqlx::query_scalar(
        "INSERT INTO tags (name, group_name, is_featured, is_enabled, sort_order, group_sort_order) \
         VALUES ('內容題材', '作品題材', 1, 1, 0, 0) RETURNING id",
    )
    .fetch_one(&db)
    .await
    .unwrap();
    for book_id in [id_a, id_b] {
        sqlx::query("INSERT INTO book_tags (book_id, tag_id) VALUES (?1, ?2)")
            .bind(book_id)
            .bind(tag_id)
            .execute(&db)
            .await
            .unwrap();
    }

    // 統計數字
    sqlx::query("UPDATE books SET view_count = 1234, favorite_count = 56, recommend_count = 78 WHERE id = ?1")
        .bind(id_a)
        .execute(&db)
        .await
        .unwrap();

    // A 的章節：1（第一卷）、2（隱藏）、3（第二卷）
    create_chapter!(srv, auth, id_a, 1, "第一卷", "第一段\n\n第二段\n第三段");
    create_chapter!(srv, auth, id_a, 2, "第一卷", "這章會被隱藏");
    create_chapter!(srv, auth, id_a, 3, "第二卷", "第三章內容");
    // B 一章（首頁最近更新需要）
    create_chapter!(srv, auth, id_b, 1, "正文", "B 的內容");

    // 隱藏章節 2
    let req = test::TestRequest::put()
        .uri(&format!("/api/chapters/{id_a}/2"))
        .insert_header(auth.clone())
        .set_json(serde_json::json!({ "is_hidden": true }))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 200);

    // 隱藏書籍 C
    sqlx::query("UPDATE books SET is_hidden = 1 WHERE id = ?1")
        .bind(id_c)
        .execute(&db)
        .await
        .unwrap();

    // 章節 public_id（next 會使用 public_id）
    let chapter3_public_id: i64 = sqlx::query_scalar(
        "SELECT public_id FROM chapters WHERE book_id = ?1 AND chapter_num = 3",
    )
    .bind(id_a)
    .fetch_one(&db)
    .await
    .unwrap();

    // --- 詳情 ---
    let (status, json) = get_json!(srv, &format!("/api/reader/books/{pid_a}"));
    assert_eq!(status, 200);
    assert_eq!(json["id"], pid_a.to_string());
    assert_eq!(json["title"], "內容測試書");
    assert_eq!(json["description"], "這是一段測試簡介。");
    assert_eq!(json["tags"][0], "內容題材");
    assert_eq!(json["category"], "內容題材");
    assert_eq!(json["categoryTagId"], tag_id);
    assert_eq!(json["latestChapter"]["num"], 3);
    assert_eq!(json["stats"]["views"], 1234);
    assert_eq!(json["stats"]["favorites"], 56);
    assert_eq!(json["stats"]["recommendations"], 78);
    assert_eq!(json["isVip"], false);
    assert_eq!(json["adultRatio"], 0);
    assert!(json["readLink"]
        .as_str()
        .unwrap()
        .starts_with(&format!("/chapter/{pid_a}/")));

    // 隱藏書詳情 → 404
    let (status, _) = get_json!(srv, &format!("/api/reader/books/{pid_c}"));
    assert_eq!(status, 404);

    // --- 目錄（隱藏章節 2 不應出現，應分成兩卷）---
    let (status, json) = get_json!(srv, &format!("/api/reader/books/{pid_a}/catalogue"));
    assert_eq!(status, 200);
    let volumes = json["volumes"].as_array().unwrap();
    assert_eq!(volumes.len(), 2);
    assert_eq!(volumes[0]["title"], "第一卷");
    assert_eq!(volumes[0]["chapters"].as_array().unwrap().len(), 1);
    assert_eq!(volumes[0]["chapters"][0]["num"], 1);
    assert_eq!(volumes[1]["title"], "第二卷");
    assert_eq!(volumes[1]["chapters"][0]["num"], 3);

    // --- 章節內容 ---
    let (status, json) = get_json!(srv, &format!("/api/reader/books/{pid_a}/chapters/1"));
    assert_eq!(status, 200);
    assert_eq!(json["chapterNum"], 1);
    assert_eq!(json["bookTitle"], "內容測試書");
    assert_eq!(json["bookCategory"], "內容題材");
    assert_eq!(json["categoryTagId"], tag_id);
    assert_eq!(json["content"].as_array().unwrap().len(), 3);
    assert!(json["prevChapter"].is_null());
    assert_eq!(json["nextChapter"], chapter3_public_id);

    // 以 public_id 讀取同一章
    let chapter1_public_id: i64 = sqlx::query_scalar(
        "SELECT public_id FROM chapters WHERE book_id = ?1 AND chapter_num = 1",
    )
    .bind(id_a)
    .fetch_one(&db)
    .await
    .unwrap();
    let (status, _) = get_json!(
        srv,
        &format!("/api/reader/books/{pid_a}/chapters/{chapter1_public_id}")
    );
    assert_eq!(status, 200);

    // 隱藏章節 → 404
    let (status, _) = get_json!(srv, &format!("/api/reader/books/{pid_a}/chapters/2"));
    assert_eq!(status, 404);

    // --- 相關推薦 ---
    let (status, json) = get_json!(srv, &format!("/api/reader/books/{pid_a}/related?limit=5"));
    assert_eq!(status, 200);
    let related = json.as_array().unwrap();
    assert_eq!(related.len(), 1);
    assert_eq!(related[0]["id"], pid_b.to_string());

    // --- 搜尋（隱藏書 C 不出現）---
    let (status, json) = get_json!(srv, "/api/reader/search?q=%E6%B8%AC%E8%A9%A6%E6%9B%B8");
    assert_eq!(status, 200);
    assert_eq!(json["pagination"]["total"], 1);
    assert_eq!(json["items"][0]["id"], pid_a.to_string());

    let (status, _) = get_json!(srv, "/api/reader/search?q=");
    assert_eq!(status, 400);

    // --- banners ---
    sqlx::query(
        "INSERT INTO banners (image_url, title, link_url, sort_order, is_enabled) \
         VALUES ('/banners/a.svg', '啟用', '/detail/1', 1, 1), \
                ('/banners/b.svg', '停用', '/detail/2', 2, 0)",
    )
    .execute(&db)
    .await
    .unwrap();

    let (status, json) = get_json!(srv, "/api/reader/banners");
    assert_eq!(status, 200);
    let banners = json.as_array().unwrap();
    assert_eq!(banners.len(), 1);
    assert_eq!(banners[0]["imageUrl"], "/banners/a.svg");
    assert_eq!(banners[0]["sortOrder"], 1);

    // --- curated ---
    sqlx::query(
        "INSERT INTO curated_items (list_type, book_id, sort_order) VALUES \
         ('strongly', ?1, 0), ('strongly', ?2, 1), ('new', ?2, 0), ('classic', ?1, 0)",
    )
    .bind(id_a)
    .bind(id_b)
    .execute(&db)
    .await
    .unwrap();

    let (status, json) = get_json!(srv, "/api/reader/curated/strongly");
    assert_eq!(status, 200);
    assert_eq!(json["featured"]["id"], pid_a.to_string());
    assert_eq!(json["recommended"][0]["id"], pid_b.to_string());
    assert_eq!(json["ranked"][0]["rank"], 1);

    let (status, _) = get_json!(srv, "/api/reader/curated/unknown");
    assert_eq!(status, 400);

    // --- updates（只含有可見章節的書）---
    let (status, json) = get_json!(srv, "/api/reader/updates?pageSize=10");
    assert_eq!(status, 200);
    assert_eq!(json["pagination"]["total"], 2);
    for item in json["items"].as_array().unwrap() {
        assert!(!item["latestChapter"].is_null());
    }

    // --- home ---
    let (status, json) = get_json!(srv, "/api/reader/home");
    assert_eq!(status, 200);
    assert_eq!(json["banners"].as_array().unwrap().len(), 1);
    assert!(!json["recommendations"].as_array().unwrap().is_empty());
    assert_eq!(json["strongly"]["featured"]["id"], pid_a.to_string());
    assert_eq!(json["newBooks"][0]["id"], pid_b.to_string());
    assert_eq!(json["classic"]["featured"]["id"], pid_a.to_string());
    assert_eq!(json["updates"].as_array().unwrap().len(), 2);
}

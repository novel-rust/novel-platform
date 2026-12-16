//! 儲存層去重與重建的端對端測試
//!
//! 驗證 `docs/STORAGE_DEDUP_AND_REBUILD.md` 第十一節的關鍵項目：
//! 1. 相同內容寫入不同章節 → 只佔一份空間（去重命中）
//! 2. 重複章號 → 409 且不寫檔
//! 3. 重建後檔案縮小、章節內容仍可正確讀回
//! 4. 備份檔名驗證

use actix_web::{test, web, App};
use serde_json::{json, Value};

use novel_backend::handlers::configure_api_routes;
use novel_backend::AppState;

fn body_json(bytes: &[u8]) -> Value {
    serde_json::from_slice(bytes).expect("valid json body")
}

#[actix_web::test]
async fn dedup_and_rebuild_roundtrip() {
    let dir = std::env::temp_dir().join(format!("novel-storage-e2e-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).expect("create temp dir");

    let db_path = dir.join("novel.db");
    let dat_path = dir.join("book.dat");
    let dict_path = dir.join("zstd_dict.bin");

    let state = AppState::init_with_paths(
        db_path.to_str().unwrap(),
        dir.join("redb_db").to_str().unwrap(),
        dat_path.to_str().unwrap(),
        dict_path.to_str().unwrap(),
    )
    .await
    .expect("init test AppState");

    let srv = test::init_service(
        App::new()
            .app_data(web::Data::new(state))
            .configure(configure_api_routes),
    )
    .await;

    // 管理員註冊（第一位使用者為 admin）
    let req = test::TestRequest::post()
        .uri("/api/auth/register")
        .set_json(json!({ "username": "storage_admin", "password": "secret123" }))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert!(resp.status().is_success(), "register failed");
    let token = body_json(&test::read_body(resp).await)["token"]
        .as_str()
        .unwrap()
        .to_string();
    let auth = ("Authorization", format!("Bearer {token}"));

    // 建立書籍
    let req = test::TestRequest::post()
        .uri("/api/books")
        .insert_header(auth.clone())
        .set_json(json!({
            "title": "去重測試書", "author": "tester", "status": "ongoing"
        }))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 201, "create book failed");
    let book = body_json(&test::read_body(resp).await);
    let book_id = book["id"].as_i64().expect("book id");
    let book_ident = book["public_id"]
        .as_i64()
        .unwrap_or(book_id);

    let shared = "第一章 相同內容\n這是兩章完全相同的正文，用來驗證內容 hash 去重。".repeat(20);
    let unique = "第二章 不同內容\n這一章的正文與第一章不同。".repeat(20);

    // 章節 1（寫入新塊）
    let req = test::TestRequest::post()
        .uri(&format!("/api/books/{book_ident}/chapters"))
        .insert_header(auth.clone())
        .set_json(json!({
            "chapter_num": 1, "chapter_title": "第一章", "content": shared
        }))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 201, "create chapter 1 failed");
    let chapter1 = body_json(&test::read_body(resp).await);

    // 章節 2（相同內容 → 應命中既有塊）
    let req = test::TestRequest::post()
        .uri(&format!("/api/books/{book_ident}/chapters"))
        .insert_header(auth.clone())
        .set_json(json!({
            "chapter_num": 2, "chapter_title": "第二章", "content": shared
        }))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 201, "create chapter 2 failed");
    let chapter2 = body_json(&test::read_body(resp).await);
    assert_eq!(
        chapter1["content_offset"], chapter2["content_offset"],
        "相同內容應共用同一 offset"
    );
    assert_eq!(chapter1["content_length"], chapter2["content_length"]);

    // 章節 3（不同內容 → 新塊）
    let req = test::TestRequest::post()
        .uri(&format!("/api/books/{book_ident}/chapters"))
        .insert_header(auth.clone())
        .set_json(json!({
            "chapter_num": 3, "chapter_title": "第三章", "content": unique
        }))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 201, "create chapter 3 failed");

    // 製造孤兒：先把章節 3 改成暫存內容（寫入新塊），再改回原內容（去重命中）
    // → 暫存塊不再被任何章節引用，只有重建能回收
    let orphan = "暫存內容，改回原章節後應成為孤兒資料塊。".repeat(20);
    let req = test::TestRequest::put()
        .uri(&format!("/api/chapters/{book_ident}/3"))
        .insert_header(auth.clone())
        .set_json(json!({ "content": orphan }))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 200, "update chapter 3 (orphan) failed");

    let req = test::TestRequest::put()
        .uri(&format!("/api/chapters/{book_ident}/3"))
        .insert_header(auth.clone())
        .set_json(json!({ "content": unique }))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 200, "update chapter 3 (restore) failed");

    // 重複章號 → 409，且不得寫入新資料塊
    let stats_before = {
        let req = test::TestRequest::get()
            .uri("/api/storage/stats")
            .insert_header(auth.clone())
            .to_request();
        let resp = test::call_service(&srv, req).await;
        assert_eq!(resp.status(), 200);
        body_json(&test::read_body(resp).await)
    };
    let dat_size_before = stats_before["dat_size"].as_u64().unwrap();

    let req = test::TestRequest::post()
        .uri(&format!("/api/books/{book_ident}/chapters"))
        .insert_header(auth.clone())
        .set_json(json!({
            "chapter_num": 1, "chapter_title": "重複章號", "content": "should not be written"
        }))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 409, "duplicate chapter number should conflict");

    let stats_after_dup = {
        let req = test::TestRequest::get()
            .uri("/api/storage/stats")
            .insert_header(auth.clone())
            .to_request();
        body_json(&test::read_body(test::call_service(&srv, req).await).await)
    };
    assert_eq!(
        stats_after_dup["dat_size"].as_u64().unwrap(),
        dat_size_before,
        "409 不應寫入新資料塊"
    );

    assert_eq!(stats_after_dup["chapters_with_content"].as_i64().unwrap(), 3);
    assert!(
        stats_after_dup["dedup_hits"].as_u64().unwrap() >= 1,
        "應至少有一次去重命中"
    );
    assert!(
        stats_after_dup["duplicate_bytes"].as_i64().unwrap() > 0,
        "應有重複引用位元組"
    );

    // 掃描（dry-run）→ 預估可節省的重複位元組
    let req = test::TestRequest::post()
        .uri("/api/storage/scan")
        .insert_header(auth.clone())
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 200);
    let scan = body_json(&test::read_body(resp).await);
    assert!(scan["estimated_saved_bytes"].as_i64().unwrap() > 0);
    assert_eq!(scan["invalid_chapters"].as_i64().unwrap(), 0);

    // 啟動重建（不保留備份）
    let req = test::TestRequest::post()
        .uri("/api/storage/rebuild")
        .insert_header(auth.clone())
        .set_json(json!({ "keep_backup": false }))
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 202, "rebuild should be accepted");

    // 輪詢進度
    let mut status = json!({});
    for _ in 0..200 {
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        let req = test::TestRequest::get()
            .uri("/api/storage/rebuild/status")
            .insert_header(auth.clone())
            .to_request();
        let resp = test::call_service(&srv, req).await;
        status = body_json(&test::read_body(resp).await);
        if status["running"] == json!(false) {
            break;
        }
    }

    assert_eq!(status["phase"], json!("done"), "rebuild status: {status}");
    let last = &status["last"];
    assert_eq!(last["chapters"].as_u64().unwrap(), 3);
    assert_eq!(last["unique_blocks"].as_u64().unwrap(), 2);
    assert!(
        last["saved_bytes"].as_i64().unwrap() > 0,
        "重建應節省空間: {last}"
    );

    // 重建後章節仍可正確讀回
    for (num, expected) in [(1, &shared), (2, &shared), (3, &unique)] {
        let req = test::TestRequest::get()
            .uri(&format!("/api/chapters/{book_ident}/{num}"))
            .to_request();
        let resp = test::call_service(&srv, req).await;
        assert_eq!(resp.status(), 200, "read chapter {num} failed");
        let chapter = body_json(&test::read_body(resp).await);
        assert_eq!(chapter["content"].as_str().unwrap(), expected, "chapter {num}");
    }

    // 統計：檔案大小應等於重建後大小
    let req = test::TestRequest::get()
        .uri("/api/storage/stats")
        .insert_header(auth.clone())
        .to_request();
    let stats = body_json(&test::read_body(test::call_service(&srv, req).await).await);
    assert_eq!(
        stats["dat_size"].as_u64().unwrap(),
        last["new_size"].as_u64().unwrap()
    );
    assert_eq!(stats["chapters_with_content"].as_i64().unwrap(), 3);
    assert_eq!(stats["backups"].as_array().unwrap().len(), 0);

    // 備份檔名驗證：不得刪除非備份檔
    let req = test::TestRequest::delete()
        .uri("/api/storage/backups/book.dat")
        .insert_header(auth.clone())
        .to_request();
    let resp = test::call_service(&srv, req).await;
    assert_eq!(resp.status(), 400, "invalid backup name should be rejected");

    let _ = std::fs::remove_dir_all(&dir);
}

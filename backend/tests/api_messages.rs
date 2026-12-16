//! 訊息管理整合測試
//!
//! - 群發訊息：會員刪除只解除自己的關聯，管理員仍保留
//! - 指定會員訊息：會員刪除即移除整列
//! - 後台可刪除任一訊息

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
async fn broadcast_and_targeted_message_lifecycle() {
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
                "username": "msgadmin", "password": "{{SECRET_msgadm1n}}",
            }))
            .to_request(),
    );
    let admin_auth = (
        "Authorization",
        format!("Bearer {}", admin["token"].as_str().unwrap()),
    );

    // 兩位會員
    let mut members = Vec::new();
    for name in ["msgmember1", "msgmember2"] {
        let body = read_json!(
            srv,
            test::TestRequest::post()
                .uri("/api/auth/member/register")
                .set_json(serde_json::json!({
                    "username": name, "password": "{{SECRET_msgm3mber}}",
                }))
                .to_request(),
        );
        members.push((
            body["user"]["id"].as_i64().unwrap(),
            format!("Bearer {}", body["token"].as_str().unwrap()),
        ));
    }
    let (member1_id, member1_token) = members[0].clone();
    let member2_token = members[1].1.clone();

    // 群發 + 指定會員各一則
    read_json!(
        srv,
        test::TestRequest::post()
            .uri("/api/messages")
            .insert_header(admin_auth.clone())
            .set_json(serde_json::json!({
                "broadcast": true, "type": "system",
                "title": "全體公告", "content": "這是群發訊息",
            }))
            .to_request(),
    );
    read_json!(
        srv,
        test::TestRequest::post()
            .uri("/api/messages")
            .insert_header(admin_auth.clone())
            .set_json(serde_json::json!({
                "broadcast": false, "userIds": [member1_id], "type": "notice",
                "title": "私人訊息", "content": "只給第一位會員",
            }))
            .to_request(),
    );

    // 會員1 看到 2 則；群發標記正確
    let list1 = read_json!(
        srv,
        test::TestRequest::get()
            .uri("/api/reader/me/messages")
            .insert_header(("Authorization", member1_token.clone()))
            .to_request(),
    );
    assert_eq!(list1["pagination"]["total"], 2);
    let broadcast = list1["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["title"] == "全體公告")
        .unwrap()
        .clone();
    let targeted = list1["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["title"] == "私人訊息")
        .unwrap()
        .clone();
    assert_eq!(broadcast["isBroadcast"], true);
    assert_eq!(targeted["isBroadcast"], false);

    // 標記群發為已讀
    read_json!(
        srv,
        test::TestRequest::patch()
            .uri(&format!(
                "/api/reader/me/messages/{}",
                broadcast["id"].as_i64().unwrap()
            ))
            .insert_header(("Authorization", member1_token.clone()))
            .set_json(serde_json::json!({ "isRead": true }))
            .to_request(),
    );

    // 會員1 刪除群發 → 只解除自己的關聯
    read_json!(
        srv,
        test::TestRequest::delete()
            .uri(&format!(
                "/api/reader/me/messages/{}",
                broadcast["id"].as_i64().unwrap()
            ))
            .insert_header(("Authorization", member1_token.clone()))
            .to_request(),
    );

    let list1 = read_json!(
        srv,
        test::TestRequest::get()
            .uri("/api/reader/me/messages")
            .insert_header(("Authorization", member1_token.clone()))
            .to_request(),
    );
    assert_eq!(list1["pagination"]["total"], 1);
    assert_eq!(list1["items"][0]["title"], "私人訊息");

    // 會員2 仍看得到群發
    let list2 = read_json!(
        srv,
        test::TestRequest::get()
            .uri("/api/reader/me/messages")
            .insert_header(("Authorization", member2_token.clone()))
            .to_request(),
    );
    assert_eq!(list2["pagination"]["total"], 1);
    assert_eq!(list2["items"][0]["title"], "全體公告");

    // 後台仍保有群發；會員1 刪除指定訊息後，後台只剩群發
    read_json!(
        srv,
        test::TestRequest::delete()
            .uri(&format!(
                "/api/reader/me/messages/{}",
                targeted["id"].as_i64().unwrap()
            ))
            .insert_header(("Authorization", member1_token.clone()))
            .to_request(),
    );

    let admin_list = read_json!(
        srv,
        test::TestRequest::get()
            .uri("/api/messages")
            .insert_header(admin_auth.clone())
            .to_request(),
    );
    assert_eq!(admin_list["pagination"]["total"], 1);
    assert_eq!(admin_list["items"][0]["title"], "全體公告");
    assert_eq!(admin_list["items"][0]["isBroadcast"], true);

    // 管理員刪除群發 → 會員2 也不再看到
    read_json!(
        srv,
        test::TestRequest::delete()
            .uri(&format!(
                "/api/messages/{}",
                broadcast["id"].as_i64().unwrap()
            ))
            .insert_header(admin_auth.clone())
            .to_request(),
    );

    let list2 = read_json!(
        srv,
        test::TestRequest::get()
            .uri("/api/reader/me/messages")
            .insert_header(("Authorization", member2_token))
            .to_request(),
    );
    assert_eq!(list2["pagination"]["total"], 0);
}

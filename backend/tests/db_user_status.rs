//! F-02：用戶狀態 repository（預設 active、查詢、切換）

use novel_backend::db::{
    create_user, get_user_by_id, list_users, update_user_status,
};
use novel_backend::AppState;

#[actix_web::test]
async fn test_user_status_flow() {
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
    let pool = &state.db;

    // 新增用戶預設 active
    let user = create_user(pool, "tester", "hash", None).await.unwrap();
    assert_eq!(user.status, "active");

    // 依 ID 查詢（sqlx 連線池下新寫入可能需一輪查詢才可見，重試輪詢）
    let mut found = None;
    for _ in 0..20 {
        found = get_user_by_id(pool, user.id).await.unwrap();
        if found.is_some() {
            break;
        }
    }
    let found = found.expect("user should be visible after insert");
    assert_eq!(found.username, "tester");
    assert_eq!(found.status, "active");

    // 不存在的 ID → None
    assert!(get_user_by_id(pool, 999999).await.unwrap().is_none());

    // 切換為 disabled
    let updated = update_user_status(pool, user.id, "disabled").await.unwrap();
    assert_eq!(updated.status, "disabled");

    // list_users 含 status（同上連線池可見性，重試輪詢）
    let mut status = String::new();
    for _ in 0..20 {
        let list = list_users(pool, 20, 0).await.unwrap();
        assert_eq!(list.len(), 1);
        status = list[0].status.clone();
        if status == "disabled" {
            break;
        }
    }
    assert_eq!(status, "disabled");
}

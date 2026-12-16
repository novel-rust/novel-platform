//! G-02：設置讀寫（不存在回 None、新增、更新覆寫）

use novel_backend::db::{get_setting, set_setting};
use novel_backend::AppState;

#[actix_web::test]
async fn test_setting_get_set() {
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

    // 不存在 → None
    assert!(get_setting(pool, "site_title").await.unwrap().is_none());

    // 新增
    let v = set_setting(pool, "site_title", "小說站").await.unwrap();
    assert_eq!(v, "小說站");
    assert_eq!(get_setting(pool, "site_title").await.unwrap().as_deref(), Some("小說站"));

    // 更新覆寫
    set_setting(pool, "site_title", "新站名").await.unwrap();
    assert_eq!(get_setting(pool, "site_title").await.unwrap().as_deref(), Some("新站名"));

    // 不同 key 互不干擾
    set_setting(pool, "site_description", "描述").await.unwrap();
    assert_eq!(get_setting(pool, "site_title").await.unwrap().as_deref(), Some("新站名"));
}

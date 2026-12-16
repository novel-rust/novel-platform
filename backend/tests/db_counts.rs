//! D-01：計數函數正確性（空庫為 0，新增後遞增）

use novel_backend::db::{
    count_books, count_chapters, count_users, create_book, create_chapter, create_user,
};
use novel_backend::AppState;

#[actix_web::test]
async fn test_counts_reflect_inserts() {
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

    // 空庫皆為 0
    assert_eq!(count_books(pool).await.unwrap(), 0);
    assert_eq!(count_chapters(pool).await.unwrap(), 0);
    assert_eq!(count_users(pool).await.unwrap(), 0);

    // 各新增一筆後皆為 1
    let book = create_book(pool, "t", "a", None, None, "ongoing", false)
        .await
        .unwrap();
    create_chapter(pool, book.id, 1, "ch1", 0, 10, 5, "").await.unwrap();
    create_user(pool, "tester", "hash", None).await.unwrap();

    assert_eq!(count_books(pool).await.unwrap(), 1);
    assert_eq!(count_chapters(pool).await.unwrap(), 1);
    assert_eq!(count_users(pool).await.unwrap(), 1);
}

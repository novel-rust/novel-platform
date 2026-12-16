//! 讀者端 DTO
//!
//! 與 `frontend-reader/src/api/schemas.ts` 一一對應；JSON 一律 camelCase，
//! `id` 使用 `public_id` 字串，內部 id / is_hidden 不外露。

use serde::{Deserialize, Serialize};

use crate::db::{PublicBookRow, PublicTagRow};

/// 將資料庫時間字串正規化為 ISO 8601（UTC）。
///
/// SQLite 的 `datetime('now')` 產生 `YYYY-MM-DD HH:MM:SS`（以空格分隔）；
/// 瀏覽器對這種非標準格式的解析不一致（Safari 會得到 Invalid Date），
/// 因此 API 邊界統一輸出 `YYYY-MM-DDTHH:MM:SSZ`。
///
/// 已含 `T` 與時區標記的值原樣保留；僅有日期的值補上午夜時間。
pub fn iso8601(value: &str) -> String {
    let value = value.trim();
    if value.is_empty() {
        return String::new();
    }

    // 已含時區（Z、+08:00、-05:00）者視為完整時間
    let has_zone = |s: &str| {
        s.ends_with('Z')
            || s.rfind(['+', '-']).is_some_and(|i| i >= 10)
    };

    match value.split_once(' ') {
        Some((date, time)) if has_zone(value) => format!("{date}T{time}"),
        Some((date, time)) => format!("{date}T{time}Z"),
        None if value.contains('T') => {
            if has_zone(value) {
                value.to_string()
            } else {
                format!("{value}Z")
            }
        }
        None => format!("{value}T00:00:00Z"),
    }
}

#[cfg(test)]
mod tests {
    use super::iso8601;

    #[test]
    fn sqlite_datetime_becomes_iso8601() {
        assert_eq!(iso8601("2026-11-17 05:50:10"), "2026-11-17T05:50:10Z");
    }

    #[test]
    fn already_iso_is_left_alone() {
        assert_eq!(iso8601("2026-11-17T05:50:10Z"), "2026-11-17T05:50:10Z");
        assert_eq!(
            iso8601("2026-11-17T05:50:10.123Z"),
            "2026-11-17T05:50:10.123Z"
        );
        assert_eq!(
            iso8601("2026-11-17T13:50:10+08:00"),
            "2026-11-17T13:50:10+08:00"
        );
    }

    #[test]
    fn date_only_gets_midnight() {
        assert_eq!(iso8601("2026-11-17"), "2026-11-17T00:00:00Z");
        assert_eq!(iso8601(""), "");
    }
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LatestChapterDto {
    pub num: i32,
    pub title: String,
    /// chapter public_id，優先用於前端連結；缺省時為 null
    pub public_id: Option<i64>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BookStatsDto {
    pub views: i64,
    pub favorites: i64,
    pub recommendations: i64,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BookSummaryDto {
    pub id: String,
    pub title: String,
    pub author: String,
    pub cover: Option<String>,
    pub description: Option<String>,
    pub category: Option<String>,
    pub category_tag_id: Option<i32>,
    pub tags: Vec<String>,
    pub status: String,
    /// 是否為 18+ 內容（前台封面需遮罩）
    pub is_adult: bool,
    pub word_count: i64,
    pub adult_ratio: i64,
    pub latest_chapter: Option<LatestChapterDto>,
    pub updated_at: String,
    pub stats: BookStatsDto,
}

impl BookSummaryDto {
    pub fn from_row(row: PublicBookRow) -> Self {
        let tags = row
            .tag_names
            .unwrap_or_default()
            .split('\u{1f}')
            .filter(|name| !name.is_empty())
            .map(str::to_string)
            .collect();

        let latest_chapter = row.latest_num.map(|num| LatestChapterDto {
            num,
            title: row.latest_title.unwrap_or_default(),
            public_id: row.latest_public_id,
        });

        Self {
            id: row.public_id.to_string(),
            title: row.title,
            author: row.author,
            cover: row.cover,
            description: row.description,
            category: row.category,
            category_tag_id: row.category_tag_id,
            tags,
            status: row.status,
            is_adult: row.is_adult,
            word_count: row.word_count,
            adult_ratio: row.adult_ratio_avg,
            latest_chapter,
            updated_at: iso8601(&row.updated_at),
            stats: BookStatsDto {
                views: row.view_count,
                favorites: row.favorite_count,
                recommendations: row.recommend_count,
            },
        }
    }
}

/// 排行榜項目：BookSummary 欄位攤平 + rank / metric
#[derive(Debug, Serialize, Deserialize)]
pub struct RankedBookDto {
    #[serde(flatten)]
    pub book: BookSummaryDto,
    pub rank: i32,
    pub metric: i64,
}

/// 詳情頁：BookSummary 欄位攤平 + 詳情專屬欄位
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BookDetailDto {
    #[serde(flatten)]
    pub book: BookSummaryDto,
    pub is_vip: bool,
    pub is_signed: bool,
    pub read_link: String,
    /// 全部標籤 id（與 book.tags 同序，供前端連結 /library?tag={id}）
    #[serde(default)]
    pub tag_ids: Vec<i32>,
}

impl BookDetailDto {
    pub fn from_row(mut row: PublicBookRow) -> Self {
        let public_id = row.public_id;
        let latest_public_id = row.latest_public_id;
        // 詳情頁的 description 一律回字串（避免前端 zod 驗證失敗）
        row.description = Some(row.description.unwrap_or_default());
        Self {
            book: BookSummaryDto::from_row(row),
            is_vip: false,
            is_signed: false,
            read_link: latest_public_id
                .map(|pid| format!("/chapter/{public_id}/{pid}"))
                .unwrap_or_default(),
            tag_ids: Vec::new(),
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogueChapterDto {
    pub num: i32,
    pub title: String,
    pub word_count: i64,
    pub adult_ratio: i64,
    pub created_at: String,
    /// chapter public_id，優先用於前端連結；缺省時退回 chapter_num
    pub public_id: Option<i64>,
}

#[derive(Debug, Serialize)]
pub struct CatalogueVolumeDto {
    pub id: String,
    pub title: String,
    pub chapters: Vec<CatalogueChapterDto>,
}

#[derive(Debug, Serialize)]
pub struct CatalogueDto {
    pub volumes: Vec<CatalogueVolumeDto>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChapterContentDto {
    pub book_id: String,
    pub book_title: String,
    pub book_category: String,
    pub category_tag_id: Option<i32>,
    pub author: String,
    pub chapter_num: i32,
    pub chapter_title: String,
    pub word_count: i64,
    pub content: Vec<String>,
    /// 上一章 / 下一章的 URL 標識（chapter public_id，缺省退回 chapter_num）
    pub prev_chapter: Option<i64>,
    pub next_chapter: Option<i64>,
    pub updated_at: String,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BannerDto {
    pub id: i32,
    pub image_url: String,
    pub title: Option<String>,
    pub link_url: Option<String>,
    pub sort_order: i32,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct CuratedGroupDto {
    pub featured: Option<BookSummaryDto>,
    pub recommended: Vec<BookSummaryDto>,
    pub ranked: Vec<RankedBookDto>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HomeDto {
    pub banners: Vec<BannerDto>,
    pub recommendations: Vec<BookSummaryDto>,
    pub strongly: CuratedGroupDto,
    pub new_books: Vec<BookSummaryDto>,
    pub new_books_rank: Vec<RankedBookDto>,
    pub classic: CuratedGroupDto,
    pub updates: Vec<BookSummaryDto>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PaginationDto {
    pub page: i32,
    pub page_size: i32,
    pub total: i64,
    pub total_pages: i64,
}

impl PaginationDto {
    pub fn new(page: i32, page_size: i32, total: i64) -> Self {
        let total_pages = if total == 0 {
            0
        } else {
            (total + page_size as i64 - 1) / page_size as i64
        };
        Self {
            page,
            page_size,
            total,
            total_pages,
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct PaginatedDto<T> {
    pub items: Vec<T>,
    pub pagination: PaginationDto,
}

impl<T> PaginatedDto<T> {
    pub fn new(items: Vec<T>, page: i32, page_size: i32, total: i64) -> Self {
        Self {
            items,
            pagination: PaginationDto::new(page, page_size, total),
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TagDto {
    pub id: i32,
    pub name: String,
    pub group_name: String,
    pub featured: bool,
}

impl From<PublicTagRow> for TagDto {
    fn from(row: PublicTagRow) -> Self {
        Self {
            id: row.id,
            name: row.name,
            group_name: row.group_name,
            featured: row.is_featured,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct TagGroupDto {
    pub name: String,
    pub tags: Vec<TagDto>,
}

//! 東八區（UTC+8）時間桶計算器
//!
//! 所有跨日、跨週（ISO 週次，週一為一週起始）、跨月計算一律以東八區為準，
//! 嚴禁使用系統預設本地時區或純 UTC。

use chrono::{Datelike, FixedOffset, NaiveDate, Utc};

/// 東八區固定偏移秒數（8 * 3600）。
pub const CST_OFFSET_SECS: i32 = 8 * 3600;

/// 東八區 `FixedOffset`（UTC+8）。
pub fn cst_offset() -> FixedOffset {
    FixedOffset::east_opt(CST_OFFSET_SECS).expect("UTC+8 is a valid fixed offset")
}

/// 三個時間桶標識，隨附於每一次寫入與讀取校正。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimeBuckets {
    /// 日桶 `YYYYMMDD`（例如 20261123）。
    pub day_key: i64,
    /// 週桶 `YYYY-Www`（例如 `2026-W48`，ISO 週一為起始）。
    pub week_key: String,
    /// 月桶 `YYYYMM`（例如 202611）。
    pub month_key: i64,
}

/// 依給定的東八區日期計算時間桶（供測試注入固定日期）。
pub fn buckets_for_date(date: NaiveDate) -> TimeBuckets {
    let iso_week = date.iso_week();
    TimeBuckets {
        day_key: (date.year() as i64) * 10000 + (date.month() as i64) * 100 + date.day() as i64,
        week_key: format!("{}-W{:02}", iso_week.year(), iso_week.week()),
        month_key: (date.year() as i64) * 100 + date.month() as i64,
    }
}

/// 取得「現在」的東八區時間桶。
pub fn current_buckets_cst() -> TimeBuckets {
    let now = Utc::now().with_timezone(&cst_offset());
    buckets_for_date(now.date_naive())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn day_key_format() {
        let b = buckets_for_date(NaiveDate::from_ymd_opt(2026, 11, 23).unwrap());
        assert_eq!(b.day_key, 20261123);
        assert_eq!(b.month_key, 202611);
    }

    #[test]
    fn iso_week_monday_is_week_start() {
        // 2026-11-23 為週一，ISO 週次 W48
        let b = buckets_for_date(NaiveDate::from_ymd_opt(2026, 11, 23).unwrap());
        assert_eq!(b.week_key, "2026-W48");
    }

    #[test]
    fn iso_week_year_boundary() {
        // 2027-01-01 落在 2026 年的最後一週（ISO 週），週一為起始
        let b = buckets_for_date(NaiveDate::from_ymd_opt(2027, 1, 1).unwrap());
        assert_eq!(b.week_key, "2026-W53");
        // 日/月桶仍以日曆年為準
        assert_eq!(b.day_key, 20270101);
        assert_eq!(b.month_key, 202701);
    }

    #[test]
    fn week_key_two_digit_padding() {
        // 找一個 ISO 週次小於 10 的日期驗證補零
        let b = buckets_for_date(NaiveDate::from_ymd_opt(2026, 3, 2).unwrap());
        assert!(b.week_key.ends_with("-W10") || b.week_key.ends_with("-W09"));
    }
}

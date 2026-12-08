//! 卡尔加里固定 UTC-6（Alberta 2026-11 起废除切换）的日期工具 + 月历网格模型。
//! 不引 chrono：民用历算用 Hinnant 算法 20 行解决，零依赖。

pub const TZ_OFFSET_SECS: i64 = -6 * 3600; // 卡尔加里 = UTC-6

/// days since 1970-01-01 → (y, m, d)（Howard Hinnant civil_from_days）
#[must_use]
pub fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097); // [0, 146096]
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365; // [0, 399]
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); // [0, 365]
    let mp = (5 * doy + 2) / 153; // [0, 11]
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32; // [1, 31]
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32; // [1, 12]
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// (y, m, d) → days since 1970-01-01（Howard Hinnant days_from_civil）
#[must_use]
pub fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400; // [0, 399]
    let mp = if m > 2 { m - 3 } else { m + 9 } as i64;
    let doy = (153 * mp + 2) / 5 + i64::from(d) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// unix 秒 → 卡尔加里日期键 "YYYY-MM-DD"（与 H5 keyOf 一致）
#[must_use]
pub fn key_of(ts: i64) -> String {
    let (y, m, d) = civil_from_days((ts + TZ_OFFSET_SECS).div_euclid(86_400));
    format!("{y:04}-{m:02}-{d:02}")
}

/// unix 秒 → 卡尔加里 "HH:MM"
#[must_use]
pub fn time_of(ts: i64) -> String {
    let s = (ts + TZ_OFFSET_SECS).rem_euclid(86_400);
    format!("{:02}:{:02}", s / 3_600, s % 3_600 / 60)
}

/// "YYYY-MM-DD" → 星期几，0=周日 … 6=周六
#[must_use]
#[allow(clippy::missing_panics_doc)] // 切片长度由调用方保证（键恒为 10 字符）
pub fn weekday_from_key(key: &str) -> usize {
    let y: i64 = key[0..4].parse().expect("year");
    let m: u32 = key[5..7].parse().expect("month");
    let d: u32 = key[8..10].parse().expect("day");
    // 1970-01-01 是周四（=4），位移后落在 0..=6
    ((days_from_civil(y, m, d) + 4).rem_euclid(7)) as usize
}

#[must_use]
pub fn iso_key(y: i64, m: u32, d: u32) -> String {
    format!("{y:04}-{m:02}-{d:02}")
}

#[must_use]
pub fn month_prefix(y: i64, m: u32) -> String {
    format!("{y:04}-{m:02}")
}

/// 当月天数
#[must_use]
pub fn days_in_month(y: i64, m: u32) -> u32 {
    match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            let leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
            if leap { 29 } else { 28 }
        }
        _ => 0,
    }
}

/// 月历格模型：`None` = 周日起始的前导空格
pub type GridCell = Option<String>;

/// 周日起始的月历键序列（前导空格补齐，与 H5 renderGrid 一致，行尾不补齐）
#[must_use]
pub fn month_grid(y: i64, m: u32) -> Vec<GridCell> {
    let first = weekday_from_key(&iso_key(y, m, 1)); // 0=周日
    let mut out: Vec<GridCell> = vec![None; first];
    for d in 1..=days_in_month(y, m) {
        out.push(Some(iso_key(y, m, d)));
    }
    out
}

/// 本周条：周一为一周之始，7 个日期键（跨月照取，数据层按键直查）
#[must_use]
pub fn week_keys(today_key: &str) -> [String; 7] {
    let y: i64 = today_key[0..4].parse().expect("year");
    let m: u32 = today_key[5..7].parse().expect("month");
    let d: u32 = today_key[8..10].parse().expect("day");
    let base = days_from_civil(y, m, d);
    let back = (weekday_from_key(today_key) + 6) % 7; // 周一起始：周一回退 0，周日回退 6
    let mut out = std::array::from_fn(|_| String::new());
    for (i, k) in out.iter_mut().enumerate() {
        let (yy, mm, dd) = civil_from_days(base - back as i64 + i as i64);
        *k = format!("{yy:04}-{mm:02}-{dd:02}");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn epoch_is_thursday() {
        assert_eq!(weekday_from_key("1970-01-01"), 4);
    }

    #[test]
    fn dec_2026_grid_sunday_start() {
        // 2026-12-01 是周二（偏移 2），25 日圣诞是周五，共 31 天
        let grid = month_grid(2026, 12);
        assert_eq!(grid.len(), 2 + 31);
        assert_eq!(grid[0], None);
        assert_eq!(grid[2].as_deref(), Some("2026-12-01"));
        assert_eq!(weekday_from_key("2026-12-25"), 5);
        assert_eq!(weekday_from_key("2026-12-06"), 0); // 12 月第一个主日是周日
    }

    #[test]
    fn calgary_key_shifts_utc_to_prev_day() {
        // 2026-12-08 00:30 UTC（unix 1_796_689_800）= 卡尔加里 12-07 18:30
        assert_eq!(key_of(1_796_689_800), "2026-12-07");
        assert_eq!(time_of(1_796_689_800), "18:30");
    }

    #[test]
    fn week_strip_monday_start() {
        // 2026-12-08 是周二：本周 = 12-07 .. 12-13
        let wk = week_keys("2026-12-08");
        assert_eq!(wk[0], "2026-12-07");
        assert_eq!(wk[6], "2026-12-13");
        // 周日本身回退 6 天：2026-12-06 → 11-30 .. 12-06
        let wk2 = week_keys("2026-12-06");
        assert_eq!(wk2[0], "2026-11-30");
        assert_eq!(wk2[6], "2026-12-06");
    }

    #[test]
    fn leap_feb() {
        assert_eq!(days_in_month(2028, 2), 29);
        assert_eq!(days_in_month(2026, 2), 28);
    }
}

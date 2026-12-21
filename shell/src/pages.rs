//! Dates as the history shows them: the computer's offset from UTC, and a day's label.
/// Seconds east of UTC here now (Windows' zone, with its daylight saving when it's on).
pub fn utc_offset() -> i64 {
    #[cfg(windows)]
    {
        use windows::Win32::System::Time::{GetTimeZoneInformation, TIME_ZONE_INFORMATION};
        let mut z = TIME_ZONE_INFORMATION::default();
        let kind = unsafe { GetTimeZoneInformation(&mut z) };
        let extra = if kind == 2 { z.DaylightBias } else { z.StandardBias };
        return -((z.Bias + extra) as i64) * 60;
    }
    #[allow(unreachable_code)]
    0
}

/// Days since 1970-01-01 as (year, month, day) (Howard Hinnant's civil_from_days).
fn civil(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

/// The time `at` (seconds since the epoch) is on the clock here.
pub fn clock(at: u64) -> String {
    let t = (at as i64 + utc_offset()).rem_euclid(86_400);
    format!("{:02}:{:02}", t / 3600, t / 60 % 60)
}

/// The heading over a day's pages: Today, Yesterday, or its date.
pub fn day_label(day: i64, today: i64) -> String {
    match today - day {
        0 => crate::l10n::t("Today").to_string(),
        1 => crate::l10n::t("Yesterday").to_string(),
        -1 => crate::l10n::t("Tomorrow").to_string(),
        _ => {
            let (y, m, d) = civil(day);
            format!("{d:02}/{m:02}/{y}")
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn days_turn_into_dates() {
        assert_eq!(super::civil(0), (1970, 1, 1));
        assert_eq!(super::civil(20_793), (2026, 12, 6));
        assert_eq!(super::civil(11_016), (2000, 2, 29));
        assert_eq!(super::day_label(5, 5), "Today");
    }
}

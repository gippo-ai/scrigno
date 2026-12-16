//! Wall-clock helpers: Unix timestamps and their display form.

/// Seconds since the Unix epoch.
pub fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// A Unix timestamp (UTC) as the current language writes dates: `yyyy-mm-dd hh:mm` in English (unambiguous across
/// the US and UK orders), `dd/mm/yyyy hh:mm` in Italian.
pub fn fmt_time(t: i64) -> String {
    fmt_time_in(crate::i18n::lang(), t)
}

fn fmt_time_in(lang: crate::i18n::Lang, t: i64) -> String {
    let days = t.div_euclid(86400);
    let secs = t.rem_euclid(86400);
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    let (h, min) = (secs / 3600, (secs % 3600) / 60);
    match lang {
        crate::i18n::Lang::En => format!("{y}-{m:02}-{d:02} {h:02}:{min:02}"),
        crate::i18n::Lang::It => format!("{d:02}/{m:02}/{y} {h:02}:{min:02}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::Lang;

    #[test]
    fn dates_follow_the_language() {
        // 2024-02-29 13:05 UTC, a leap day
        let t = 1_709_211_900;
        assert_eq!(fmt_time_in(Lang::En, t), "2024-02-29 13:05");
        assert_eq!(fmt_time_in(Lang::It, t), "29/02/2024 13:05");
        assert_eq!(fmt_time_in(Lang::En, 0), "1970-01-01 00:00");
        assert_eq!(fmt_time(0), "1970-01-01 00:00", "English is the default");
    }
}

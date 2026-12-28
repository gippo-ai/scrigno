//! Wall-clock helpers: Unix timestamps and their display form.
//!
//! Times are stored as Unix timestamps and shown in the computer's local time. The offset from UTC comes from the
//! system (`localtime_r` on Unix, `SystemTimeToTzSpecificLocalTime` on Windows) for the moment shown, so a date in
//! summer is shown with summer time even in winter.
#![allow(
    unsafe_code,
    reason = "asking the system for its time zone offset is a C call on every platform"
)]

/// Seconds since the Unix epoch.
pub fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// A Unix timestamp in local time, as the current language writes dates: `yyyy-mm-dd hh:mm` in English (unambiguous
/// across the US and UK orders), `dd/mm/yyyy hh:mm` in Italian.
pub fn fmt_time(t: i64) -> String {
    fmt_time_in(crate::i18n::lang(), t.saturating_add(local_offset(t)))
}

/// The day of a Unix timestamp that stands for a date alone (a birthday), read in UTC so that it never shifts.
pub fn fmt_date(t: i64) -> String {
    let full = fmt_time_in(crate::i18n::lang(), t);
    full.split(' ').next().unwrap_or_default().into()
}

/// The Unix timestamp of a moment written `2024-02-29T13:05:07.123Z`, always in UTC. Anything else is `None`.
pub fn parse_iso(text: &str) -> Option<i64> {
    let text = text.strip_suffix('Z')?;
    let (date, time) = text.split_once('T')?;
    let time = time.split('.').next()?;
    let parts = |s: &str, by: char| -> Option<[i64; 3]> {
        let all: Option<Vec<i64>> = s.split(by).map(|p| p.parse::<u16>().ok().map(i64::from)).collect();
        all?.try_into().ok()
    };
    let ([y, m, d], [h, min, s]) = (parts(date, '-')?, parts(time, ':')?);
    let good = (1..=12).contains(&m) && (1..=31).contains(&d) && h < 24 && min < 60 && s <= 60;
    good.then(|| days_from_civil(y, m, d) * 86400 + h * 3600 + min * 60 + s)
}

/// The moment `t` in UTC, as `parse_iso` reads it.
pub fn to_iso(t: i64) -> String {
    let (y, m, d) = civil_from_days(t.div_euclid(86400));
    let s = t.rem_euclid(86400);
    let (h, min, s) = (s / 3600, s % 3600 / 60, s % 60);
    format!("{y:04}-{m:02}-{d:02}T{h:02}:{min:02}:{s:02}.000Z")
}

/// How far local time is ahead of UTC at the moment `t`, in seconds; 0 when the system cannot say.
#[cfg(unix)]
fn local_offset(t: i64) -> i64 {
    // `time_t` is 64 bits on every platform Scrigno is built for
    let at = t as libc::time_t;
    // SAFETY: `tm` is plain old data (integers and, on some systems, a pointer that may be null), so all zeroes is a
    // valid value of it.
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    // SAFETY: both pointers come from live locals and are valid for the call; the re-entrant `localtime_r` writes only
    // into `tm` and keeps neither pointer.
    let filled = unsafe { libc::localtime_r(&at, &mut tm) };
    if filled.is_null() { 0 } else { tm.tm_gmtoff as i64 }
}

/// How far local time is ahead of UTC at the moment `t`, in seconds; 0 when the system cannot say.
#[cfg(windows)]
fn local_offset(t: i64) -> i64 {
    use windows_sys::Win32::Foundation::{FILETIME, SYSTEMTIME};
    use windows_sys::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};
    // a FILETIME counts 100 ns steps from 1601-01-01
    let Some(ticks) = t
        .checked_add(11_644_473_600)
        .and_then(|s| s.checked_mul(10_000_000))
        .filter(|v| *v >= 0)
    else {
        return 0;
    };
    let file = FILETIME {
        dwLowDateTime: ticks as u32,
        dwHighDateTime: (ticks >> 32) as u32,
    };
    let (mut utc, mut local) = (SYSTEMTIME::default(), SYSTEMTIME::default());
    // SAFETY: every pointer is to a live local of the type the call expects, valid for the call; the calls keep none.
    // A null time zone means "the one the computer is set to".
    let ok = unsafe {
        FileTimeToSystemTime(&file, &mut utc) != 0
            && SystemTimeToTzSpecificLocalTime(std::ptr::null(), &utc, &mut local) != 0
    };
    if !ok {
        return 0;
    }
    let seconds = |st: &SYSTEMTIME| {
        days_from_civil(i64::from(st.wYear), i64::from(st.wMonth), i64::from(st.wDay)) * 86400
            + i64::from(st.wHour) * 3600
            + i64::from(st.wMinute) * 60
            + i64::from(st.wSecond)
    };
    seconds(&local) - seconds(&utc)
}

/// Days from 1970-01-01 to a date of the proleptic Gregorian calendar (the inverse of `civil_from_days`;
/// both are the "civil" algorithms from Howard Hinnant's date library notes).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = if m > 2 { m - 3 } else { m + 9 };
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

/// The date `days` after 1970-01-01.
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}

fn fmt_time_in(lang: crate::i18n::Lang, t: i64) -> String {
    let (y, m, d) = civil_from_days(t.div_euclid(86400));
    let secs = t.rem_euclid(86400);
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
    fn a_written_moment_is_read_back() {
        assert_eq!(parse_iso("2024-02-29T13:05:00.000Z"), Some(1_709_211_900));
        assert_eq!(parse_iso("1970-01-01T00:00:00Z"), Some(0));
        for bad in [
            "",
            "Z",
            "2024-02-29",
            "2024-13-01T00:00:00Z",
            "2024-02-29T13:05Z",
            "2024-02-29T25:00:00Z",
            "a-b-cTd:e:fZ",
        ] {
            assert_eq!(parse_iso(bad), None, "{bad}");
        }
        assert_eq!(fmt_date(1_709_211_900), "2024-02-29");
        assert_eq!(to_iso(1_709_211_907), "2024-02-29T13:05:07.000Z");
        for t in [0, 1, 951_782_399, 1_709_211_907, 4_102_444_800] {
            assert_eq!(parse_iso(&to_iso(t)), Some(t));
        }
        assert_eq!(fmt_date(i64::MIN), fmt_date(i64::MIN), "no overflow");
    }

    #[test]
    fn dates_follow_the_language() {
        // 2024-02-29 13:05 UTC, a leap day
        let t = 1_709_211_900;
        assert_eq!(fmt_time_in(Lang::En, t), "2024-02-29 13:05");
        assert_eq!(fmt_time_in(Lang::It, t), "29/02/2024 13:05");
        assert_eq!(fmt_time_in(Lang::En, 0), "1970-01-01 00:00");
        assert_eq!(
            fmt_time(t),
            fmt_time_in(Lang::En, t + local_offset(t)),
            "English is the default, in local time"
        );
    }

    #[test]
    fn the_local_offset_is_one_a_time_zone_can_have() {
        // zones run from UTC-12 to UTC+14, in steps of at least a quarter of an hour
        for t in [1_709_211_900, 1_719_792_000, now()] {
            let offset = local_offset(t);
            assert!((-12 * 3600..=14 * 3600).contains(&offset), "{offset}");
            assert_eq!(offset % 900, 0, "{offset}");
        }
    }

    #[test]
    fn days_and_dates_convert_both_ways() {
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        assert_eq!(days_from_civil(2024, 2, 29) * 86400 + 13 * 3600 + 5 * 60, 1_709_211_900);
        assert_eq!(days_from_civil(1969, 12, 31), -1);
        assert_eq!(days_from_civil(2000, 3, 1), 11_017);
    }
}

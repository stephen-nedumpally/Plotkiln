//! Date strings as plotly.js reads them, for axis autotype.
//!
//! Contains code ported from plotly.js (MIT License, Copyright (c) 2021
//! Plotly, Inc.) at commit `86000aab7b90ac1a6855ba09bbfe26551fc8c712`
//! (v4.3.1), from `src/lib/dates.js` (`DATETIME_REGEXP`, `dateTime2ms` for
//! the gregorian calendar and `isDateTime`).
//!
//! The native route draws no date axes yet (week 3, D6). Autotype still has
//! to know whether a value is a date, because `moreDates` decides between a
//! date axis, which the gate refuses, and a category or linear axis, which
//! it draws.

use serde_json::Value;

use super::coerce::is_js_space;
use super::jsnum::js_string;

/// Whether a value is a date to plotly.js.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DateTest {
    /// `dateTime2ms` gives a time.
    Yes,
    /// `dateTime2ms` gives `BADNUM`.
    No,
    /// The answer depends on something the port does not model: a line
    /// terminator (the regular expression has the `m` flag, so a later
    /// line can match on its own) or 29 February with a two-digit year
    /// (which century that is depends on the clock, through `YFIRST`).
    Unsure,
}

/// A JavaScript line terminator, where `^` and `$` match under the `m`
/// flag.
fn is_line_terminator(c: char) -> bool {
    matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}')
}

/// The digits starting at `i`, as `(end, value)`.
fn digits(b: &[u8], i: usize) -> (usize, &[u8]) {
    let mut j = i;
    while j < b.len() && b[j].is_ascii_digit() {
        j += 1;
    }
    (j, &b[i..j])
}

fn value(d: &[u8]) -> u32 {
    d.iter().fold(0u32, |n, c| n * 10 + u32::from(c - b'0'))
}

/// Days in `month` (1..=12) of proleptic gregorian `year` (year 0 is a leap
/// year), as JavaScript's `Date` counts them.
fn days_in_month(year: i64, month: u32) -> u32 {
    let leap = year.rem_euclid(4) == 0 && (year.rem_euclid(100) != 0 || year.rem_euclid(400) == 0);
    match month {
        2 if leap => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// The captures of `DATETIME_REGEXP` that `dateTime2ms` reads: year text,
/// month, day. `None` when the text does not match.
///
/// `/^\s*(-?\d\d\d\d|\d\d)(-(\d?\d)(-(\d?\d)([ Tt]([01]?\d|2[0-3])(:([0-5]\d)(:([0-5]\d(\.\d+)?))?(Z|z|[+\-]\d\d(:?\d\d)?)?)?)?)?)?\s*$/`
///
/// Every number in the pattern is a run of digits between non-digits, so
/// the match, when there is one, takes each run whole: the captures do not
/// depend on backtracking order and a direct scan finds them.
fn match_datetime(s: &str) -> Option<(&str, u32, u32)> {
    let t = s.trim_matches(is_js_space);
    let b = t.as_bytes();
    let mut i = 0;
    // year: -?\d\d\d\d | \d\d
    let neg = b.first() == Some(&b'-');
    if neg {
        i = 1;
    }
    let (j, y) = digits(b, i);
    if !(y.len() == 4 || (!neg && y.len() == 2)) {
        return None;
    }
    let year = &t[..j];
    i = j;
    let (mut month, mut day) = (1, 1);
    let done = |i: usize| i == b.len();
    if done(i) {
        return Some((year, month, day));
    }
    // -(\d?\d)
    if b[i] != b'-' {
        return None;
    }
    let (j, m) = digits(b, i + 1);
    if !(1..=2).contains(&m.len()) {
        return None;
    }
    month = value(m);
    i = j;
    if done(i) {
        return Some((year, month, day));
    }
    if b[i] != b'-' {
        return None;
    }
    let (j, d) = digits(b, i + 1);
    if !(1..=2).contains(&d.len()) {
        return None;
    }
    day = value(d);
    i = j;
    if done(i) {
        return Some((year, month, day));
    }
    // [ Tt]([01]?\d|2[0-3])
    if !matches!(b[i], b' ' | b'T' | b't') {
        return None;
    }
    let (j, h) = digits(b, i + 1);
    let hour_ok = match h.len() {
        1 => true,
        2 => value(h) <= 23,
        _ => false,
    };
    if !hour_ok {
        return None;
    }
    i = j;
    if done(i) {
        return Some((year, month, day));
    }
    // :([0-5]\d)
    let two_sixty = |d: &[u8]| d.len() == 2 && d[0] <= b'5';
    if b[i] != b':' {
        return None;
    }
    let (j, mm) = digits(b, i + 1);
    if !two_sixty(mm) {
        return None;
    }
    i = j;
    // (:([0-5]\d(\.\d+)?))?
    if i < b.len() && b[i] == b':' {
        let (j, ss) = digits(b, i + 1);
        if !two_sixty(ss) {
            return None;
        }
        i = j;
        if i < b.len() && b[i] == b'.' {
            let (j, f) = digits(b, i + 1);
            if f.is_empty() {
                return None;
            }
            i = j;
        }
    }
    // (Z|z|[+\-]\d\d(:?\d\d)?)?
    if i < b.len() {
        match b[i] {
            b'Z' | b'z' => i += 1,
            b'+' | b'-' => {
                let (j, hh) = digits(b, i + 1);
                match hh.len() {
                    2 => {
                        i = j;
                        if i < b.len() && b[i] == b':' {
                            let (j, m2) = digits(b, i + 1);
                            if m2.len() != 2 {
                                return None;
                            }
                            i = j;
                        }
                    }
                    4 => i = j,
                    _ => return None,
                }
            }
            _ => return None,
        }
    }
    done(i).then_some((year, month, day))
}

/// Port of `dateTime2ms(s) !== BADNUM` for the gregorian calendar
/// (`Lib.isDateTime`): only strings and numbers can be dates, numbers by
/// their JavaScript string.
pub fn is_date_time(v: &Value) -> DateTest {
    let s = match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => js_string(n.as_f64().unwrap_or(f64::NAN)),
        _ => return DateTest::No,
    };
    if s.chars().any(is_line_terminator) {
        return DateTest::Unsure;
    }
    let Some((year, month, day)) = match_datetime(&s) else {
        return DateTest::No;
    };
    // `new Date(Date.UTC(2000, m, d, H, M))`, then `setUTCFullYear(y)`; the
    // month and the day must survive both.
    if !(1..=12).contains(&month) || day == 0 {
        return DateTest::No;
    }
    let y: i64 = if year.len() == 2 {
        if month == 2 && day == 29 {
            return DateTest::Unsure;
        }
        // Any year with these two digits has the same month lengths,
        // except for 29 February (handled above).
        2000 + i64::from(value(year.as_bytes()))
    } else {
        year.parse().unwrap_or(0)
    };
    if day > days_in_month(y, month) {
        DateTest::No
    } else {
        DateTest::Yes
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn t(v: Value) -> DateTest {
        is_date_time(&v)
    }

    #[test]
    fn dates_as_plotly_reads_them() {
        use DateTest::*;
        for (v, want) in [
            (json!("2020"), Yes),
            (json!("2020-01"), Yes),
            (json!("2020-1-5"), Yes),
            (json!(" 2020-01-01 "), Yes),
            (json!("2020-01-01 23:59"), Yes),
            (json!("2020-01-01T9:05"), Yes),
            (json!("2020-01-01 12"), Yes),
            (json!("2020-01-01 24"), No),
            (json!("2020-01-01 12:5"), No),
            (json!("2020-01-01 12:30:59.5"), Yes),
            (json!("2020-01-01 12:30:59."), No),
            (json!("2020-01-01 12:30Z"), Yes),
            (json!("2020-01-01 12:30+05:30"), Yes),
            (json!("2020-01-01 12:30+0530"), Yes),
            (json!("2020-01-01 12:30+053"), No),
            (json!("2020-01-01Z"), No),
            (json!("2020-01-01  12:00"), No),
            (json!("2020-02-29"), Yes),
            (json!("2021-02-29"), No),
            (json!("1900-02-29"), No),
            (json!("0000-02-29"), Yes),
            (json!("-0004-02-29"), Yes),
            (json!("-20"), No),
            (json!("2020-13-01"), No),
            (json!("2020-00-01"), No),
            (json!("2020-04-31"), No),
            (json!("20-04-30"), Yes),
            (json!("20-02-29"), Unsure),
            (json!("202"), No),
            (json!("20201"), No),
            (json!("a2020"), No),
            (json!("2020\n"), Unsure),
            (json!(2020), Yes),
            (json!(20), Yes),
            (json!(5), No),
            (json!(1.5), No),
            (json!(-2020), Yes),
            (json!(true), No),
            (json!(null), No),
            (json!("２０２０"), No),
        ] {
            assert_eq!(t(v.clone()), want, "{v}");
        }
    }
}

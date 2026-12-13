//! Dates as plotly.js reads, steps and writes them: autotype, the date axis
//! (phase 3, D6) and its tick labels.
//!
//! Contains code ported from plotly.js (MIT License, Copyright (c) 2021
//! Plotly, Inc.) at commit `86000aab7b90ac1a6855ba09bbfe26551fc8c712`
//! (v4.3.1), from `src/lib/dates.js` (`DATETIME_REGEXP`, `dateTime2ms` for
//! the gregorian calendar and `isDateTime`).
//!
//! Since phase 3 (D6) the native route draws date axes, so this module
//! also holds `ms2DateTime`, `dateTick0`, `dfltRange`, `incrementMonth`
//! (with plotly.js's limit of ±8.64e15 ms, past which it returns NaN) and
//! `formatDate`. Autotype uses `isDateTime`, because `moreDates` decides
//! between a date, category or linear axis.

use serde_json::Value;

use super::coerce::is_js_space;
use super::jsnum::{js_round, js_string, math_min as js_min, to_fixed};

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

/// The captures of `DATETIME_REGEXP` that `dateTime2ms` reads.
struct Captures<'a> {
    /// `match[1]`: two or four digits, maybe after `-`.
    year: &'a str,
    /// `match[3]`, 1 when missing.
    month: u32,
    /// `match[5]`, 1 when missing.
    day: u32,
    /// `match[7]`, 0 when missing.
    hour: u32,
    /// `match[9]`, 0 when missing.
    minute: u32,
    /// `match[11]` (seconds with any fraction), `None` when missing.
    second: Option<&'a str>,
}

/// The captures of `DATETIME_REGEXP` that `dateTime2ms` reads. `None` when
/// the text does not match.
///
/// `/^\s*(-?\d\d\d\d|\d\d)(-(\d?\d)(-(\d?\d)([ Tt]([01]?\d|2[0-3])(:([0-5]\d)(:([0-5]\d(\.\d+)?))?(Z|z|[+\-]\d\d(:?\d\d)?)?)?)?)?)?\s*$/`
///
/// Every number in the pattern is a run of digits between non-digits, so
/// the match, when there is one, takes each run whole: the captures do not
/// depend on backtracking order and a direct scan finds them.
fn match_datetime(s: &str) -> Option<Captures<'_>> {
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
    let mut c = Captures {
        year: &t[..j],
        month: 1,
        day: 1,
        hour: 0,
        minute: 0,
        second: None,
    };
    i = j;
    let done = |i: usize| i == b.len();
    if done(i) {
        return Some(c);
    }
    // -(\d?\d)
    if b[i] != b'-' {
        return None;
    }
    let (j, m) = digits(b, i + 1);
    if !(1..=2).contains(&m.len()) {
        return None;
    }
    c.month = value(m);
    i = j;
    if done(i) {
        return Some(c);
    }
    if b[i] != b'-' {
        return None;
    }
    let (j, d) = digits(b, i + 1);
    if !(1..=2).contains(&d.len()) {
        return None;
    }
    c.day = value(d);
    i = j;
    if done(i) {
        return Some(c);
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
    c.hour = value(h);
    i = j;
    if done(i) {
        return Some(c);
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
    c.minute = value(mm);
    i = j;
    // (:([0-5]\d(\.\d+)?))?
    if i < b.len() && b[i] == b':' {
        let s0 = i + 1;
        let (j, ss) = digits(b, s0);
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
        c.second = Some(&t[s0..i]);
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
    done(i).then_some(c)
}

/// `dateTime2ms` of a value.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DateMs {
    /// The time in ms since 1970 (UTC).
    Ms(f64),
    /// `BADNUM`.
    Bad,
    /// See [`DateTest::Unsure`]: a line terminator, or a two-digit year
    /// (its century depends on the clock through `YFIRST`).
    Unsure,
}

/// Port of `dateTime2ms(s)` for the gregorian calendar, on a JSON value:
/// only strings and numbers can be dates, numbers by their JavaScript
/// string. A two-digit year is [`DateMs::Unsure`] unless the date is
/// invalid in every century.
pub fn date_time_2ms(v: &Value) -> DateMs {
    let s = match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => js_string(n.as_f64().unwrap_or(f64::NAN)),
        _ => return DateMs::Bad,
    };
    if s.chars().any(is_line_terminator) {
        return DateMs::Unsure;
    }
    let Some(c) = match_datetime(&s) else {
        return DateMs::Bad;
    };
    // `new Date(Date.UTC(2000, m, d, H, M))`, then `setUTCFullYear(y)`; the
    // month and the day must survive both.
    if !(1..=12).contains(&c.month) || c.day == 0 {
        return DateMs::Bad;
    }
    let two_digit = c.year.len() == 2;
    let y: i64 = if two_digit {
        // Any year with these two digits has the same month lengths,
        // except for 29 February.
        if c.month == 2 && c.day == 29 {
            return DateMs::Unsure;
        }
        2000 + i64::from(value(c.year.as_bytes()))
    } else {
        c.year.parse().unwrap_or(0)
    };
    if c.day > days_in_month(y, c.month) {
        return DateMs::Bad;
    }
    if two_digit {
        return DateMs::Unsure;
    }
    let day = days_from_civil(y, c.month, c.day);
    let t = day * ONEDAY_I + i64::from(c.hour) * 3_600_000 + i64::from(c.minute) * 60_000;
    // `date.getTime() + S * ONESEC`, with `S = Number(match[11] || 0)`
    let sec: f64 = c.second.map_or(0.0, |x| x.parse().unwrap_or(f64::NAN));
    DateMs::Ms(t as f64 + sec * ONESEC)
}

/// Port of `dateTime2ms(s) !== BADNUM` for the gregorian calendar
/// (`Lib.isDateTime`).
pub fn is_date_time(v: &Value) -> DateTest {
    let s = match v {
        Value::String(_) | Value::Number(_) => v,
        _ => return DateTest::No,
    };
    match date_time_2ms(s) {
        DateMs::Ms(_) => DateTest::Yes,
        DateMs::Bad => DateTest::No,
        DateMs::Unsure => {
            // A two-digit year is a date whatever the century, unless it is
            // 29 February.
            let text = match s {
                Value::String(t) => t.clone(),
                Value::Number(n) => js_string(n.as_f64().unwrap_or(f64::NAN)),
                _ => String::new(),
            };
            if text.chars().any(is_line_terminator) {
                return DateTest::Unsure;
            }
            match match_datetime(&text) {
                Some(c) if c.year.len() == 2 && !(c.month == 2 && c.day == 29) => DateTest::Yes,
                _ => DateTest::Unsure,
            }
        }
    }
}

/// [`date_time_2ms`] of a string.
pub fn str_2ms(s: &str) -> DateMs {
    date_time_2ms(&Value::String(s.to_string()))
}

// ---- src/constants/numerical.ts ----

/// `ONESEC`.
pub const ONESEC: f64 = 1000.0;
/// `ONEMIN`.
pub const ONEMIN: f64 = 60000.0;
/// `ONEHOUR`.
pub const ONEHOUR: f64 = 3_600_000.0;
/// `ONEDAY`.
pub const ONEDAY: f64 = 86_400_000.0;
const ONEDAY_I: i64 = 86_400_000;
/// `ONEWEEK`.
pub const ONEWEEK: f64 = 604_800_000.0;
/// `ONEAVGMONTH`: 1/12 of `ONEAVGYEAR`.
pub const ONEAVGMONTH: f64 = 2_629_800_000.0;
/// `ONEAVGYEAR`: 365.25 days.
pub const ONEAVGYEAR: f64 = 31_557_600_000.0;

/// Port of src/lib/mod.ts `mod`: a remainder in `[0, d)`.
pub fn js_mod(v: f64, d: f64) -> f64 {
    let out = v % d;
    if out < 0.0 {
        out + d
    } else {
        out
    }
}

/// Days from 1970-01-01 to `y-m-d` in the proleptic gregorian calendar
/// (JavaScript's `Date`), `m` from 1.
fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let (m, d) = (i64::from(m), i64::from(d));
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The inverse of [`days_from_civil`]: `(year, month from 1, day)`.
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// The UTC fields of a JavaScript `Date` holding the integer time `t`
/// (what the `getUTC*` methods return).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fields {
    /// Full year.
    pub year: i64,
    /// Month, 0 to 11.
    pub month: u32,
    /// Day of the month, from 1.
    pub date: u32,
    /// Hours.
    pub hours: u32,
    /// Minutes.
    pub minutes: u32,
    /// Seconds.
    pub seconds: u32,
    /// Milliseconds.
    pub ms: u32,
    /// Day of the week, 0 for Sunday.
    pub day: u32,
    /// Days since 1 January of the year (`utcDay.count(utcYear(d), d)`).
    pub yday: u32,
}

impl Fields {
    /// The fields of `new Date(t)` for an integer `t`.
    pub fn of(t: i64) -> Fields {
        let days = t.div_euclid(ONEDAY_I);
        let rem = t.rem_euclid(ONEDAY_I);
        let (year, m, date) = civil_from_days(days);
        let rem = rem as u32;
        Fields {
            year,
            month: m - 1,
            date,
            hours: rem / 3_600_000,
            minutes: rem / 60_000 % 60,
            seconds: rem / 1000 % 60,
            ms: rem % 1000,
            day: (days + 4).rem_euclid(7) as u32,
            yday: (days - days_from_civil(year, 1, 1)) as u32,
        }
    }
}

/// `MIN_MS`: `dateTime2ms('-9999')`.
pub fn min_ms() -> f64 {
    (days_from_civil(-9999, 1, 1) * ONEDAY_I) as f64
}

/// `MAX_MS`: `dateTime2ms('9999-12-31 23:59:59.9999')`.
pub fn max_ms() -> f64 {
    let t = days_from_civil(9999, 12, 31) * ONEDAY_I + 23 * 3_600_000 + 59 * 60_000;
    t as f64 + 59.9999 * ONESEC
}

/// lib/dates.js `lpad`: `String(val + Math.pow(10, digits)).slice(1)`.
fn lpad(val: f64, digits: i32) -> String {
    js_string(val + 10f64.powi(digits))[1..].to_string()
}

/// d3-time-format `pad`.
fn d3_pad(value: i64, fill: &str, width: usize) -> String {
    let sign = if value < 0 { "-" } else { "" };
    let s = value.unsigned_abs().to_string();
    if s.len() < width {
        format!("{sign}{}{s}", fill.repeat(width - s.len()))
    } else {
        format!("{sign}{s}")
    }
}

const NINETYDAYS: f64 = 90.0 * ONEDAY;
const THREEHOURS: f64 = 3.0 * ONEHOUR;
const FIVEMIN: f64 = 5.0 * ONEMIN;

/// Port of lib/dates.js `ms2DateTime` for the gregorian calendar:
/// `YYYY-mm-dd HH:MM:SS.ssss`, dropping the time parts the range `r` (in ms)
/// makes too fine and trailing zero parts. `None` is `BADNUM`.
pub fn ms_to_date_time(ms: f64, r: f64) -> Option<String> {
    if !(ms >= min_ms() && ms <= max_ms()) {
        return None;
    }
    let msec_tenths = (js_mod(ms + 0.05, 1.0) * 10.0).floor();
    let ms_rounded = js_round(ms - msec_tenths / 10.0);
    let d = Fields::of(ms_rounded as i64);
    let date_str = format!(
        "{}-{}-{}",
        d3_pad(d.year % 10000, "0", 4),
        d3_pad(i64::from(d.month) + 1, "0", 2),
        d3_pad(i64::from(d.date), "0", 2)
    );
    let fine = |lim: f64, v: f64| if r < lim { v } else { 0.0 };
    let h = fine(NINETYDAYS, f64::from(d.hours));
    let m = fine(NINETYDAYS, f64::from(d.minutes));
    let s = fine(THREEHOURS, f64::from(d.seconds));
    let msec10 = fine(FIVEMIN, f64::from(d.ms) * 10.0 + msec_tenths);
    Some(include_time(date_str, h, m, s, msec10))
}

/// lib/dates.js `includeTime`.
fn include_time(mut date_str: String, h: f64, m: f64, s: f64, mut msec10: f64) -> String {
    if h != 0.0 || m != 0.0 || s != 0.0 || msec10 != 0.0 {
        date_str += &format!(" {}:{}", lpad(h, 2), lpad(m, 2));
        if s != 0.0 || msec10 != 0.0 {
            date_str += &format!(":{}", lpad(s, 2));
            if msec10 != 0.0 {
                let mut digits = 4;
                while msec10 % 10.0 == 0.0 {
                    digits -= 1;
                    msec10 /= 10.0;
                }
                date_str += &format!(".{}", lpad(msec10, digits));
            }
        }
    }
    date_str
}

/// `ax.r2l(ax.l2r(v))` on a date axis: `ms2DateTime(v, 0)` read back with
/// `dateTime2ms`, which is what an autoranged date range goes through
/// (`getAutoRange` returns strings). `None` where `ms2DateTime` gives
/// `BADNUM`.
pub fn round_trip(v: f64) -> Option<f64> {
    match str_2ms(&ms_to_date_time(v, 0.0)?) {
        DateMs::Ms(x) => Some(x),
        _ => None,
    }
}

/// `dateTick0(calendar, dayOfPhase)` in ms: 2000-01-01, or with
/// `day_of_week` 1 the Sunday 2000-01-02, 2 the Monday after it.
pub fn date_tick0(day_of_week: u32) -> f64 {
    let base = (days_from_civil(2000, 1, 1) * ONEDAY_I) as f64;
    base + f64::from(day_of_week) * ONEDAY
}

/// `Lib.dfltRange` for the gregorian calendar, in ms:
/// `['2000-01-01', '2001-01-01']`.
pub fn dflt_range() -> [f64; 2] {
    [
        (days_from_civil(2000, 1, 1) * ONEDAY_I) as f64,
        (days_from_civil(2001, 1, 1) * ONEDAY_I) as f64,
    ]
}

/// Port of set_convert.js `_cleanRange` for a date axis whose range ends
/// are dates, in ms: equal ends are split by a second each way around the
/// end (kept a second inside `MIN_MS`..`MAX_MS`), written back as strings
/// (`l2r`) and read again. A NaN end (not a date) gives the default range.
pub fn clean_date_range(r: [f64; 2]) -> [f64; 2] {
    if r[0].is_nan() || r[1].is_nan() {
        return dflt_range();
    }
    if r[0] == r[1] {
        let c = r[0].clamp(min_ms() + 1000.0, max_ms() - 1000.0);
        return [
            round_trip(c - 1000.0).unwrap_or(f64::NAN),
            round_trip(c + 1000.0).unwrap_or(f64::NAN),
        ];
    }
    r
}

const THREEDAYS: f64 = 3.0 * ONEDAY;
/// The largest time a JS `Date` holds, in ms either side of 1970 (TimeClip).
const MAX_DATE_MS: f64 = 8.64e15;

/// Port of lib/dates.js `incrementMonth` for the gregorian calendar.
pub fn increment_month(ms: f64, d_month: f64) -> f64 {
    // A JS Date holds at most 8.64e15 ms either side of 1970; past that
    // `new Date` and `setUTCMonth` give NaN (TimeClip), and plotly.js then
    // draws no further ticks. 300,000 years of months is beyond that range
    // from any valid start, and keeps the arithmetic below inside i64.
    if !ms.is_finite() || !d_month.is_finite() || d_month.abs() > 12.0 * 300_000.0 {
        return f64::NAN;
    }
    let time_ms = js_mod(ms, ONEDAY);
    let ms = js_round(ms - time_ms);
    // `var y = new Date(ms + THREEDAYS);`
    if (ms + THREEDAYS).abs() > MAX_DATE_MS {
        return f64::NAN;
    }
    let t = (ms + THREEDAYS) as i64;
    let f = Fields::of(t);
    // `y.setUTCMonth(y.getUTCMonth() + dMonth)`: MakeDay with the month
    // carried into the year.
    let nm = i64::from(f.month) + d_month as i64;
    let ym = f.year + nm.div_euclid(12);
    let mn = nm.rem_euclid(12) as u32;
    let day = days_from_civil(ym, mn + 1, 1) + i64::from(f.date) - 1;
    let set = (day * ONEDAY_I + t.rem_euclid(ONEDAY_I)) as f64;
    if set.abs() > MAX_DATE_MS {
        return f64::NAN;
    }
    set + time_ms - THREEDAYS
}

/// `ax._tickround` on a date axis: how much of a date the tick labels show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DateRound {
    /// `'y'`: the year.
    Year,
    /// `'m'`: month and year.
    Month,
    /// `'d'`: day, month and year.
    Day,
    /// `'M'`: hours and minutes.
    Minute,
    /// `'S'`: seconds.
    Second,
    /// A number: digits of fractional seconds.
    Digits(u32),
}

/// `MAXSECONDS` in lib/dates.js.
const MAXSECONDS: [f64; 5] = [59.0, 59.9, 59.99, 59.999, 59.9999];

/// Port of lib/dates.js `formatTime`: `HH:MM`, with seconds unless `tr`
/// is `'M'`.
fn format_time(x: f64, tr: DateRound) -> String {
    let time_part = js_mod(x + 0.05, ONEDAY);
    let mut time_str = format!(
        "{}:{}",
        lpad((time_part / ONEHOUR).floor(), 2),
        lpad(js_mod((time_part / ONEMIN).floor(), 60.0), 2)
    );
    if tr != DateRound::Minute {
        let tr = match tr {
            DateRound::Digits(n) => n,
            _ => 0,
        };
        let max = MAXSECONDS.get(tr as usize).copied().unwrap_or(f64::NAN);
        let sec = js_min(js_mod(x / ONESEC, 60.0), max);
        let mut sec_str = to_fixed(100.0 + sec, tr)[1..].to_string();
        if tr > 0 {
            sec_str = sec_str.trim_end_matches('0').to_string();
            if let Some(t) = sec_str.strip_suffix('.') {
                sec_str = t.to_string();
            }
        }
        time_str.push(':');
        time_str.push_str(&sec_str);
    }
    time_str
}

/// `fullLayout._extraFormat` of the default locale (`en-US`, from `en`).
const FMT_YEAR: &str = "%Y";
const FMT_MONTH: &str = "%b %Y";
const FMT_DAY_MONTH: &str = "%b %-d";
const FMT_DAY_MONTH_YEAR: &str = "%b %-d, %Y";

/// Port of lib/dates.js `formatDate` for the gregorian calendar with the
/// default locale: `fmt` is the explicit format (empty for none). The head
/// of a two-part label follows a `'\n'`.
pub fn format_date(x: f64, fmt: &str, tr: DateRound) -> String {
    let fmt = if !fmt.is_empty() {
        fmt.to_string()
    } else {
        match tr {
            DateRound::Year => FMT_YEAR.to_string(),
            DateRound::Month => FMT_MONTH.to_string(),
            DateRound::Day => format!("{FMT_DAY_MONTH}\n{FMT_YEAR}"),
            _ => {
                return format!(
                    "{}\n{}",
                    format_time(x, tr),
                    mod_date_format(FMT_DAY_MONTH_YEAR, x)
                )
            }
        }
    };
    mod_date_format(&fmt, x)
}

/// What d3-time-format writes for a directive. The default locale (`en`,
/// with `en-US` on top) and UTC: Plotkiln's shim pins the time zone to
/// UTC, so `locale.timeFormat` (local time) gives the same.
fn directive(c: char, pad: Option<&str>, d: &Fields) -> Option<String> {
    const SHORT_DAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
    const DAYS: [&str; 7] = [
        "Sunday",
        "Monday",
        "Tuesday",
        "Wednesday",
        "Thursday",
        "Friday",
        "Saturday",
    ];
    const SHORT_MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    const MONTHS: [&str; 12] = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    let p = pad.unwrap_or(if c == 'e' { " " } else { "0" });
    let n = |v: i64, w: usize| Some(d3_pad(v, p, w));
    match c {
        'a' => Some(SHORT_DAYS[d.day as usize].into()),
        'A' => Some(DAYS[d.day as usize].into()),
        'b' => Some(SHORT_MONTHS[d.month as usize].into()),
        'B' => Some(MONTHS[d.month as usize].into()),
        'd' | 'e' => n(d.date.into(), 2),
        'H' => n(d.hours.into(), 2),
        'I' => n(
            i64::from(if d.hours % 12 == 0 { 12 } else { d.hours % 12 }),
            2,
        ),
        'j' => n(i64::from(d.yday) + 1, 3),
        'L' => n(d.ms.into(), 3),
        'm' => n(i64::from(d.month) + 1, 2),
        'M' => n(d.minutes.into(), 2),
        'S' => n(d.seconds.into(), 2),
        'p' => Some(if d.hours >= 12 { "PM" } else { "AM" }.into()),
        'q' => Some((1 + d.month / 3).to_string()),
        'u' => Some((if d.day == 0 { 7 } else { d.day }).to_string()),
        'w' => Some(d.day.to_string()),
        'y' => n(d.year % 100, 2),
        'Y' => n(d.year % 10000, 4),
        '%' => Some("%".into()),
        _ => None,
    }
}

/// The d3 directives [`directive`] writes, and the ones of them a pad
/// modifier (`-`, `_`, `0`) applies to.
const DIRECTIVES: &str = "aAbBdeHIjLmMpqSuwyY%";
const PADDED: &str = "deHIjLmMSyY";

/// Whether the native route formats dates with `fmt` (a date axis
/// `tickformat`) the way plotly.js does: the d3-time-format directives
/// [`directive`] writes, with pads on the numeric ones, plus plotly.js's
/// own `%f`, `%<n>f` and `%h`. `Err` names the first directive it does not.
pub fn check_date_format(fmt: &str) -> Result<(), String> {
    let b: Vec<char> = fmt.chars().collect();
    let mut i = 0;
    while i < b.len() {
        if b[i] != '%' {
            i += 1;
            continue;
        }
        let next = b.get(i + 1).copied();
        match next {
            // `%%` next to an `f` can turn into a fraction (the `%\d?f`
            // replace runs first); refused as a whole.
            Some('%') => return Err("%%".into()),
            Some('f') | Some('h') => i += 2,
            Some(c) if c.is_ascii_digit() && b.get(i + 2) == Some(&'f') => i += 3,
            Some(c @ ('-' | '_' | '0')) => match b.get(i + 2) {
                Some(&d) if PADDED.contains(d) => i += 3,
                _ => return Err(format!("%{c}{}", b.get(i + 2).copied().unwrap_or(' '))),
            },
            Some(c) if DIRECTIVES.contains(c) => i += 2,
            Some(c) => return Err(format!("%{c}")),
            None => return Err("%".into()),
        }
    }
    Ok(())
}

/// Port of lib/dates.js `modDateFormat` for the gregorian calendar, with
/// the d3 formatter of the default locale (see [`directive`]). `fmt` must
/// pass [`check_date_format`].
pub fn mod_date_format(fmt: &str, x: f64) -> String {
    // fmt.replace(/%\d?f/g, ...)
    let b: Vec<char> = fmt.chars().collect();
    let mut s = String::new();
    let mut i = 0;
    while i < b.len() {
        if b[i] == '%' {
            let (digits, len) = match (b.get(i + 1), b.get(i + 2)) {
                (Some('f'), _) => (6, 2),
                (Some(&c), Some('f')) if c.is_ascii_digit() => {
                    let n = c.to_digit(10).unwrap_or(0);
                    (if n == 0 { 6 } else { n.min(6) }, 3)
                }
                _ => (0, 0),
            };
            if len > 0 {
                let frac = to_fixed((x / 1000.0 % 1.0) + 2.0, digits)[2..]
                    .trim_end_matches('0')
                    .to_string();
                s.push_str(if frac.is_empty() { "0" } else { &frac });
                i += len;
                continue;
            }
        }
        s.push(b[i]);
        i += 1;
    }
    let t = (x + 0.05).floor() as i64;
    let d = Fields::of(t);
    // fmt.replace(/%h/g, ...): the half of the year from `%q`
    let half = if d.month / 3 < 2 { "1" } else { "2" };
    let s = s.replace("%h", half);
    // d3-time-format newFormat
    let b: Vec<char> = s.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < b.len() {
        if b[i] == '%' {
            i += 1;
            let mut c = b.get(i).copied();
            let mut pad = None;
            if let Some(p @ ('-' | '_' | '0')) = c {
                pad = Some(match p {
                    '-' => "",
                    '_' => " ",
                    _ => "0",
                });
                i += 1;
                c = b.get(i).copied();
            }
            if let Some(c) = c {
                match directive(c, pad, &d) {
                    Some(v) => out.push_str(&v),
                    None => out.push(c),
                }
            }
            i += 1;
            continue;
        }
        out.push(b[i]);
        i += 1;
    }
    out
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

    /// plotly.js's own `lib/dates.js` on fixed inputs: see
    /// tests/data/dates/make_golden.cjs.
    #[test]
    fn golden_cases_match_plotly() {
        let g: Value =
            serde_json::from_str(include_str!("../../tests/data/dates/dates_golden.json")).unwrap();
        let f = |v: &Value| v.as_f64().unwrap();
        let mut n = 0;
        for c in g["ms2DateTime"].as_array().unwrap() {
            let got = ms_to_date_time(f(&c[0]), f(&c[1]));
            assert_eq!(got.as_deref(), c[2].as_str(), "ms2DateTime{c}");
            n += 1;
        }
        for c in g["dateTime2ms"].as_array().unwrap() {
            assert_eq!(date_time_2ms(&c[0]), DateMs::Ms(f(&c[1])), "dateTime2ms{c}");
            n += 1;
        }
        for c in g["incrementMonth"].as_array().unwrap() {
            let got = increment_month(f(&c[0]), f(&c[1]));
            assert_eq!(got, f(&c[2]), "incrementMonth{c}");
            n += 1;
        }
        for c in g["formatDate"].as_array().unwrap() {
            let tr = match &c[2] {
                Value::String(s) => match s.as_str() {
                    "y" => DateRound::Year,
                    "m" => DateRound::Month,
                    "d" => DateRound::Day,
                    "M" => DateRound::Minute,
                    _ => DateRound::Second,
                },
                v => DateRound::Digits(v.as_u64().unwrap() as u32),
            };
            let fmt = c[1].as_str().unwrap();
            if !fmt.is_empty() {
                assert_eq!(check_date_format(fmt), Ok(()), "{fmt}");
            }
            let got = format_date(f(&c[0]), fmt, tr);
            assert_eq!(got, c[3].as_str().unwrap(), "formatDate{c}");
            n += 1;
        }
        assert!(n > 4000);
    }

    #[test]
    fn date_formats_outside_the_subset_are_refused() {
        for fmt in [
            "%%", "50%", "%c", "%x", "%X", "%U", "%W", "%V", "%G", "%Q", "%s", "%Z", "%-a", "%_b",
            "%-",
        ] {
            assert!(check_date_format(fmt).is_err(), "{fmt}");
        }
        for fmt in ["%Y", "plain", "%-d %b", "%3f", "%h"] {
            assert_eq!(check_date_format(fmt), Ok(()), "{fmt}");
        }
    }

    #[test]
    fn round_trip_and_tick0() {
        assert_eq!(ms_to_date_time(date_tick0(0), 0.0).unwrap(), "2000-01-01");
        assert_eq!(ms_to_date_time(date_tick0(1), 0.0).unwrap(), "2000-01-02");
        assert_eq!(ms_to_date_time(date_tick0(2), 0.0).unwrap(), "2000-01-03");
        assert_eq!(round_trip(1704435009404.4), Some(1704435009404.4));
        assert_eq!(round_trip(max_ms() + 1.0), None);
        assert_eq!(Fields::of(0).day, 4);
    }
}

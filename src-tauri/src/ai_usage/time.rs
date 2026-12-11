use serde_json::Value;

const DAY_MS: i64 = 86_400_000;

pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as i64)
        .unwrap_or(0)
}

/// Parses `YYYY-MM-DD`, `YYYY-MM-DDTHH:MM[:SS[.fff]]` with an optional `Z` or `±HH:MM`.
/// A time without a zone is read as UTC.
pub fn parse_iso(text: &str) -> Option<i64> {
    let text = text.trim();
    let bytes = text.as_bytes();
    if bytes.len() < 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return None;
    }
    let year: i64 = text.get(0..4)?.parse().ok()?;
    let month: u32 = text.get(5..7)?.parse().ok()?;
    let day: u32 = text.get(8..10)?.parse().ok()?;
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let mut ms = days_from_civil(year, month, day) * DAY_MS;
    if bytes.len() == 10 {
        return Some(ms);
    }
    if bytes[10] != b'T' && bytes[10] != b' ' {
        return None;
    }
    let rest = &text[11..];
    let hour: i64 = rest.get(0..2)?.parse().ok()?;
    let minute: i64 = rest.get(3..5)?.parse().ok()?;
    ms += hour * 3_600_000 + minute * 60_000;
    let mut tail = rest.get(5..)?;
    if let Some(after) = tail.strip_prefix(':') {
        let seconds: i64 = after.get(0..2)?.parse().ok()?;
        ms += seconds * 1000;
        tail = after.get(2..)?;
        if let Some(fraction) = tail.strip_prefix('.') {
            let digits: String = fraction.chars().take_while(char::is_ascii_digit).collect();
            let mut millis = String::from(&digits[..digits.len().min(3)]);
            while millis.len() < 3 {
                millis.push('0');
            }
            ms += millis.parse::<i64>().unwrap_or(0);
            tail = &fraction[digits.len()..];
        }
    }
    match tail.chars().next() {
        None | Some('Z') | Some('z') => Some(ms),
        Some(sign @ ('+' | '-')) => {
            let zone = tail[1..].replace(':', "");
            let hours: i64 = zone.get(0..2)?.parse().ok()?;
            let minutes: i64 = zone
                .get(2..4)
                .and_then(|part| part.parse().ok())
                .unwrap_or(0);
            let offset = hours * 3_600_000 + minutes * 60_000;
            Some(if sign == '+' {
                ms - offset
            } else {
                ms + offset
            })
        }
        _ => None,
    }
}

/// Reads a timestamp that may be an ISO string, Unix seconds, or Unix milliseconds.
pub fn value_ms(value: &Value) -> Option<i64> {
    match value {
        Value::String(text) => {
            parse_iso(text).or_else(|| text.trim().parse::<f64>().ok().and_then(number_ms))
        }
        Value::Number(number) => number.as_f64().and_then(number_ms),
        _ => None,
    }
}

fn number_ms(number: f64) -> Option<i64> {
    if !number.is_finite() || number <= 0.0 {
        return None;
    }
    Some(if number > 100_000_000_000.0 {
        number as i64
    } else {
        (number * 1000.0) as i64
    })
}

/// Days since 1970-01-01 for a proleptic Gregorian date.
pub fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = if year >= 0 { year } else { year - 399 } / 400;
    let year_of_era = year - era * 400;
    let month = month as i64;
    let day_of_year =
        (153 * (if month > 2 { month - 3 } else { month + 9 }) + 2) / 5 + day as i64 - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

pub fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let day_of_era = z - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let mp = (5 * day_of_year + 2) / 153;
    let day = (day_of_year - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let year = year_of_era + era * 400 + if month <= 2 { 1 } else { 0 };
    (year, month, day)
}

/// The local day number for a timestamp, given the UTC offset in minutes (east positive).
pub fn local_day(ms: i64, offset_minutes: i32) -> i64 {
    (ms + offset_minutes as i64 * 60_000).div_euclid(DAY_MS)
}

pub fn day_label(day: i64) -> String {
    let (year, month, date) = civil_from_days(day);
    format!("{year:04}-{month:02}-{date:02}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn iso_timestamps_parse_with_zones_and_fractions() {
        assert_eq!(parse_iso("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(parse_iso("1970-01-02"), Some(DAY_MS));
        assert_eq!(
            parse_iso("2026-12-10T06:54:05.023Z"),
            Some(1_796_885_645_023)
        );
        assert_eq!(
            parse_iso("2026-12-10T06:54:05.023456Z"),
            Some(1_796_885_645_023)
        );
        assert_eq!(
            parse_iso("2026-12-10T08:54:05+02:00"),
            Some(1_796_885_645_000)
        );
        assert_eq!(parse_iso("2026-12-10 06:54"), Some(1_796_885_640_000));
        assert_eq!(parse_iso("not a date"), None);
    }

    #[test]
    fn numbers_are_seconds_or_milliseconds() {
        assert_eq!(
            value_ms(&serde_json::json!(1_796_893_477)),
            Some(1_796_893_477_000)
        );
        assert_eq!(
            value_ms(&serde_json::json!(1_796_893_477_123i64)),
            Some(1_796_893_477_123)
        );
        assert_eq!(
            value_ms(&serde_json::json!("1796893477123")),
            Some(1_796_893_477_123)
        );
    }

    #[test]
    fn civil_dates_round_trip() {
        for day in [-1000, 0, 365, 20_432, 30_000] {
            let (year, month, date) = civil_from_days(day);
            assert_eq!(days_from_civil(year, month, date), day);
        }
        assert_eq!(
            day_label(local_day(parse_iso("2026-12-10T03:00:00Z").unwrap(), -420)),
            "2026-12-09"
        );
    }
}

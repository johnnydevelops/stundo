//! Serde helpers for the many date/time encodings WebUntis uses:
//! * `20261130` (int or string): Untis date
//! * `815` / `1430` (int): Untis time, `HHMM`
//! * `"2026-11-30"`, `"2026-11-30T08:15"`, `"2026-11-30T08:15:00"`, `"…Z"`: ISO-ish

use chrono::{NaiveDate, NaiveDateTime, NaiveTime};
use serde::{Deserialize, Deserializer, Serializer, de::Error};
use serde_json::Value;

fn as_digits(v: &Value) -> Option<i64> {
    match v {
        Value::Number(n) => n.as_i64(),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
}

pub fn parse_untis_date(n: i64) -> Option<NaiveDate> {
    NaiveDate::from_ymd_opt(
        (n / 10000) as i32,
        ((n / 100) % 100) as u32,
        (n % 100) as u32,
    )
}

pub fn parse_untis_time(n: i64) -> Option<NaiveTime> {
    NaiveTime::from_hms_opt((n / 100) as u32, (n % 100) as u32, 0)
}

pub fn to_untis_date(d: NaiveDate) -> i64 {
    use chrono::Datelike;
    d.year() as i64 * 10000 + d.month() as i64 * 100 + d.day() as i64
}

pub fn to_untis_time(t: NaiveTime) -> i64 {
    use chrono::Timelike;
    t.hour() as i64 * 100 + t.minute() as i64
}

pub fn parse_iso_datetime(s: &str) -> Option<NaiveDateTime> {
    let s = s.trim().trim_end_matches('Z');
    let s = s.split('+').next().unwrap_or(s);
    for fmt in [
        "%Y-%m-%dT%H:%M:%S%.f",
        "%Y-%m-%dT%H:%M:%S",
        "%Y-%m-%dT%H:%M",
        "%Y-%m-%d %H:%M:%S",
    ] {
        if let Ok(dt) = NaiveDateTime::parse_from_str(s, fmt) {
            return Some(dt);
        }
    }
    NaiveDate::parse_from_str(s, "%Y-%m-%d")
        .ok()
        .map(|d| d.and_time(NaiveTime::MIN))
}

fn value_to_date(v: &Value) -> Option<NaiveDate> {
    if let Value::String(s) = v
        && s.contains('-')
    {
        return parse_iso_datetime(s).map(|dt| dt.date());
    }
    as_digits(v).and_then(parse_untis_date)
}

fn value_to_datetime(v: &Value) -> Option<NaiveDateTime> {
    match v {
        Value::String(s) if s.contains('-') => parse_iso_datetime(s),
        // Epoch millis (e.g. `lastUpdate`).
        Value::Number(n) if n.as_i64().is_some_and(|x| x > 100_000_000_000) => {
            chrono::DateTime::from_timestamp_millis(n.as_i64()?).map(|d| d.naive_utc())
        }
        _ => value_to_date(v).map(|d| d.and_time(NaiveTime::MIN)),
    }
}

/// Treats `null` like a missing field: Untis sends `null` for empty strings and lists.
pub fn null_default<'de, D, T>(d: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Default + Deserialize<'de>,
{
    Ok(Option::<T>::deserialize(d)?.unwrap_or_default())
}

/// An id that may arrive as a number, a numeric string or `null`; anything else
/// (e.g. a UUID string) becomes 0.
pub fn flex_i64<'de, D: Deserializer<'de>>(d: D) -> Result<i64, D::Error> {
    Ok(as_digits(&Value::deserialize(d)?).unwrap_or_default())
}

/// `20261130` as an integer, serialized back the same way.
pub mod untis_date {
    use super::*;
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<NaiveDate, D::Error> {
        let v = Value::deserialize(d)?;
        value_to_date(&v).ok_or_else(|| D::Error::custom(format!("bad date {v}")))
    }
    pub fn serialize<S: Serializer>(d: &NaiveDate, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_i64(to_untis_date(*d))
    }
}

pub mod opt_untis_date {
    use super::*;
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<NaiveDate>, D::Error> {
        Ok(value_to_date(&Value::deserialize(d)?))
    }
    pub fn serialize<S: Serializer>(d: &Option<NaiveDate>, s: S) -> Result<S::Ok, S::Error> {
        match d {
            Some(d) => s.serialize_i64(to_untis_date(*d)),
            None => s.serialize_none(),
        }
    }
}

/// `1430` → 14:30.
pub mod untis_time {
    use super::*;
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<NaiveTime, D::Error> {
        let v = Value::deserialize(d)?;
        as_digits(&v)
            .and_then(parse_untis_time)
            .ok_or_else(|| D::Error::custom(format!("bad time {v}")))
    }
    pub fn serialize<S: Serializer>(t: &NaiveTime, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_i64(to_untis_time(*t))
    }
}

pub mod opt_untis_time {
    use super::*;
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<NaiveTime>, D::Error> {
        Ok(as_digits(&Value::deserialize(d)?).and_then(parse_untis_time))
    }
    pub fn serialize<S: Serializer>(t: &Option<NaiveTime>, s: S) -> Result<S::Ok, S::Error> {
        match t {
            Some(t) => s.serialize_i64(to_untis_time(*t)),
            None => s.serialize_none(),
        }
    }
}

/// ISO date (`"2026-11-30"`) or Untis int; serialized as ISO.
pub mod flex_date {
    use super::*;
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<NaiveDate, D::Error> {
        let v = Value::deserialize(d)?;
        value_to_date(&v).ok_or_else(|| D::Error::custom(format!("bad date {v}")))
    }
    pub fn serialize<S: Serializer>(d: &NaiveDate, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&d.format("%Y-%m-%d").to_string())
    }
}

/// ISO date-time with or without seconds; serialized as `YYYY-MM-DDTHH:MM:SS`.
pub mod flex_datetime {
    use super::*;
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<NaiveDateTime, D::Error> {
        let v = Value::deserialize(d)?;
        value_to_datetime(&v).ok_or_else(|| D::Error::custom(format!("bad datetime {v}")))
    }
    pub fn serialize<S: Serializer>(d: &NaiveDateTime, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&d.format("%Y-%m-%dT%H:%M:%S").to_string())
    }
}

pub mod opt_flex_datetime {
    use super::*;
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<NaiveDateTime>, D::Error> {
        Ok(value_to_datetime(&Value::deserialize(d)?))
    }
    pub fn serialize<S: Serializer>(d: &Option<NaiveDateTime>, s: S) -> Result<S::Ok, S::Error> {
        match d {
            Some(d) => s.serialize_str(&d.format("%Y-%m-%dT%H:%M:%S").to_string()),
            None => s.serialize_none(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_all_formats() {
        assert_eq!(
            parse_untis_date(20261130),
            NaiveDate::from_ymd_opt(2026, 11, 30)
        );
        assert_eq!(parse_untis_time(815), NaiveTime::from_hms_opt(8, 15, 0));
        let a = parse_iso_datetime("2026-11-30T08:15").unwrap();
        let b = parse_iso_datetime("2026-11-30T08:15:00").unwrap();
        let c = parse_iso_datetime("2026-11-30T08:15:00Z").unwrap();
        assert_eq!(a, b);
        assert_eq!(b, c);
        assert_eq!(
            value_to_date(&Value::from("20261130")),
            parse_untis_date(20261130)
        );
    }

    #[test]
    fn flex_ids() {
        let id = |v: Value| flex_i64(v).unwrap();
        assert_eq!(id(Value::from(42)), 42);
        assert_eq!(id(Value::from("42")), 42);
        assert_eq!(id(Value::Null), 0);
        assert_eq!(id(Value::from("3f2c-uuid")), 0);
    }
}

//! 时间戳与多时区日期互转工具（纯本地计算）。

use chrono::{DateTime, FixedOffset, Local, NaiveDateTime, TimeZone, Utc};
use serde::{Deserialize, Serialize};
use wa_core::{AppError, AppResult};

/// 时间戳输入单位提示。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum TimestampUnit {
    /// 自动识别秒/毫秒/微秒或日期字符串。
    #[default]
    Auto,
    /// Unix 秒。
    Seconds,
    /// Unix 毫秒。
    Milliseconds,
    /// Unix 微秒。
    Microseconds,
}

/// 时间戳转换结果。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TimestampResult {
    /// 解析出的 Unix 秒时间戳。
    pub unix_seconds: i64,
    /// 解析出的 Unix 毫秒时间戳。
    pub unix_millis: i64,
    /// 解析出的 Unix 微秒时间戳。
    pub unix_micros: i64,
    /// UTC ISO-8601 / RFC 3339 格式。
    pub utc_iso: String,
    /// 本机当前时区格式化字符串。
    pub local_formatted: String,
    /// 目标时区格式化字符串。
    pub target_formatted: String,
    /// 目标时区名称/偏移。
    pub target_timezone: String,
    /// 相对当前时间的中文可读描述。
    pub relative: String,
}

/// 将时间戳或日期字符串转换为多单位与多时区结果。
pub fn convert_timestamp(
    input: &str,
    timezone: Option<&str>,
    unit: TimestampUnit,
) -> AppResult<TimestampResult> {
    let tz_label = timezone
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Asia/Shanghai");
    let target_offset = parse_timezone_offset(tz_label)?;

    let trimmed = input.trim();
    let dt_utc: DateTime<Utc> = if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("now") {
        Utc::now()
    } else if let Ok(num) = trimmed.parse::<i64>() {
        parse_numeric_timestamp(num, unit)?
    } else {
        parse_datetime_string(trimmed, target_offset)?
    };

    let dt_local = dt_utc.with_timezone(&Local);
    let dt_target = dt_utc.with_timezone(&target_offset);

    Ok(TimestampResult {
        unix_seconds: dt_utc.timestamp(),
        unix_millis: dt_utc.timestamp_millis(),
        unix_micros: dt_utc.timestamp_micros(),
        utc_iso: dt_utc.to_rfc3339(),
        local_formatted: dt_local.format("%Y-%m-%d %H:%M:%S%.3f %:z").to_string(),
        target_formatted: dt_target.format("%Y-%m-%d %H:%M:%S%.3f %:z").to_string(),
        target_timezone: tz_label.to_string(),
        relative: format_relative_zh(dt_utc, Utc::now()),
    })
}

fn parse_numeric_timestamp(num: i64, unit: TimestampUnit) -> AppResult<DateTime<Utc>> {
    let effective_unit = match unit {
        TimestampUnit::Auto => {
            let abs = num.unsigned_abs();
            if abs >= 100_000_000_000_000 {
                TimestampUnit::Microseconds
            } else if abs >= 100_000_000_000 {
                TimestampUnit::Milliseconds
            } else {
                TimestampUnit::Seconds
            }
        }
        other => other,
    };

    let opt = match effective_unit {
        TimestampUnit::Seconds | TimestampUnit::Auto => DateTime::from_timestamp(num, 0),
        TimestampUnit::Milliseconds => DateTime::from_timestamp_millis(num),
        TimestampUnit::Microseconds => DateTime::from_timestamp_micros(num),
    };

    opt.ok_or_else(|| AppError::validation("时间戳数值超出有效日期范围"))
}

fn parse_datetime_string(raw: &str, default_tz: FixedOffset) -> AppResult<DateTime<Utc>> {
    if let Ok(dt) = DateTime::parse_from_rfc3339(raw) {
        return Ok(dt.with_timezone(&Utc));
    }
    if let Ok(dt) = DateTime::parse_from_rfc2822(raw) {
        return Ok(dt.with_timezone(&Utc));
    }

    const NAIVE_FORMATS: &[&str] = &[
        "%Y-%m-%d %H:%M:%S%.f",
        "%Y-%m-%d %H:%M:%S",
        "%Y-%m-%dT%H:%M:%S%.f",
        "%Y-%m-%dT%H:%M:%S",
        "%Y/%m/%d %H:%M:%S",
        "%Y-%m-%d",
    ];
    for fmt in NAIVE_FORMATS {
        if let Ok(naive) = NaiveDateTime::parse_from_str(raw, fmt) {
            if let Some(dt) = default_tz.from_local_datetime(&naive).single() {
                return Ok(dt.with_timezone(&Utc));
            }
        }
    }
    if let Ok(date) = chrono::NaiveDate::parse_from_str(raw, "%Y-%m-%d") {
        if let Some(naive) = date.and_hms_opt(0, 0, 0) {
            if let Some(dt) = default_tz.from_local_datetime(&naive).single() {
                return Ok(dt.with_timezone(&Utc));
            }
        }
    }

    Err(AppError::validation(
        "无法解析时间格式，请输入 Unix 时间戳、ISO-8601 或 YYYY-MM-DD HH:MM:SS",
    ))
}

fn parse_timezone_offset(label: &str) -> AppResult<FixedOffset> {
    let preset_secs: Option<i32> = match label {
        "UTC" | "GMT" | "Z" => Some(0),
        "Asia/Shanghai" | "Asia/Hong_Kong" | "Asia/Singapore" | "CST" => Some(8 * 3600),
        "Asia/Tokyo" | "JST" => Some(9 * 3600),
        "Europe/London" => Some(0),
        "Europe/Berlin" | "Europe/Paris" => Some(3600),
        "America/New_York" | "EST" => Some(-5 * 3600),
        "America/Los_Angeles" | "PST" => Some(-8 * 3600),
        _ => None,
    };

    if let Some(secs) = preset_secs {
        return FixedOffset::east_opt(secs).ok_or_else(|| AppError::validation("内置时区偏移非法"));
    }

    // 支持自定义 `+08:00` / `-05:30` / `+0800`
    let bytes = label.as_bytes();
    if bytes.len() >= 5 && (bytes[0] == b'+' || bytes[0] == b'-') {
        let sign = if bytes[0] == b'-' { -1 } else { 1 };
        let rest = &label[1..];
        let (h_str, m_str) = if let Some((h, m)) = rest.split_once(':') {
            (h, m)
        } else if rest.len() == 4 {
            (&rest[..2], &rest[2..])
        } else {
            return Err(AppError::validation(format!("无法识别时区格式：{label}")));
        };
        let hours: i32 = h_str
            .parse()
            .map_err(|_| AppError::validation(format!("非法时区小时：{label}")))?;
        let mins: i32 = m_str
            .parse()
            .map_err(|_| AppError::validation(format!("非法时区分钟：{label}")))?;
        if hours <= 14 && mins < 60 {
            if let Some(off) = FixedOffset::east_opt(sign * (hours * 3600 + mins * 60)) {
                return Ok(off);
            }
        }
    }

    Err(AppError::validation(format!(
        "不支持的时区标识：{label}（支持常见城市名或 +08:00 偏移格式）"
    )))
}

fn format_relative_zh(target: DateTime<Utc>, now: DateTime<Utc>) -> String {
    let diff = now.signed_duration_since(target);
    let secs = diff.num_seconds();
    let abs = secs.unsigned_abs();
    let suffix = if secs >= 0 { "前" } else { "后" };

    if abs < 5 {
        "刚刚".to_string()
    } else if abs < 60 {
        format!("{abs} 秒{suffix}")
    } else if abs < 3600 {
        format!("{} 分钟{suffix}", abs / 60)
    } else if abs < 86_400 {
        format!("{} 小时{suffix}", abs / 3600)
    } else {
        format!("{} 天{suffix}", abs / 86_400)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_timestamp_auto_detect_and_iso_parse() -> Result<(), Box<dyn std::error::Error>> {
        let r = convert_timestamp("1700000000", Some("Asia/Shanghai"), TimestampUnit::Auto)?;
        assert_eq!(r.unix_seconds, 1_700_000_000);
        assert_eq!(r.unix_millis, 1_700_000_000_000);
        assert!(r.target_formatted.starts_with("2023-11-15 06:13:20"));

        let r2 = convert_timestamp("2026-12-27 21:00:00", Some("+08:00"), TimestampUnit::Auto)?;
        assert!(r2.utc_iso.starts_with("2026-12-27T13:00:00"));
        Ok(())
    }
}

use argon2::{
    password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString},
    Argon2,
};
use axum::http::{header, HeaderMap};
use chrono::{
    DateTime, Datelike, Duration, NaiveDate, NaiveDateTime, SecondsFormat, Timelike, Utc,
};
use qrcode::{render::svg, QrCode};
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;
use uuid::Uuid;

use crate::{
    error::AppError,
    models::{Event, Rsvp},
};

const SLUG_ALPHABET: &[u8; 32] = b"0123456789abcdefghjkmnpqrstvwxyz";
const MAX_SLOT_LINES: usize = 50;
const MAX_ITEM_LINES: usize = 100;

pub fn generate_slug() -> String {
    let bytes = *Uuid::new_v4().as_bytes();
    let mut out = String::with_capacity(10);
    for b in bytes.iter().take(10) {
        out.push(SLUG_ALPHABET[(b & 31) as usize] as char);
    }
    out
}

pub fn generate_token() -> String {
    format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple())
}

pub fn generate_host_token() -> String {
    format!("gh_{}", generate_token())
}

pub fn hash_token(token: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(token.as_bytes());
    hex::encode(hasher.finalize())
}

pub fn verify_token(token: &str, expected_hash: &str) -> bool {
    let computed = hash_token(token);
    computed.as_bytes().ct_eq(expected_hash.as_bytes()).into()
}

pub fn hash_passcode(passcode: &str) -> Result<String, AppError> {
    let salt_bytes = *Uuid::new_v4().as_bytes();
    let salt = SaltString::encode_b64(&salt_bytes)
        .map_err(|e| AppError::Internal(format!("salt encoding failed: {e}")))?;
    let hash = Argon2::default()
        .hash_password(passcode.as_bytes(), &salt)
        .map_err(|e| AppError::Internal(format!("passcode hashing failed: {e}")))?
        .to_string();
    Ok(hash)
}

pub fn verify_passcode(passcode: &str, hash: &str) -> bool {
    let Ok(parsed) = PasswordHash::new(hash) else {
        return false;
    };
    Argon2::default()
        .verify_password(passcode.as_bytes(), &parsed)
        .is_ok()
}

pub fn sanitize_url(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if trimmed.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return String::new();
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("https://") || lower.starts_with("http://") {
        trimmed.chars().take(2048).collect()
    } else {
        String::new()
    }
}

pub fn sanitize_theme(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "terracotta" => "terracotta".to_string(),
        "forest" => "forest".to_string(),
        "cobalt" => "cobalt".to_string(),
        "plum" => "plum".to_string(),
        _ => "terracotta".to_string(),
    }
}

pub fn sanitize_text(raw: &str, max_len: usize) -> String {
    let normalized = raw.replace("\r\n", "\n").replace('\r', "\n");
    let cleaned: String = normalized
        .chars()
        .filter(|&c| c == '\n' || c == '\t' || !c.is_control())
        .collect();
    cleaned.trim().chars().take(max_len).collect()
}

pub fn now_iso() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true)
}

fn parse_naive_dt(raw: &str) -> Option<(NaiveDateTime, bool)> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }

    if let Ok(dt) = DateTime::parse_from_rfc3339(trimmed) {
        return Some((dt.naive_local(), true));
    }

    for fmt in [
        "%Y-%m-%dT%H:%M:%S",
        "%Y-%m-%dT%H:%M",
        "%Y-%m-%d %H:%M:%S",
        "%Y-%m-%d %H:%M",
    ] {
        if let Ok(dt) = NaiveDateTime::parse_from_str(trimmed, fmt) {
            return Some((dt, true));
        }
    }

    if let Ok(date) = NaiveDate::parse_from_str(trimmed, "%Y-%m-%d") {
        if let Some(dt) = date.and_hms_opt(0, 0, 0) {
            return Some((dt, false));
        }
    }

    None
}

fn parse_utc_dt(raw: &str, date_only_end_of_day: bool) -> Option<DateTime<Utc>> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }

    if let Ok(dt) = DateTime::parse_from_rfc3339(trimmed) {
        return Some(dt.with_timezone(&Utc));
    }

    for fmt in [
        "%Y-%m-%dT%H:%M:%S",
        "%Y-%m-%dT%H:%M",
        "%Y-%m-%d %H:%M:%S",
        "%Y-%m-%d %H:%M",
    ] {
        if let Ok(dt) = NaiveDateTime::parse_from_str(trimmed, fmt) {
            return Some(DateTime::<Utc>::from_naive_utc_and_offset(dt, Utc));
        }
    }

    if let Ok(date) = NaiveDate::parse_from_str(trimmed, "%Y-%m-%d") {
        let time = if date_only_end_of_day {
            (23, 59, 59)
        } else {
            (0, 0, 0)
        };
        if let Some(dt) = date.and_hms_opt(time.0, time.1, time.2) {
            return Some(DateTime::<Utc>::from_naive_utc_and_offset(dt, Utc));
        }
    }

    None
}

fn format_weekday_short(weekday: chrono::Weekday) -> &'static str {
    match weekday {
        chrono::Weekday::Mon => "Mon",
        chrono::Weekday::Tue => "Tue",
        chrono::Weekday::Wed => "Wed",
        chrono::Weekday::Thu => "Thu",
        chrono::Weekday::Fri => "Fri",
        chrono::Weekday::Sat => "Sat",
        chrono::Weekday::Sun => "Sun",
    }
}

fn format_month_short(month: u32) -> &'static str {
    match month {
        1 => "Jan",
        2 => "Feb",
        3 => "Mar",
        4 => "Apr",
        5 => "May",
        6 => "Jun",
        7 => "Jul",
        8 => "Aug",
        9 => "Sep",
        10 => "Oct",
        11 => "Nov",
        12 => "Dec",
        _ => "",
    }
}

pub fn format_display_dt(raw: &str) -> String {
    let trimmed = raw.trim();
    let Some((dt, has_time)) = parse_naive_dt(trimmed) else {
        return trimmed.to_string();
    };

    let date_part = format!(
        "{}, {} {}, {}",
        format_weekday_short(dt.weekday()),
        format_month_short(dt.month()),
        dt.day(),
        dt.year()
    );

    if !has_time {
        return date_part;
    }

    let hour = dt.hour();
    let (h12, ampm) = match hour {
        0 => (12, "AM"),
        1..=11 => (hour, "AM"),
        12 => (12, "PM"),
        _ => (hour - 12, "PM"),
    };

    format!("{date_part} · {h12}:{:02} {ampm}", dt.minute())
}

pub fn is_deadline_passed(deadline: Option<&str>) -> bool {
    let Some(raw) = deadline else {
        return false;
    };
    let Some(dt) = parse_utc_dt(raw, true) else {
        return false;
    };
    Utc::now() > dt
}

pub fn parse_slot_lines(raw: &str) -> Vec<(String, Option<String>, String)> {
    let mut results = Vec::new();

    for line in raw.lines() {
        if results.len() >= MAX_SLOT_LINES {
            break;
        }
        let line = line.trim();
        if line.is_empty() {
            continue;
        }

        let parts: Vec<&str> = line.split('|').map(str::trim).collect();
        match parts.as_slice() {
            [first] => {
                if let Some((start_str, end_opt)) = split_date_range(first) {
                    let start = sanitize_text(&start_str, 64);
                    let end = end_opt
                        .map(|e| sanitize_text(&e, 64))
                        .filter(|e| !e.is_empty());
                    if !start.is_empty() {
                        results.push((start, end, String::new()));
                    }
                }
            }
            [first, second] => {
                let start = sanitize_text(first, 64);
                if start.is_empty() {
                    continue;
                }
                if parse_naive_dt(second).is_some() {
                    let end = sanitize_text(second, 64);
                    results.push((start, Some(end), String::new()));
                } else {
                    let label = sanitize_text(second, 120);
                    results.push((start, None, label));
                }
            }
            [first, second, rest @ ..] => {
                let start = sanitize_text(first, 64);
                if start.is_empty() {
                    continue;
                }
                let end = if second.is_empty() {
                    None
                } else {
                    let e = sanitize_text(second, 64);
                    if e.is_empty() {
                        None
                    } else {
                        Some(e)
                    }
                };
                let label = sanitize_text(&rest.join(" | "), 120);
                results.push((start, end, label));
            }
            [] => {}
        }
    }

    results
}

fn split_date_range(input: &str) -> Option<(String, Option<String>)> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return None;
    }

    if let Some((left, right)) = trimmed.split_once(" - ") {
        let start = left.trim();
        let end = right.trim();
        if !start.is_empty() {
            return Some((
                start.to_string(),
                if end.is_empty() {
                    None
                } else {
                    Some(end.to_string())
                },
            ));
        }
    }

    Some((trimmed.to_string(), None))
}

pub fn parse_item_lines(raw: &str) -> Vec<(String, i64)> {
    let mut results = Vec::new();

    for line in raw.lines() {
        if results.len() >= MAX_ITEM_LINES {
            break;
        }
        let line = line.trim();
        if line.is_empty() {
            continue;
        }

        let (name_raw, qty) = if let Some((name, qty_part)) = line.split_once('|') {
            let parsed_qty = qty_part.trim().parse::<i64>().unwrap_or(1);
            (name.trim(), parsed_qty)
        } else if let Some((qty_part, name)) = parse_leading_qty(line) {
            (name, qty_part)
        } else if let Some((name, qty_part)) = parse_trailing_paren_qty(line) {
            (name, qty_part)
        } else {
            (line, 1)
        };

        let name = sanitize_text(name_raw, 120);
        if name.is_empty() {
            continue;
        }
        results.push((name, qty.clamp(1, 999)));
    }

    results
}

fn parse_leading_qty(line: &str) -> Option<(i64, &str)> {
    let sep_idx = line.find(['x', 'X', '×'])?;
    let qty_str = line[..sep_idx].trim();
    if qty_str.is_empty() || !qty_str.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let sep_len = line[sep_idx..].chars().next()?.len_utf8();
    let rest = line[sep_idx + sep_len..].trim();
    if rest.is_empty() {
        return None;
    }
    let qty = qty_str.parse::<i64>().ok()?;
    Some((qty, rest))
}

fn parse_trailing_paren_qty(line: &str) -> Option<(&str, i64)> {
    let trimmed = line.trim_end();
    if !trimmed.ends_with(')') {
        return None;
    }
    let open = trimmed.rfind('(')?;
    let inside = trimmed[open + 1..trimmed.len() - 1].trim();
    if inside.is_empty() || !inside.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let name = trimmed[..open].trim();
    if name.is_empty() {
        return None;
    }
    let qty = inside.parse::<i64>().ok()?;
    Some((name, qty))
}

fn escape_ics_text(input: &str) -> String {
    input
        .replace('\\', "\\\\")
        .replace(';', "\\;")
        .replace(',', "\\,")
        .replace("\r\n", "\\n")
        .replace(['\n', '\r'], "\\n")
}

pub fn build_ics(event: &Event, base_url: &str) -> String {
    let base = base_url.trim_end_matches('/');
    let event_url = format!("{base}/e/{}", event.slug);
    let now_stamp = Utc::now().format("%Y%m%dT%H%M%SZ").to_string();

    let mut lines = vec![
        "BEGIN:VCALENDAR".to_string(),
        "VERSION:2.0".to_string(),
        "PRODID:-//Gather//Event RSVP//EN".to_string(),
        "CALSCALE:GREGORIAN".to_string(),
        "METHOD:PUBLISH".to_string(),
        "BEGIN:VEVENT".to_string(),
        format!("UID:{}@gather", event.slug),
        format!("DTSTAMP:{now_stamp}"),
        format!("SUMMARY:{}", escape_ics_text(&event.title)),
    ];

    if let Some(raw_start) = event.starts_at.as_deref() {
        if let Some((start_naive, has_time)) = parse_naive_dt(raw_start) {
            if has_time {
                if let Some(start_utc) = parse_utc_dt(raw_start, false) {
                    let end_utc = event
                        .ends_at
                        .as_deref()
                        .and_then(|e| parse_utc_dt(e, false))
                        .filter(|&e| e > start_utc)
                        .unwrap_or_else(|| start_utc + Duration::hours(2));
                    lines.push(format!("DTSTART:{}", start_utc.format("%Y%m%dT%H%M%SZ")));
                    lines.push(format!("DTEND:{}", end_utc.format("%Y%m%dT%H%M%SZ")));
                } else {
                    lines.push(format!("DTSTART:{}", start_naive.format("%Y%m%dT%H%M%S")));
                }
            } else {
                let start_date = start_naive.date();
                let end_date = event
                    .ends_at
                    .as_deref()
                    .and_then(|e| parse_naive_dt(e).map(|(d, _)| d.date()))
                    .filter(|&d| d > start_date)
                    .unwrap_or_else(|| start_date + Duration::days(1));
                lines.push(format!(
                    "DTSTART;VALUE=DATE:{}",
                    start_date.format("%Y%m%d")
                ));
                lines.push(format!("DTEND;VALUE=DATE:{}", end_date.format("%Y%m%d")));
            }
        }
    }

    let mut desc_parts = Vec::new();
    if !event.description.trim().is_empty() {
        desc_parts.push(event.description.trim().to_string());
    }
    desc_parts.push(format!("Event page: {event_url}"));
    lines.push(format!(
        "DESCRIPTION:{}",
        escape_ics_text(&desc_parts.join("\n\n"))
    ));

    if !event.location.trim().is_empty() {
        lines.push(format!(
            "LOCATION:{}",
            escape_ics_text(event.location.trim())
        ));
    }

    lines.push(format!("URL:{}", escape_ics_text(&event_url)));
    lines.push("END:VEVENT".to_string());
    lines.push("END:VCALENDAR".to_string());

    let mut out = lines.join("\r\n");
    out.push_str("\r\n");
    out
}

fn escape_csv_cell(value: &str) -> String {
    let safe = if let Some(first) = value.chars().next() {
        if matches!(first, '=' | '+' | '-' | '@' | '\t' | '\r') {
            format!("'{value}")
        } else {
            value.to_string()
        }
    } else {
        String::new()
    };

    if safe.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", safe.replace('"', "\"\""))
    } else {
        safe
    }
}

pub fn build_csv(rsvps: &[Rsvp]) -> String {
    let mut out = String::from("Name,Status,Guests,Note,Updated At\r\n");
    for r in rsvps {
        let row = [
            escape_csv_cell(&r.name),
            escape_csv_cell(&r.status),
            r.guest_count.to_string(),
            escape_csv_cell(&r.note),
            escape_csv_cell(&r.updated_at),
        ]
        .join(",");
        out.push_str(&row);
        out.push_str("\r\n");
    }
    out
}

pub fn build_qr_svg(url: &str) -> Result<String, AppError> {
    let code = QrCode::new(url.as_bytes())
        .map_err(|e| AppError::Internal(format!("QR generation failed: {e}")))?;
    let image = code
        .render::<svg::Color>()
        .min_dimensions(200, 200)
        .dark_color(svg::Color("#1f1d1a"))
        .light_color(svg::Color("#ffffff"))
        .build();
    Ok(image)
}

pub fn parse_cookie(headers: &HeaderMap, name: &str) -> Option<String> {
    for value in headers.get_all(header::COOKIE) {
        let Ok(cookie_str) = value.to_str() else {
            continue;
        };
        for pair in cookie_str.split(';') {
            let pair = pair.trim();
            if let Some((k, v)) = pair.split_once('=') {
                if k.trim() == name {
                    return Some(v.trim().to_string());
                }
            }
        }
    }
    None
}

pub fn build_cookie(
    name: &str,
    value: &str,
    path: &str,
    max_age_secs: i64,
    secure: bool,
) -> String {
    let mut cookie =
        format!("{name}={value}; Path={path}; Max-Age={max_age_secs}; HttpOnly; SameSite=Lax");
    if secure {
        cookie.push_str("; Secure");
    }
    cookie
}

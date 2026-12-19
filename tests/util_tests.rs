use std::collections::HashSet;

use axum::http::{header, HeaderMap, HeaderValue};
use gather::{
    models::{Event, Rsvp},
    util::{
        build_cookie, build_csv, build_ics, build_qr_svg, format_display_dt, generate_host_token,
        generate_slug, generate_token, hash_passcode, hash_token, is_deadline_passed, now_iso,
        parse_cookie, parse_item_lines, parse_slot_lines, sanitize_text, sanitize_theme,
        sanitize_url, verify_passcode, verify_token,
    },
};

fn sample_event(starts_at: Option<&str>, ends_at: Option<&str>) -> Event {
    Event {
        id: 1,
        slug: "abc1234567".to_string(),
        host_token_hash: "hash".to_string(),
        title: "Autumn Dinner, Potluck; Fun\\Co".to_string(),
        description: "Line one\nLine two, with; punctuation\\here".to_string(),
        location: "123 Maple St, Apt 4B; Side Gate".to_string(),
        map_url: "https://maps.example.com/place".to_string(),
        host_name: "Maya".to_string(),
        mode: "fixed".to_string(),
        status: "open".to_string(),
        starts_at: starts_at.map(str::to_string),
        ends_at: ends_at.map(str::to_string),
        rsvp_deadline: None,
        headcount_cap: Some(20),
        passcode_hash: None,
        hide_guest_list: false,
        allow_guest_items: true,
        theme: "terracotta".to_string(),
        created_at: "2026-10-01T12:00:00Z".to_string(),
        updated_at: "2026-10-01T12:00:00Z".to_string(),
    }
}

fn sample_rsvp(name: &str, status: &str, guest_count: i64, note: &str) -> Rsvp {
    Rsvp {
        id: 1,
        event_id: 1,
        edit_token_hash: "token_hash".to_string(),
        name: name.to_string(),
        status: status.to_string(),
        guest_count,
        note: note.to_string(),
        created_at: "2026-10-01T12:00:00Z".to_string(),
        updated_at: "2026-10-01T12:00:00Z".to_string(),
    }
}

#[test]
fn slug_and_tokens_have_expected_format_and_uniqueness() {
    let mut slugs = HashSet::new();
    let mut tokens = HashSet::new();
    let mut host_tokens = HashSet::new();

    for _ in 0..32 {
        let slug = generate_slug();
        assert_eq!(slug.len(), 10);
        assert!(slug
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit()));
        assert!(!slug.contains(['i', 'l', 'o', 'u']));
        assert!(slugs.insert(slug));

        let token = generate_token();
        assert_eq!(token.len(), 64);
        assert!(token.chars().all(|c| c.is_ascii_hexdigit()));
        assert!(tokens.insert(token));

        let host_token = generate_host_token();
        assert!(host_token.starts_with("gh_"));
        assert_eq!(host_token.len(), 67);
        assert!(host_tokens.insert(host_token));
    }
}

#[test]
fn hash_and_verify_token_roundtrip() {
    let token = generate_host_token();
    let hash = hash_token(&token);

    assert_eq!(hash.len(), 64);
    assert!(hash.chars().all(|c| c.is_ascii_hexdigit()));
    assert_eq!(hash, hash_token(&token));

    assert!(verify_token(&token, &hash));
    assert!(!verify_token("gh_wrong_token", &hash));
    assert!(!verify_token(&token, "short"));
    assert!(!verify_token("", &hash));
}

#[test]
fn hash_and_verify_passcode_argon2id() {
    let hash = hash_passcode("secret-garden-42").expect("passcode hash should succeed");
    assert!(hash.starts_with("$argon2id$"));

    let hash_second = hash_passcode("secret-garden-42").expect("second hash should succeed");
    assert_ne!(
        hash, hash_second,
        "each passcode hash must use a unique salt"
    );

    assert!(verify_passcode("secret-garden-42", &hash));
    assert!(verify_passcode("secret-garden-42", &hash_second));
    assert!(!verify_passcode("wrong-passcode", &hash));
    assert!(!verify_passcode("", &hash));
    assert!(!verify_passcode(
        "secret-garden-42",
        "not-a-valid-phc-string"
    ));
}

#[test]
fn sanitize_url_allows_only_http_and_https() {
    assert_eq!(
        sanitize_url("  https://maps.example.com/a?b=1#pin  "),
        "https://maps.example.com/a?b=1#pin"
    );
    assert_eq!(
        sanitize_url("HTTP://example.com/map"),
        "HTTP://example.com/map"
    );

    assert_eq!(sanitize_url(""), "");
    assert_eq!(sanitize_url("   "), "");
    assert_eq!(sanitize_url("javascript:alert(1)"), "");
    assert_eq!(sanitize_url("JAVASCRIPT:alert(1)"), "");
    assert_eq!(sanitize_url("data:text/html,<script>alert(1)</script>"), "");
    assert_eq!(sanitize_url("ftp://example.com/file"), "");
    assert_eq!(sanitize_url("/relative/path"), "");
    assert_eq!(sanitize_url("https://example.com/has space"), "");
    assert_eq!(sanitize_url("https://example.com/\nheader"), "");
}

#[test]
fn sanitize_theme_and_text_behave_safely() {
    assert_eq!(sanitize_theme("forest"), "forest");
    assert_eq!(sanitize_theme("  COBALT "), "cobalt");
    assert_eq!(sanitize_theme("plum"), "plum");
    assert_eq!(sanitize_theme("terracotta"), "terracotta");
    assert_eq!(sanitize_theme("neon-purple"), "terracotta");
    assert_eq!(sanitize_theme(""), "terracotta");

    assert_eq!(
        sanitize_text("  hello\r\nworld\x00!\t  ", 100),
        "hello\nworld!\t".trim()
    );
    assert_eq!(sanitize_text("abcdef", 3), "abc");
}

#[test]
fn datetime_helpers_format_and_check_deadlines() {
    let ts = now_iso();
    assert!(ts.ends_with('Z'));
    assert!(ts.contains('T'));

    assert_eq!(
        format_display_dt("2026-12-26T18:30"),
        "Sat, Dec 26, 2026 · 6:30 PM"
    );
    assert_eq!(format_display_dt("2026-12-26"), "Sat, Dec 26, 2026");
    assert_eq!(format_display_dt("custom text"), "custom text");

    assert!(!is_deadline_passed(None));
    assert!(!is_deadline_passed(Some("")));
    assert!(!is_deadline_passed(Some("not-a-date")));
    assert!(is_deadline_passed(Some("2000-01-01T00:00:00Z")));
    assert!(!is_deadline_passed(Some("2999-12-31T23:59:59Z")));
}

#[test]
fn parse_slot_lines_handles_common_formats() {
    let input = "\n\
        2026-12-26T18:00 | Sat evening\n\
        2026-12-27T14:00 | 2026-12-27T17:00\n\
        2026-12-28T19:00 | 2026-12-28T22:00 | Mon dinner | casual\n\
        2026-12-29T10:00 - 2026-12-29T12:00\n\
        2026-12-30T20:00\n\
           \n";

    let parsed = parse_slot_lines(input);
    assert_eq!(parsed.len(), 5);
    assert_eq!(
        parsed[0],
        (
            "2026-12-26T18:00".to_string(),
            None,
            "Sat evening".to_string()
        )
    );
    assert_eq!(
        parsed[1],
        (
            "2026-12-27T14:00".to_string(),
            Some("2026-12-27T17:00".to_string()),
            String::new()
        )
    );
    assert_eq!(
        parsed[2],
        (
            "2026-12-28T19:00".to_string(),
            Some("2026-12-28T22:00".to_string()),
            "Mon dinner | casual".to_string()
        )
    );
    assert_eq!(
        parsed[3],
        (
            "2026-12-29T10:00".to_string(),
            Some("2026-12-29T12:00".to_string()),
            String::new()
        )
    );
    assert_eq!(
        parsed[4],
        ("2026-12-30T20:00".to_string(), None, String::new())
    );
}

#[test]
fn parse_item_lines_handles_quantities_and_clamping() {
    let input = "\n\
        Drinks | 2\n\
        3x Baguettes\n\
        Salad (4)\n\
        Plates\n\
        Ice | 5000\n\
        Napkins | 0\n";

    let parsed = parse_item_lines(input);
    assert_eq!(
        parsed,
        vec![
            ("Drinks".to_string(), 2),
            ("Baguettes".to_string(), 3),
            ("Salad".to_string(), 4),
            ("Plates".to_string(), 1),
            ("Ice".to_string(), 999),
            ("Napkins".to_string(), 1),
        ]
    );
}

#[test]
fn build_ics_produces_rfc5545_fields_crlf_and_escaping() {
    let event = sample_event(Some("2026-10-20T18:00"), Some("2026-10-20T21:00"));
    let ics = build_ics(&event, "https://events.example.com/");

    assert!(ics.ends_with("\r\n"));
    let without_crlf = ics.replace("\r\n", "");
    assert!(!without_crlf.contains('\n'));
    assert!(!without_crlf.contains('\r'));

    assert!(ics.contains("BEGIN:VCALENDAR\r\n"));
    assert!(ics.contains("VERSION:2.0\r\n"));
    assert!(ics.contains("BEGIN:VEVENT\r\n"));
    assert!(ics.contains("UID:abc1234567@gather\r\n"));
    assert!(ics.contains("DTSTART:20261020T180000Z\r\n"));
    assert!(ics.contains("DTEND:20261020T210000Z\r\n"));
    assert!(ics.contains("SUMMARY:Autumn Dinner\\, Potluck\\; Fun\\\\Co\r\n"));
    assert!(ics.contains("LOCATION:123 Maple St\\, Apt 4B\\; Side Gate\r\n"));
    assert!(ics.contains("DESCRIPTION:Line one\\nLine two\\, with\\; punctuation\\\\here\\n\\nEvent page: https://events.example.com/e/abc1234567\r\n"));
    assert!(ics.contains("URL:https://events.example.com/e/abc1234567\r\n"));
    assert!(ics.contains("END:VEVENT\r\n"));
    assert!(ics.contains("END:VCALENDAR\r\n"));

    // All-day date fallback
    let all_day = sample_event(Some("2026-10-20"), None);
    let all_day_ics = build_ics(&all_day, "https://events.example.com");
    assert!(all_day_ics.contains("DTSTART;VALUE=DATE:20261020\r\n"));
    assert!(all_day_ics.contains("DTEND;VALUE=DATE:20261021\r\n"));
}

#[test]
fn build_csv_quotes_rfc4180_and_neutralizes_formula_injection() {
    let rsvps = vec![
        sample_rsvp("Alice, \"A\"", "going", 2, "Bringing pie\nand tea"),
        sample_rsvp("=CMD|' /C calc'!A0", "going", 1, "+SUM(A1:A2)"),
        sample_rsvp("-danger", "maybe", 1, "@mention"),
        sample_rsvp("\ttabbed", "no", 0, "\rleading_cr"),
    ];

    let csv = build_csv(&rsvps);
    let expected = concat!(
        "Name,Status,Guests,Note,Updated At\r\n",
        "\"Alice, \"\"A\"\"\",going,2,\"Bringing pie\nand tea\",2026-10-01T12:00:00Z\r\n",
        "'=CMD|' /C calc'!A0,going,1,'+SUM(A1:A2),2026-10-01T12:00:00Z\r\n",
        "'-danger,maybe,1,'@mention,2026-10-01T12:00:00Z\r\n",
        "'\ttabbed,no,0,\"'\rleading_cr\",2026-10-01T12:00:00Z\r\n",
    );
    assert_eq!(csv, expected);
}

#[test]
fn build_qr_svg_returns_valid_svg() {
    let svg = build_qr_svg("https://events.example.com/e/abc1234567")
        .expect("QR generation should succeed");
    assert!(svg.contains("<svg"));
    assert!(svg.contains("</svg>"));
}

#[test]
fn cookie_build_and_parse_work_together() {
    let insecure = build_cookie("gather_host_abc", "gh_123", "/e/abc", 3600, false);
    assert!(insecure.contains("gather_host_abc=gh_123"));
    assert!(insecure.contains("Path=/e/abc"));
    assert!(insecure.contains("Max-Age=3600"));
    assert!(insecure.contains("HttpOnly"));
    assert!(insecure.contains("SameSite=Lax"));
    assert!(!insecure.contains("Secure"));

    let secure = build_cookie("gather_host_abc", "gh_123", "/e/abc", 3600, true);
    assert!(secure.ends_with("; Secure"));

    let mut headers = HeaderMap::new();
    headers.append(
        header::COOKIE,
        HeaderValue::from_static("other=1; gather_host_abc=gh_123"),
    );
    headers.append(
        header::COOKIE,
        HeaderValue::from_static("gather_guest_abc=guest_999"),
    );

    assert_eq!(
        parse_cookie(&headers, "gather_host_abc"),
        Some("gh_123".to_string())
    );
    assert_eq!(
        parse_cookie(&headers, "gather_guest_abc"),
        Some("guest_999".to_string())
    );
    assert_eq!(parse_cookie(&headers, "missing"), None);
}

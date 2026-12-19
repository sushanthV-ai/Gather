use axum::{
    http::{header, HeaderMap, HeaderValue, StatusCode},
    response::{IntoResponse, Redirect, Response},
    routing::{get, post},
    Router,
};
use sqlx::SqlitePool;
use subtle::ConstantTimeEq;

use crate::{error::AppError, models::Event, state::AppState, util};

pub mod guest;
pub mod home;
pub mod host;

const ONE_YEAR_SECS: i64 = 60 * 60 * 24 * 365;
const THIRTY_DAYS_SECS: i64 = 60 * 60 * 24 * 30;
const MAX_RECENT_EVENTS: usize = 6;

pub fn router(state: AppState) -> Router {
    Router::new()
        // Health & static assets
        .route("/healthz", get(home::healthz))
        .route("/api/agent/fill", post(crate::ai_agent::fill_rsvp))
        .route("/static/style.css", get(home::style_css))
        .route("/static/app.js", get(home::app_js))
        // Home & event creation
        .route("/", get(home::index))
        .route("/new", get(home::new_event_form).post(home::create_event))
        // Guest routes
        .route("/e/{slug}", get(guest::view_event))
        .route(
            "/e/{slug}/unlock",
            get(guest::unlock_form).post(guest::unlock_submit),
        )
        .route("/e/{slug}/rsvp", post(guest::submit_rsvp))
        .route("/e/{slug}/rsvp/{token}", get(guest::open_rsvp_edit_link))
        .route("/e/{slug}/poll", post(guest::submit_poll))
        .route("/e/{slug}/items/claim", post(guest::claim_item))
        .route(
            "/e/{slug}/items/{item_id}/unclaim",
            post(guest::unclaim_item),
        )
        .route("/e/{slug}/items/add", post(guest::add_item))
        .route("/e/{slug}/calendar.ics", get(guest::calendar_ics))
        .route("/e/{slug}/qr.svg", get(guest::qr_svg))
        // Host routes
        .route("/e/{slug}/host", get(host::host_dashboard))
        .route("/e/{slug}/host/update", post(host::update_event))
        .route("/e/{slug}/host/slots", post(host::add_slot))
        .route(
            "/e/{slug}/host/slots/{slot_id}/delete",
            post(host::delete_slot),
        )
        .route("/e/{slug}/host/slots/{slot_id}/lock", post(host::lock_slot))
        .route("/e/{slug}/host/items", post(host::add_item))
        .route(
            "/e/{slug}/host/items/{item_id}/delete",
            post(host::delete_item),
        )
        .route(
            "/e/{slug}/host/rsvps/{rsvp_id}/delete",
            post(host::delete_rsvp),
        )
        .route(
            "/e/{slug}/host/rsvps/{rsvp_id}/promote",
            post(host::promote_rsvp),
        )
        .route("/e/{slug}/host/updates", post(host::add_update))
        .route(
            "/e/{slug}/host/updates/{update_id}/delete",
            post(host::delete_update),
        )
        .route("/e/{slug}/host/export.csv", get(host::export_csv))
        .route("/e/{slug}/host/delete", post(host::delete_event))
        .with_state(state)
}

pub(crate) fn is_secure_cookie(base_url: &str) -> bool {
    base_url.starts_with("https://")
}

pub(crate) fn host_cookie_name(slug: &str) -> String {
    format!("gather_host_{slug}")
}

pub(crate) fn guest_cookie_name(slug: &str) -> String {
    format!("gather_guest_{slug}")
}

pub(crate) fn pass_cookie_name(slug: &str) -> String {
    format!("gather_pass_{slug}")
}

pub(crate) fn event_cookie_path(slug: &str) -> String {
    format!("/e/{slug}")
}

pub(crate) fn pass_cookie_value(slug: &str, pass_hash: &str) -> String {
    util::hash_token(&format!("pass:{slug}:{pass_hash}"))
}

pub(crate) fn is_valid_slug(slug: &str) -> bool {
    !slug.is_empty()
        && slug.len() <= 32
        && slug
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

pub(crate) async fn load_event_or_404(pool: &SqlitePool, slug: &str) -> Result<Event, AppError> {
    if !is_valid_slug(slug) {
        return Err(AppError::NotFound("Event not found.".to_string()));
    }
    crate::db::get_event_by_slug(pool, slug)
        .await?
        .ok_or_else(|| AppError::NotFound("Event not found.".to_string()))
}

pub(crate) fn verified_host_token(headers: &HeaderMap, event: &Event) -> Option<String> {
    let raw = util::parse_cookie(headers, &host_cookie_name(&event.slug))?;
    if util::verify_token(&raw, &event.host_token_hash) {
        Some(raw)
    } else {
        None
    }
}

pub(crate) fn is_host_verified(headers: &HeaderMap, event: &Event) -> bool {
    verified_host_token(headers, event).is_some()
}

pub(crate) fn has_passcode_access(headers: &HeaderMap, event: &Event) -> bool {
    let Some(pass_hash) = event.passcode_hash.as_deref() else {
        return true;
    };
    let Some(cookie_val) = util::parse_cookie(headers, &pass_cookie_name(&event.slug)) else {
        return false;
    };
    let expected = pass_cookie_value(&event.slug, pass_hash);
    cookie_val.as_bytes().ct_eq(expected.as_bytes()).into()
}

pub(crate) fn parse_checkbox(val: Option<&str>) -> bool {
    matches!(
        val.map(str::trim),
        Some("on") | Some("1") | Some("true") | Some("yes")
    )
}

pub(crate) fn parse_optional_dt(raw: Option<&str>) -> Option<String> {
    raw.map(|s| util::sanitize_text(s, 64))
        .filter(|s| !s.is_empty())
}

pub(crate) fn parse_optional_cap(raw: Option<&str>) -> Option<i64> {
    raw.map(str::trim)
        .filter(|s| !s.is_empty())
        .and_then(|s| s.parse::<i64>().ok())
        .filter(|&n| n > 0)
        .map(|n| n.min(100_000))
}

pub(crate) fn append_cookie(headers: &mut HeaderMap, cookie: String) -> Result<(), AppError> {
    let val = HeaderValue::from_str(&cookie)
        .map_err(|e| AppError::Internal(format!("invalid cookie header: {e}")))?;
    headers.append(header::SET_COOKIE, val);
    Ok(())
}

pub(crate) fn redirect_with_cookies(
    target: &str,
    cookies: Vec<String>,
) -> Result<Response, AppError> {
    let mut headers = HeaderMap::new();
    for cookie in cookies {
        append_cookie(&mut headers, cookie)?;
    }
    let location = HeaderValue::from_str(target)
        .map_err(|e| AppError::Internal(format!("invalid redirect target: {e}")))?;
    headers.insert(header::LOCATION, location);
    Ok((StatusCode::SEE_OTHER, headers).into_response())
}

pub(crate) fn redirect_to(target: &str) -> Response {
    Redirect::to(target).into_response()
}

pub(crate) fn parse_recent_slugs(headers: &HeaderMap) -> Vec<String> {
    util::parse_cookie(headers, "gather_recent")
        .map(|raw| {
            raw.split(',')
                .map(str::trim)
                .filter(|s| is_valid_slug(s))
                .take(MAX_RECENT_EVENTS)
                .map(ToString::to_string)
                .collect()
        })
        .unwrap_or_default()
}

pub(crate) fn build_recent_cookie_add(headers: &HeaderMap, slug: &str, secure: bool) -> String {
    let mut slugs = vec![slug.to_string()];
    for existing in parse_recent_slugs(headers) {
        if existing != slug && slugs.len() < MAX_RECENT_EVENTS {
            slugs.push(existing);
        }
    }
    util::build_cookie(
        "gather_recent",
        &slugs.join(","),
        "/",
        ONE_YEAR_SECS,
        secure,
    )
}

pub(crate) fn build_recent_cookie_remove(headers: &HeaderMap, slug: &str, secure: bool) -> String {
    let slugs: Vec<String> = parse_recent_slugs(headers)
        .into_iter()
        .filter(|s| s != slug)
        .collect();
    let max_age = if slugs.is_empty() { 0 } else { ONE_YEAR_SECS };
    util::build_cookie("gather_recent", &slugs.join(","), "/", max_age, secure)
}

pub(crate) fn flash_from_code(code: Option<&str>) -> (Option<String>, bool) {
    match code {
        // Guest success messages
        Some("rsvp_saved") => (Some("Your RSVP has been saved.".to_string()), false),
        Some("rsvp_waitlisted") => (
            Some("This event is at capacity, so you've been added to the waitlist.".to_string()),
            false,
        ),
        Some("rsvp_loaded") => (
            Some("Loaded your private RSVP link. You can update your response below.".to_string()),
            false,
        ),
        Some("poll_saved") => (
            Some("Your date poll votes have been saved.".to_string()),
            false,
        ),
        Some("item_claimed") => (Some("Thanks! You've claimed this item.".to_string()), false),
        Some("item_unclaimed") => (Some("Your claim has been removed.".to_string()), false),
        Some("item_added") => (Some("Item added to the bring list.".to_string()), false),
        // Guest error messages
        Some("event_closed") => (
            Some("This event is closed for new responses.".to_string()),
            true,
        ),
        Some("deadline_passed") => (
            Some("The RSVP deadline for this event has passed.".to_string()),
            true,
        ),
        Some("name_required") => (Some("Please enter your name.".to_string()), true),
        Some("item_full") => (
            Some("That item has already been fully claimed.".to_string()),
            true,
        ),
        Some("item_required") => (Some("Please enter an item name.".to_string()), true),
        Some("poll_empty") => (
            Some("Choose at least one date option before voting.".to_string()),
            true,
        ),
        Some("invalid_input") => (
            Some("Please check your form details and try again.".to_string()),
            true,
        ),
        // Host success messages
        Some("event_updated") => (Some("Event details updated.".to_string()), false),
        Some("slot_added") => (Some("Poll slot added.".to_string()), false),
        Some("slot_deleted") => (Some("Poll slot removed.".to_string()), false),
        Some("slot_locked") => (
            Some("Winning date locked! Event date and calendar link are now updated.".to_string()),
            false,
        ),
        Some("host_item_added") => (Some("Bring-list item added.".to_string()), false),
        Some("host_item_deleted") => (Some("Bring-list item removed.".to_string()), false),
        Some("rsvp_deleted") => (Some("Guest RSVP removed.".to_string()), false),
        Some("rsvp_promoted") => (
            Some("Guest promoted from waitlist to Going.".to_string()),
            false,
        ),
        Some("update_added") => (
            Some("Announcement posted to the event page.".to_string()),
            false,
        ),
        Some("update_deleted") => (Some("Announcement deleted.".to_string()), false),
        // Host error messages
        Some("slot_required") => (
            Some("Please enter a start date and time for the slot.".to_string()),
            true,
        ),
        Some("update_required") => (
            Some("Please enter an announcement message.".to_string()),
            true,
        ),
        Some("passcode_empty") => (
            Some("Enter a new passcode before selecting Set passcode.".to_string()),
            true,
        ),
        _ => (None, false),
    }
}

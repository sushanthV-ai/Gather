use std::collections::HashMap;

use askama::Template;
use axum::{
    extract::{Path, Query, State},
    http::{header, HeaderMap, StatusCode},
    response::{Html, IntoResponse, Response},
    Form,
};
use serde::Deserialize;

use crate::{
    db,
    error::AppError,
    models::UpsertRsvpInput,
    routes::{
        event_cookie_path, flash_from_code, guest_cookie_name, has_passcode_access,
        is_host_verified, is_secure_cookie, load_event_or_404, pass_cookie_name, pass_cookie_value,
        redirect_to, redirect_with_cookies, ONE_YEAR_SECS, THIRTY_DAYS_SECS,
    },
    state::AppState,
    util,
    views::{EventTemplate, UnlockTemplate},
};

#[derive(Debug, Deserialize)]
pub struct FlashQuery {
    #[serde(default)]
    pub msg: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct UnlockForm {
    #[serde(default)]
    pub passcode: String,
}

#[derive(Debug, Deserialize)]
pub struct RsvpForm {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub extra_guests: Option<String>,
    #[serde(default)]
    pub note: String,
}

#[derive(Debug, Deserialize)]
pub struct ClaimItemForm {
    #[serde(default)]
    pub item_id: String,
    #[serde(default)]
    pub claimer_name: String,
    #[serde(default)]
    pub quantity: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct AddItemForm {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub quantity_needed: Option<String>,
}

fn ensure_guest_token(
    headers: &HeaderMap,
    slug: &str,
    secure: bool,
) -> (String, String, Option<String>) {
    if let Some(existing) =
        util::parse_cookie(headers, &guest_cookie_name(slug)).filter(|t| !t.trim().is_empty())
    {
        let hash = util::hash_token(&existing);
        (existing, hash, None)
    } else {
        let token = util::generate_token();
        let hash = util::hash_token(&token);
        let cookie = util::build_cookie(
            &guest_cookie_name(slug),
            &token,
            &event_cookie_path(slug),
            ONE_YEAR_SECS,
            secure,
        );
        (token, hash, Some(cookie))
    }
}

pub async fn view_event(
    State(state): State<AppState>,
    Path(slug): Path<String>,
    Query(query): Query<FlashQuery>,
    headers: HeaderMap,
) -> Result<Response, AppError> {
    let event = load_event_or_404(&state.pool, &slug).await?;
    let is_host = is_host_verified(&headers, &event);

    if !is_host && !has_passcode_access(&headers, &event) {
        return Ok(redirect_to(&format!("/e/{}/unlock", event.slug)));
    }

    let raw_guest_token =
        util::parse_cookie(&headers, &guest_cookie_name(&event.slug)).filter(|t| !t.is_empty());
    let viewer_hash = raw_guest_token.as_deref().map(util::hash_token);

    let all_rsvps = db::list_rsvps(&state.pool, event.id).await?;
    let summary = db::summarize_rsvps(&all_rsvps);

    let my_rsvp = match viewer_hash.as_deref() {
        Some(hash) => db::get_rsvp_by_token_hash(&state.pool, event.id, hash).await?,
        None => None,
    };

    let my_edit_url = match (&my_rsvp, &raw_guest_token) {
        (Some(_), Some(token)) => Some(format!(
            "{}/e/{}/rsvp/{}",
            state.config.base_url, event.slug, token
        )),
        _ => None,
    };

    let rsvps = if event.hide_guest_list {
        Vec::new()
    } else {
        all_rsvps
    };

    let slots = db::list_poll_slots(&state.pool, event.id).await?;
    let votes = db::list_poll_votes(&state.pool, event.id).await?;
    let (poll_slots, poll_rows) =
        db::build_poll_matrix_for_viewer(&slots, &votes, viewer_hash.as_deref());

    let my_voter_name = poll_rows
        .iter()
        .find(|row| row.is_me)
        .map(|row| row.voter_name.clone())
        .or_else(|| my_rsvp.as_ref().map(|r| r.name.clone()))
        .unwrap_or_default();

    let items =
        db::list_bring_items_with_claims(&state.pool, event.id, viewer_hash.as_deref()).await?;
    let updates = db::list_event_updates(&state.pool, event.id).await?;

    let display_starts_at = event
        .starts_at
        .as_deref()
        .map(util::format_display_dt)
        .unwrap_or_default();
    let display_ends_at = event
        .ends_at
        .as_deref()
        .map(util::format_display_dt)
        .unwrap_or_default();
    let display_deadline = event
        .rsvp_deadline
        .as_deref()
        .map(util::format_display_dt)
        .unwrap_or_default();

    let is_closed = event.status == "closed";
    let deadline_passed = util::is_deadline_passed(event.rsvp_deadline.as_deref());
    let is_full = event
        .headcount_cap
        .is_some_and(|cap| cap > 0 && summary.going_people >= cap);
    let cap_percent = match event.headcount_cap {
        Some(cap) if cap > 0 => ((summary.going_people.max(0) * 100) / cap).clamp(0, 100),
        _ => 0,
    };
    let has_calendar = event
        .starts_at
        .as_deref()
        .is_some_and(|s| !s.trim().is_empty());

    let (flash, flash_is_error) = flash_from_code(query.msg.as_deref());
    let guest_url = format!("{}/e/{}", state.config.base_url, event.slug);

    let tmpl = EventTemplate {
        theme: event.theme.clone(),
        event,
        base_url: state.config.base_url.clone(),
        guest_url,
        display_starts_at,
        display_ends_at,
        display_deadline,
        is_closed,
        deadline_passed,
        is_full,
        cap_percent,
        has_calendar,
        summary,
        rsvps,
        my_rsvp,
        my_edit_url,
        poll_slots,
        poll_rows,
        my_voter_name,
        items,
        updates,
        flash,
        flash_is_error,
        is_host,
    };

    Ok(Html(tmpl.render()?).into_response())
}

pub async fn unlock_form(
    State(state): State<AppState>,
    Path(slug): Path<String>,
    headers: HeaderMap,
) -> Result<Response, AppError> {
    let event = load_event_or_404(&state.pool, &slug).await?;
    if is_host_verified(&headers, &event) || has_passcode_access(&headers, &event) {
        return Ok(redirect_to(&format!("/e/{}", event.slug)));
    }

    let tmpl = UnlockTemplate {
        theme: event.theme,
        slug: event.slug,
        title: event.title,
        host_name: event.host_name,
        error: None,
    };
    Ok(Html(tmpl.render()?).into_response())
}

pub async fn unlock_submit(
    State(state): State<AppState>,
    Path(slug): Path<String>,
    Form(form): Form<UnlockForm>,
) -> Result<Response, AppError> {
    let event = load_event_or_404(&state.pool, &slug).await?;
    let Some(pass_hash) = event.passcode_hash.as_deref() else {
        return Ok(redirect_to(&format!("/e/{}", event.slug)));
    };

    let candidate = form.passcode.trim();
    if !util::verify_passcode(candidate, pass_hash) {
        let tmpl = UnlockTemplate {
            theme: event.theme,
            slug: event.slug,
            title: event.title,
            host_name: event.host_name,
            error: Some("Incorrect passcode. Please try again.".to_string()),
        };
        return Ok((StatusCode::UNAUTHORIZED, Html(tmpl.render()?)).into_response());
    }

    let secure = is_secure_cookie(&state.config.base_url);
    let cookie = util::build_cookie(
        &pass_cookie_name(&event.slug),
        &pass_cookie_value(&event.slug, pass_hash),
        &event_cookie_path(&event.slug),
        THIRTY_DAYS_SECS,
        secure,
    );

    redirect_with_cookies(&format!("/e/{}", event.slug), vec![cookie])
}

pub async fn submit_rsvp(
    State(state): State<AppState>,
    Path(slug): Path<String>,
    headers: HeaderMap,
    Form(form): Form<RsvpForm>,
) -> Result<Response, AppError> {
    let event = load_event_or_404(&state.pool, &slug).await?;
    if !is_host_verified(&headers, &event) && !has_passcode_access(&headers, &event) {
        return Ok(redirect_to(&format!("/e/{}/unlock", event.slug)));
    }

    if event.status == "closed" {
        return Ok(redirect_to(&format!(
            "/e/{}?msg=event_closed#rsvp",
            event.slug
        )));
    }
    if util::is_deadline_passed(event.rsvp_deadline.as_deref()) {
        return Ok(redirect_to(&format!(
            "/e/{}?msg=deadline_passed#rsvp",
            event.slug
        )));
    }

    let name = util::sanitize_text(&form.name, 80);
    if name.is_empty() {
        return Ok(redirect_to(&format!(
            "/e/{}?msg=name_required#rsvp",
            event.slug
        )));
    }

    let requested_status = match form.status.trim() {
        "going" => "going",
        "maybe" => "maybe",
        "no" => "no",
        _ => {
            return Ok(redirect_to(&format!(
                "/e/{}?msg=invalid_input#rsvp",
                event.slug
            )));
        }
    };

    let extra_guests = form
        .extra_guests
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .and_then(|s| s.parse::<i64>().ok())
        .unwrap_or(0)
        .clamp(0, 10);

    let guest_count = if requested_status == "no" {
        0
    } else {
        extra_guests + 1
    };

    let input = UpsertRsvpInput {
        name,
        status: requested_status.to_string(),
        guest_count,
        note: util::sanitize_text(&form.note, 300),
    };

    let secure = is_secure_cookie(&state.config.base_url);
    let (_token, token_hash, new_cookie) = ensure_guest_token(&headers, &event.slug, secure);

    let saved = db::upsert_rsvp(&state.pool, &event, &token_hash, &input).await?;
    let msg = if requested_status == "going" && saved.status == "waitlist" {
        "rsvp_waitlisted"
    } else {
        "rsvp_saved"
    };

    let target = format!("/e/{}?msg={msg}#rsvp", event.slug);
    match new_cookie {
        Some(cookie) => redirect_with_cookies(&target, vec![cookie]),
        None => Ok(redirect_to(&target)),
    }
}

pub async fn open_rsvp_edit_link(
    State(state): State<AppState>,
    Path((slug, token)): Path<(String, String)>,
    headers: HeaderMap,
) -> Result<Response, AppError> {
    let event = load_event_or_404(&state.pool, &slug).await?;
    if !is_host_verified(&headers, &event) && !has_passcode_access(&headers, &event) {
        return Ok(redirect_to(&format!("/e/{}/unlock", event.slug)));
    }

    let trimmed = token.trim();
    if trimmed.is_empty() || trimmed.len() > 128 {
        return Err(AppError::NotFound("RSVP link not found.".to_string()));
    }

    let token_hash = util::hash_token(trimmed);
    let existing = db::get_rsvp_by_token_hash(&state.pool, event.id, &token_hash).await?;
    if existing.is_none() {
        return Err(AppError::NotFound("RSVP link not found.".to_string()));
    }

    let secure = is_secure_cookie(&state.config.base_url);
    let cookie = util::build_cookie(
        &guest_cookie_name(&event.slug),
        trimmed,
        &event_cookie_path(&event.slug),
        ONE_YEAR_SECS,
        secure,
    );

    redirect_with_cookies(
        &format!("/e/{}?msg=rsvp_loaded#rsvp", event.slug),
        vec![cookie],
    )
}

pub async fn submit_poll(
    State(state): State<AppState>,
    Path(slug): Path<String>,
    headers: HeaderMap,
    Form(fields): Form<HashMap<String, String>>,
) -> Result<Response, AppError> {
    let event = load_event_or_404(&state.pool, &slug).await?;
    if !is_host_verified(&headers, &event) && !has_passcode_access(&headers, &event) {
        return Ok(redirect_to(&format!("/e/{}/unlock", event.slug)));
    }

    if event.status == "closed" {
        return Ok(redirect_to(&format!(
            "/e/{}?msg=event_closed#poll",
            event.slug
        )));
    }

    let voter_name = fields
        .get("voter_name")
        .map(|s| util::sanitize_text(s, 80))
        .unwrap_or_default();
    if voter_name.is_empty() {
        return Ok(redirect_to(&format!(
            "/e/{}?msg=name_required#poll",
            event.slug
        )));
    }

    let mut choices = Vec::new();
    for (key, value) in fields {
        if let Some(id_str) = key.strip_prefix("slot_") {
            if let Ok(slot_id) = id_str.parse::<i64>() {
                let choice = value.trim();
                if matches!(choice, "yes" | "maybe" | "no") {
                    choices.push((slot_id, choice.to_string()));
                }
            }
        }
    }

    if choices.is_empty() {
        return Ok(redirect_to(&format!(
            "/e/{}?msg=poll_empty#poll",
            event.slug
        )));
    }

    let secure = is_secure_cookie(&state.config.base_url);
    let (_token, token_hash, new_cookie) = ensure_guest_token(&headers, &event.slug, secure);

    db::upsert_poll_votes(&state.pool, event.id, &token_hash, &voter_name, &choices).await?;

    let target = format!("/e/{}?msg=poll_saved#poll", event.slug);
    match new_cookie {
        Some(cookie) => redirect_with_cookies(&target, vec![cookie]),
        None => Ok(redirect_to(&target)),
    }
}

pub async fn claim_item(
    State(state): State<AppState>,
    Path(slug): Path<String>,
    headers: HeaderMap,
    Form(form): Form<ClaimItemForm>,
) -> Result<Response, AppError> {
    let event = load_event_or_404(&state.pool, &slug).await?;
    if !is_host_verified(&headers, &event) && !has_passcode_access(&headers, &event) {
        return Ok(redirect_to(&format!("/e/{}/unlock", event.slug)));
    }

    if event.status == "closed" {
        return Ok(redirect_to(&format!(
            "/e/{}?msg=event_closed#items",
            event.slug
        )));
    }

    let Ok(item_id) = form.item_id.trim().parse::<i64>() else {
        return Ok(redirect_to(&format!(
            "/e/{}?msg=invalid_input#items",
            event.slug
        )));
    };

    let claimer_name = util::sanitize_text(&form.claimer_name, 80);
    if claimer_name.is_empty() {
        return Ok(redirect_to(&format!(
            "/e/{}?msg=name_required#items",
            event.slug
        )));
    }

    let quantity = form
        .quantity
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .and_then(|s| s.parse::<i64>().ok())
        .unwrap_or(1)
        .clamp(1, 999);

    let secure = is_secure_cookie(&state.config.base_url);
    let (_token, token_hash, new_cookie) = ensure_guest_token(&headers, &event.slug, secure);

    match db::claim_item(
        &state.pool,
        event.id,
        item_id,
        &token_hash,
        &claimer_name,
        quantity,
    )
    .await
    {
        Ok(()) => {
            let target = format!("/e/{}?msg=item_claimed#items", event.slug);
            match new_cookie {
                Some(cookie) => redirect_with_cookies(&target, vec![cookie]),
                None => Ok(redirect_to(&target)),
            }
        }
        Err(AppError::Conflict(_)) => Ok(redirect_to(&format!(
            "/e/{}?msg=item_full#items",
            event.slug
        ))),
        Err(err) => Err(err),
    }
}

pub async fn unclaim_item(
    State(state): State<AppState>,
    Path((slug, item_id)): Path<(String, i64)>,
    headers: HeaderMap,
) -> Result<Response, AppError> {
    let event = load_event_or_404(&state.pool, &slug).await?;
    if !is_host_verified(&headers, &event) && !has_passcode_access(&headers, &event) {
        return Ok(redirect_to(&format!("/e/{}/unlock", event.slug)));
    }

    if event.status == "closed" {
        return Ok(redirect_to(&format!(
            "/e/{}?msg=event_closed#items",
            event.slug
        )));
    }

    if let Some(raw_token) =
        util::parse_cookie(&headers, &guest_cookie_name(&event.slug)).filter(|t| !t.is_empty())
    {
        let token_hash = util::hash_token(&raw_token);
        db::unclaim_item(&state.pool, event.id, item_id, &token_hash).await?;
    }

    Ok(redirect_to(&format!(
        "/e/{}?msg=item_unclaimed#items",
        event.slug
    )))
}

pub async fn add_item(
    State(state): State<AppState>,
    Path(slug): Path<String>,
    headers: HeaderMap,
    Form(form): Form<AddItemForm>,
) -> Result<Response, AppError> {
    let event = load_event_or_404(&state.pool, &slug).await?;
    if !is_host_verified(&headers, &event) && !has_passcode_access(&headers, &event) {
        return Ok(redirect_to(&format!("/e/{}/unlock", event.slug)));
    }

    if event.status == "closed" {
        return Ok(redirect_to(&format!(
            "/e/{}?msg=event_closed#items",
            event.slug
        )));
    }

    if !event.allow_guest_items {
        return Err(AppError::Forbidden(
            "The host has disabled guest-suggested items for this event.".to_string(),
        ));
    }

    let name = util::sanitize_text(&form.name, 120);
    if name.is_empty() {
        return Ok(redirect_to(&format!(
            "/e/{}?msg=item_required#items",
            event.slug
        )));
    }

    let quantity_needed = form
        .quantity_needed
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .and_then(|s| s.parse::<i64>().ok())
        .unwrap_or(1)
        .clamp(1, 999);

    db::add_bring_item(&state.pool, event.id, &name, quantity_needed, false).await?;

    Ok(redirect_to(&format!(
        "/e/{}?msg=item_added#items",
        event.slug
    )))
}

pub async fn calendar_ics(
    State(state): State<AppState>,
    Path(slug): Path<String>,
    headers: HeaderMap,
) -> Result<Response, AppError> {
    let event = load_event_or_404(&state.pool, &slug).await?;
    if !is_host_verified(&headers, &event) && !has_passcode_access(&headers, &event) {
        return Err(AppError::Forbidden(
            "Please unlock this event to download the calendar file.".to_string(),
        ));
    }

    let body = util::build_ics(&event, &state.config.base_url);
    let disposition = format!("attachment; filename=\"gather-{}.ics\"", event.slug);

    Ok((
        [
            (
                header::CONTENT_TYPE,
                "text/calendar; charset=utf-8".to_string(),
            ),
            (header::CONTENT_DISPOSITION, disposition),
            (header::CACHE_CONTROL, "no-store".to_string()),
        ],
        body,
    )
        .into_response())
}

pub async fn qr_svg(
    State(state): State<AppState>,
    Path(slug): Path<String>,
    headers: HeaderMap,
) -> Result<Response, AppError> {
    let event = load_event_or_404(&state.pool, &slug).await?;
    if !is_host_verified(&headers, &event) && !has_passcode_access(&headers, &event) {
        return Err(AppError::Forbidden(
            "Please unlock this event to view its QR code.".to_string(),
        ));
    }

    let url = format!("{}/e/{}", state.config.base_url, event.slug);
    let svg = util::build_qr_svg(&url)?;

    Ok((
        [
            (header::CONTENT_TYPE, "image/svg+xml; charset=utf-8"),
            (header::CACHE_CONTROL, "private, max-age=3600"),
        ],
        svg,
    )
        .into_response())
}

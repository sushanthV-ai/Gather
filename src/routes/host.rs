use askama::Template;
use axum::{
    extract::{Path, Query, State},
    http::{header, HeaderMap},
    response::{Html, IntoResponse, Response},
    Form,
};
use serde::Deserialize;

use crate::{
    db,
    error::AppError,
    models::UpdateEventInput,
    routes::{
        build_recent_cookie_remove, event_cookie_path, flash_from_code, guest_cookie_name,
        host_cookie_name, is_secure_cookie, load_event_or_404, parse_checkbox, parse_optional_cap,
        parse_optional_dt, pass_cookie_name, pass_cookie_value, redirect_to, redirect_with_cookies,
        verified_host_token, ONE_YEAR_SECS, THIRTY_DAYS_SECS,
    },
    state::AppState,
    util,
    views::HostTemplate,
};

#[derive(Debug, Deserialize)]
pub struct HostQuery {
    #[serde(default)]
    pub token: Option<String>,
    #[serde(default)]
    pub msg: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateEventForm {
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub location: String,
    #[serde(default)]
    pub map_url: String,
    #[serde(default)]
    pub host_name: String,
    #[serde(default)]
    pub starts_at: Option<String>,
    #[serde(default)]
    pub ends_at: Option<String>,
    #[serde(default)]
    pub rsvp_deadline: Option<String>,
    #[serde(default)]
    pub headcount_cap: Option<String>,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub theme: String,
    #[serde(default)]
    pub passcode_action: String,
    #[serde(default)]
    pub new_passcode: Option<String>,
    #[serde(default)]
    pub hide_guest_list: Option<String>,
    #[serde(default)]
    pub allow_guest_items: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct AddSlotForm {
    #[serde(default)]
    pub starts_at: String,
    #[serde(default)]
    pub ends_at: Option<String>,
    #[serde(default)]
    pub label: String,
}

#[derive(Debug, Deserialize)]
pub struct AddHostItemForm {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub quantity_needed: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct AddUpdateForm {
    #[serde(default)]
    pub message: String,
}

fn require_host(headers: &HeaderMap, event: &crate::models::Event) -> Result<String, AppError> {
    verified_host_token(headers, event).ok_or_else(|| {
        AppError::Unauthorized(
            "Host access required. Open this event using your private host link.".to_string(),
        )
    })
}

pub async fn host_dashboard(
    State(state): State<AppState>,
    Path(slug): Path<String>,
    Query(query): Query<HostQuery>,
    headers: HeaderMap,
) -> Result<Response, AppError> {
    let event = load_event_or_404(&state.pool, &slug).await?;

    if let Some(raw_token) = query
        .token
        .as_deref()
        .map(str::trim)
        .filter(|t| !t.is_empty())
    {
        if !util::verify_token(raw_token, &event.host_token_hash) {
            return Err(AppError::Unauthorized(
                "Invalid host link token.".to_string(),
            ));
        }

        let secure = is_secure_cookie(&state.config.base_url);
        let cookie = util::build_cookie(
            &host_cookie_name(&event.slug),
            raw_token,
            &event_cookie_path(&event.slug),
            ONE_YEAR_SECS,
            secure,
        );
        return redirect_with_cookies(&format!("/e/{}/host", event.slug), vec![cookie]);
    }

    let raw_host_token = require_host(&headers, &event)?;

    let rsvps = db::list_rsvps(&state.pool, event.id).await?;
    let summary = db::summarize_rsvps(&rsvps);

    let slots = db::list_poll_slots(&state.pool, event.id).await?;
    let votes = db::list_poll_votes(&state.pool, event.id).await?;
    let (poll_slots, poll_rows) = db::build_poll_matrix(&slots, &votes);

    let items = db::list_bring_items_with_claims(&state.pool, event.id, None).await?;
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

    let guest_url = format!("{}/e/{}", state.config.base_url, event.slug);
    let host_secret_url = format!(
        "{}/e/{}/host?token={}",
        state.config.base_url, event.slug, raw_host_token
    );

    let (flash, flash_is_error) = flash_from_code(query.msg.as_deref());

    let tmpl = HostTemplate {
        theme: event.theme.clone(),
        event,
        base_url: state.config.base_url.clone(),
        guest_url,
        host_secret_url,
        display_starts_at,
        display_ends_at,
        summary,
        rsvps,
        poll_slots,
        poll_rows,
        items,
        updates,
        flash,
        flash_is_error,
    };

    Ok(Html(tmpl.render()?).into_response())
}

pub async fn update_event(
    State(state): State<AppState>,
    Path(slug): Path<String>,
    headers: HeaderMap,
    Form(form): Form<UpdateEventForm>,
) -> Result<Response, AppError> {
    let event = load_event_or_404(&state.pool, &slug).await?;
    require_host(&headers, &event)?;

    let title = util::sanitize_text(&form.title, 120);
    if title.is_empty() {
        return Ok(redirect_to(&format!(
            "/e/{}/host?msg=invalid_input",
            event.slug
        )));
    }

    let status = if form.status.trim() == "closed" {
        "closed".to_string()
    } else {
        "open".to_string()
    };

    let new_passcode_hash_owned: Option<String>;
    let passcode_update: Option<Option<&str>> = match form.passcode_action.trim() {
        "clear" => Some(None),
        "set" => {
            let candidate = form
                .new_passcode
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty());
            match candidate {
                Some(pass) => {
                    new_passcode_hash_owned = Some(util::hash_passcode(pass)?);
                    Some(new_passcode_hash_owned.as_deref())
                }
                None => {
                    return Ok(redirect_to(&format!(
                        "/e/{}/host?msg=passcode_empty",
                        event.slug
                    )));
                }
            }
        }
        _ => None,
    };

    let input = UpdateEventInput {
        title,
        description: util::sanitize_text(&form.description, 4000),
        location: util::sanitize_text(&form.location, 200),
        map_url: util::sanitize_url(&form.map_url),
        host_name: util::sanitize_text(&form.host_name, 80),
        status,
        starts_at: parse_optional_dt(form.starts_at.as_deref()),
        ends_at: parse_optional_dt(form.ends_at.as_deref()),
        rsvp_deadline: parse_optional_dt(form.rsvp_deadline.as_deref()),
        headcount_cap: parse_optional_cap(form.headcount_cap.as_deref()),
        hide_guest_list: parse_checkbox(form.hide_guest_list.as_deref()),
        allow_guest_items: parse_checkbox(form.allow_guest_items.as_deref()),
        theme: util::sanitize_theme(&form.theme),
    };

    let updated = db::update_event(&state.pool, event.id, &input, passcode_update).await?;

    let target = format!("/e/{}/host?msg=event_updated", event.slug);
    let secure = is_secure_cookie(&state.config.base_url);
    match form.passcode_action.trim() {
        "set" => {
            if let Some(ref hash) = updated.passcode_hash {
                let cookie = util::build_cookie(
                    &pass_cookie_name(&event.slug),
                    &pass_cookie_value(&event.slug, hash),
                    &event_cookie_path(&event.slug),
                    THIRTY_DAYS_SECS,
                    secure,
                );
                return redirect_with_cookies(&target, vec![cookie]);
            }
        }
        "clear" => {
            let cookie = util::build_cookie(
                &pass_cookie_name(&event.slug),
                "",
                &event_cookie_path(&event.slug),
                0,
                secure,
            );
            return redirect_with_cookies(&target, vec![cookie]);
        }
        _ => {}
    }

    Ok(redirect_to(&target))
}

pub async fn add_slot(
    State(state): State<AppState>,
    Path(slug): Path<String>,
    headers: HeaderMap,
    Form(form): Form<AddSlotForm>,
) -> Result<Response, AppError> {
    let event = load_event_or_404(&state.pool, &slug).await?;
    require_host(&headers, &event)?;

    let starts_at = util::sanitize_text(&form.starts_at, 64);
    if starts_at.is_empty() {
        return Ok(redirect_to(&format!(
            "/e/{}/host?msg=slot_required",
            event.slug
        )));
    }
    let ends_at = parse_optional_dt(form.ends_at.as_deref());
    let label = util::sanitize_text(&form.label, 120);

    db::add_poll_slot(
        &state.pool,
        event.id,
        &starts_at,
        ends_at.as_deref(),
        &label,
    )
    .await?;

    Ok(redirect_to(&format!(
        "/e/{}/host?msg=slot_added",
        event.slug
    )))
}

pub async fn delete_slot(
    State(state): State<AppState>,
    Path((slug, slot_id)): Path<(String, i64)>,
    headers: HeaderMap,
) -> Result<Response, AppError> {
    let event = load_event_or_404(&state.pool, &slug).await?;
    require_host(&headers, &event)?;

    db::delete_poll_slot(&state.pool, event.id, slot_id).await?;

    Ok(redirect_to(&format!(
        "/e/{}/host?msg=slot_deleted",
        event.slug
    )))
}

pub async fn lock_slot(
    State(state): State<AppState>,
    Path((slug, slot_id)): Path<(String, i64)>,
    headers: HeaderMap,
) -> Result<Response, AppError> {
    let event = load_event_or_404(&state.pool, &slug).await?;
    require_host(&headers, &event)?;

    db::lock_poll_slot(&state.pool, event.id, slot_id).await?;

    Ok(redirect_to(&format!(
        "/e/{}/host?msg=slot_locked",
        event.slug
    )))
}

pub async fn add_item(
    State(state): State<AppState>,
    Path(slug): Path<String>,
    headers: HeaderMap,
    Form(form): Form<AddHostItemForm>,
) -> Result<Response, AppError> {
    let event = load_event_or_404(&state.pool, &slug).await?;
    require_host(&headers, &event)?;

    let name = util::sanitize_text(&form.name, 120);
    if name.is_empty() {
        return Ok(redirect_to(&format!(
            "/e/{}/host?msg=item_required",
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

    db::add_bring_item(&state.pool, event.id, &name, quantity_needed, true).await?;

    Ok(redirect_to(&format!(
        "/e/{}/host?msg=host_item_added",
        event.slug
    )))
}

pub async fn delete_item(
    State(state): State<AppState>,
    Path((slug, item_id)): Path<(String, i64)>,
    headers: HeaderMap,
) -> Result<Response, AppError> {
    let event = load_event_or_404(&state.pool, &slug).await?;
    require_host(&headers, &event)?;

    db::delete_bring_item(&state.pool, event.id, item_id).await?;

    Ok(redirect_to(&format!(
        "/e/{}/host?msg=host_item_deleted",
        event.slug
    )))
}

pub async fn delete_rsvp(
    State(state): State<AppState>,
    Path((slug, rsvp_id)): Path<(String, i64)>,
    headers: HeaderMap,
) -> Result<Response, AppError> {
    let event = load_event_or_404(&state.pool, &slug).await?;
    require_host(&headers, &event)?;

    db::delete_rsvp(&state.pool, event.id, rsvp_id).await?;

    Ok(redirect_to(&format!(
        "/e/{}/host?msg=rsvp_deleted",
        event.slug
    )))
}

pub async fn promote_rsvp(
    State(state): State<AppState>,
    Path((slug, rsvp_id)): Path<(String, i64)>,
    headers: HeaderMap,
) -> Result<Response, AppError> {
    let event = load_event_or_404(&state.pool, &slug).await?;
    require_host(&headers, &event)?;

    db::promote_rsvp(&state.pool, event.id, rsvp_id).await?;

    Ok(redirect_to(&format!(
        "/e/{}/host?msg=rsvp_promoted",
        event.slug
    )))
}

pub async fn add_update(
    State(state): State<AppState>,
    Path(slug): Path<String>,
    headers: HeaderMap,
    Form(form): Form<AddUpdateForm>,
) -> Result<Response, AppError> {
    let event = load_event_or_404(&state.pool, &slug).await?;
    require_host(&headers, &event)?;

    let message = util::sanitize_text(&form.message, 1000);
    if message.is_empty() {
        return Ok(redirect_to(&format!(
            "/e/{}/host?msg=update_required",
            event.slug
        )));
    }

    db::add_event_update(&state.pool, event.id, &message).await?;

    Ok(redirect_to(&format!(
        "/e/{}/host?msg=update_added",
        event.slug
    )))
}

pub async fn delete_update(
    State(state): State<AppState>,
    Path((slug, update_id)): Path<(String, i64)>,
    headers: HeaderMap,
) -> Result<Response, AppError> {
    let event = load_event_or_404(&state.pool, &slug).await?;
    require_host(&headers, &event)?;

    db::delete_event_update(&state.pool, event.id, update_id).await?;

    Ok(redirect_to(&format!(
        "/e/{}/host?msg=update_deleted",
        event.slug
    )))
}

pub async fn export_csv(
    State(state): State<AppState>,
    Path(slug): Path<String>,
    headers: HeaderMap,
) -> Result<Response, AppError> {
    let event = load_event_or_404(&state.pool, &slug).await?;
    require_host(&headers, &event)?;

    let rsvps = db::list_rsvps(&state.pool, event.id).await?;
    let csv = util::build_csv(&rsvps);
    let disposition = format!("attachment; filename=\"gather-{}-rsvps.csv\"", event.slug);

    Ok((
        [
            (header::CONTENT_TYPE, "text/csv; charset=utf-8".to_string()),
            (header::CONTENT_DISPOSITION, disposition),
            (header::CACHE_CONTROL, "no-store".to_string()),
        ],
        csv,
    )
        .into_response())
}

pub async fn delete_event(
    State(state): State<AppState>,
    Path(slug): Path<String>,
    headers: HeaderMap,
) -> Result<Response, AppError> {
    let event = load_event_or_404(&state.pool, &slug).await?;
    require_host(&headers, &event)?;

    db::delete_event(&state.pool, event.id).await?;

    let secure = is_secure_cookie(&state.config.base_url);
    let cookie_path = event_cookie_path(&event.slug);
    let cookies = vec![
        util::build_cookie(&host_cookie_name(&event.slug), "", &cookie_path, 0, secure),
        util::build_cookie(&guest_cookie_name(&event.slug), "", &cookie_path, 0, secure),
        util::build_cookie(&pass_cookie_name(&event.slug), "", &cookie_path, 0, secure),
        build_recent_cookie_remove(&headers, &event.slug, secure),
    ];

    redirect_with_cookies("/", cookies)
}

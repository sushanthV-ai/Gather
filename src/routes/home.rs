use askama::Template;
use axum::{
    extract::State,
    http::{header, HeaderMap, StatusCode},
    response::{Html, IntoResponse, Response},
    Form,
};
use serde::Deserialize;

use crate::{
    db,
    error::AppError,
    models::CreateEventInput,
    routes::{
        build_recent_cookie_add, event_cookie_path, host_cookie_name, is_secure_cookie,
        parse_checkbox, parse_optional_cap, parse_optional_dt, parse_recent_slugs,
        pass_cookie_name, pass_cookie_value, redirect_with_cookies, ONE_YEAR_SECS,
        THIRTY_DAYS_SECS,
    },
    state::AppState,
    util,
    views::{HomeTemplate, NewEventTemplate, RecentEventLink},
};

const STYLE_CSS: &str = include_str!("../../static/style.css");
const APP_JS: &str = include_str!("../../static/app.js");

#[derive(Debug, Deserialize)]
pub struct CreateEventForm {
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
    pub mode: String,
    #[serde(default)]
    pub starts_at: Option<String>,
    #[serde(default)]
    pub ends_at: Option<String>,
    #[serde(default)]
    pub rsvp_deadline: Option<String>,
    #[serde(default)]
    pub headcount_cap: Option<String>,
    #[serde(default)]
    pub passcode: Option<String>,
    #[serde(default)]
    pub hide_guest_list: Option<String>,
    #[serde(default)]
    pub allow_guest_items: Option<String>,
    #[serde(default)]
    pub theme: String,
    #[serde(default)]
    pub poll_slots_text: String,
    #[serde(default)]
    pub items_text: String,
}

pub async fn healthz(State(state): State<AppState>) -> impl IntoResponse {
    match db::health_check(&state.pool).await {
        Ok(()) => (StatusCode::OK, "ok"),
        Err(err) => {
            tracing::error!(error = %err, "health check failed");
            (StatusCode::SERVICE_UNAVAILABLE, "db unavailable")
        }
    }
}

pub async fn style_css() -> impl IntoResponse {
    (
        [
            (header::CONTENT_TYPE, "text/css; charset=utf-8"),
            (header::CACHE_CONTROL, "public, max-age=3600"),
        ],
        STYLE_CSS,
    )
}

pub async fn app_js() -> impl IntoResponse {
    (
        [
            (header::CONTENT_TYPE, "text/javascript; charset=utf-8"),
            (header::CACHE_CONTROL, "public, max-age=3600"),
        ],
        APP_JS,
    )
}

pub async fn index(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Html<String>, AppError> {
    let slugs = parse_recent_slugs(&headers);
    let mut recent_events = Vec::new();
    for slug in slugs {
        if let Some(event) = db::get_event_by_slug(&state.pool, &slug).await? {
            recent_events.push(RecentEventLink {
                slug: event.slug,
                title: event.title,
                status: event.status,
            });
        }
    }

    let tmpl = HomeTemplate {
        theme: "terracotta".to_string(),
        recent_events,
    };
    Ok(Html(tmpl.render()?))
}

pub async fn new_event_form() -> Result<Html<String>, AppError> {
    let tmpl = NewEventTemplate {
        theme: "terracotta".to_string(),
        error: None,
    };
    Ok(Html(tmpl.render()?))
}

fn render_new_error(theme: String, message: &str) -> Result<Response, AppError> {
    let tmpl = NewEventTemplate {
        theme,
        error: Some(message.to_string()),
    };
    Ok((StatusCode::BAD_REQUEST, Html(tmpl.render()?)).into_response())
}

pub async fn create_event(
    State(state): State<AppState>,
    headers: HeaderMap,
    Form(form): Form<CreateEventForm>,
) -> Result<Response, AppError> {
    let theme = util::sanitize_theme(&form.theme);
    let title = util::sanitize_text(&form.title, 120);
    if title.is_empty() {
        return render_new_error(theme, "Please give your event a title.");
    }

    let mode = if form.mode.trim() == "poll" {
        "poll".to_string()
    } else {
        "fixed".to_string()
    };

    let poll_slots = util::parse_slot_lines(&form.poll_slots_text);
    if mode == "poll" && poll_slots.is_empty() {
        return render_new_error(
            theme,
            "Add at least one date option when creating a date poll.",
        );
    }

    let starts_at = if mode == "fixed" {
        parse_optional_dt(form.starts_at.as_deref())
    } else {
        None
    };
    let ends_at = if mode == "fixed" {
        parse_optional_dt(form.ends_at.as_deref())
    } else {
        None
    };

    let passcode_plain = form
        .passcode
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let passcode_hash = match passcode_plain {
        Some(p) => Some(util::hash_passcode(p)?),
        None => None,
    };

    let input = CreateEventInput {
        title,
        description: util::sanitize_text(&form.description, 4000),
        location: util::sanitize_text(&form.location, 200),
        map_url: util::sanitize_url(&form.map_url),
        host_name: util::sanitize_text(&form.host_name, 80),
        mode,
        starts_at,
        ends_at,
        rsvp_deadline: parse_optional_dt(form.rsvp_deadline.as_deref()),
        headcount_cap: parse_optional_cap(form.headcount_cap.as_deref()),
        hide_guest_list: parse_checkbox(form.hide_guest_list.as_deref()),
        allow_guest_items: parse_checkbox(form.allow_guest_items.as_deref()),
        theme,
    };

    let mut slug = util::generate_slug();
    for _ in 0..5 {
        if db::get_event_by_slug(&state.pool, &slug).await?.is_none() {
            break;
        }
        slug = util::generate_slug();
    }

    let host_token = util::generate_host_token();
    let host_token_hash = util::hash_token(&host_token);

    let event = db::create_event(
        &state.pool,
        &input,
        &slug,
        &host_token_hash,
        passcode_hash.as_deref(),
    )
    .await?;

    for (slot_start, slot_end, slot_label) in poll_slots {
        db::add_poll_slot(
            &state.pool,
            event.id,
            &slot_start,
            slot_end.as_deref(),
            &slot_label,
        )
        .await?;
    }

    for (item_name, qty) in util::parse_item_lines(&form.items_text) {
        db::add_bring_item(&state.pool, event.id, &item_name, qty, true).await?;
    }

    let secure = is_secure_cookie(&state.config.base_url);
    let cookie_path = event_cookie_path(&event.slug);

    let mut cookies = vec![
        util::build_cookie(
            &host_cookie_name(&event.slug),
            &host_token,
            &cookie_path,
            ONE_YEAR_SECS,
            secure,
        ),
        build_recent_cookie_add(&headers, &event.slug, secure),
    ];

    if let Some(ref hash) = event.passcode_hash {
        cookies.push(util::build_cookie(
            &pass_cookie_name(&event.slug),
            &pass_cookie_value(&event.slug, hash),
            &cookie_path,
            THIRTY_DAYS_SECS,
            secure,
        ));
    }

    redirect_with_cookies(&format!("/e/{}/host", event.slug), cookies)
}

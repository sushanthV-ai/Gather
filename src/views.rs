use askama::Template;

use crate::models::{
    BringItemView, Event, EventUpdate, PollSlotView, PollVoterRow, Rsvp, RsvpSummary,
};

#[derive(Debug, Clone)]
pub struct RecentEventLink {
    pub slug: String,
    pub title: String,
    pub status: String,
}

#[derive(Template)]
#[template(path = "home.html")]
pub struct HomeTemplate {
    pub theme: String,
    pub recent_events: Vec<RecentEventLink>,
}

#[derive(Template)]
#[template(path = "new.html")]
pub struct NewEventTemplate {
    pub theme: String,
    pub error: Option<String>,
}

#[derive(Template)]
#[template(path = "unlock.html")]
pub struct UnlockTemplate {
    pub theme: String,
    pub slug: String,
    pub title: String,
    pub host_name: String,
    pub error: Option<String>,
}

#[derive(Template)]
#[template(path = "event.html")]
pub struct EventTemplate {
    pub theme: String,
    pub event: Event,
    pub base_url: String,
    pub guest_url: String,
    pub display_starts_at: String,
    pub display_ends_at: String,
    pub display_deadline: String,
    pub is_closed: bool,
    pub deadline_passed: bool,
    pub is_full: bool,
    pub cap_percent: i64,
    pub has_calendar: bool,
    pub summary: RsvpSummary,
    pub rsvps: Vec<Rsvp>,
    pub my_rsvp: Option<Rsvp>,
    pub my_edit_url: Option<String>,
    pub poll_slots: Vec<PollSlotView>,
    pub poll_rows: Vec<PollVoterRow>,
    pub my_voter_name: String,
    pub items: Vec<BringItemView>,
    pub updates: Vec<EventUpdate>,
    pub flash: Option<String>,
    pub flash_is_error: bool,
    pub is_host: bool,
}

#[derive(Template)]
#[template(path = "host.html")]
pub struct HostTemplate {
    pub theme: String,
    pub event: Event,
    pub base_url: String,
    pub guest_url: String,
    pub host_secret_url: String,
    pub display_starts_at: String,
    pub display_ends_at: String,
    pub summary: RsvpSummary,
    pub rsvps: Vec<Rsvp>,
    pub poll_slots: Vec<PollSlotView>,
    pub poll_rows: Vec<PollVoterRow>,
    pub items: Vec<BringItemView>,
    pub updates: Vec<EventUpdate>,
    pub flash: Option<String>,
    pub flash_is_error: bool,
}

#[derive(Template)]
#[template(path = "error.html")]
pub struct ErrorTemplate {
    pub theme: String,
    pub status_code: u16,
    pub heading: String,
    pub message: String,
}

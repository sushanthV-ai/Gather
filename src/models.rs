use serde::{Deserialize, Serialize};
use sqlx::FromRow;

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct Event {
    pub id: i64,
    pub slug: String,
    pub host_token_hash: String,
    pub title: String,
    pub description: String,
    pub location: String,
    pub map_url: String,
    pub host_name: String,
    pub mode: String,
    pub status: String,
    pub starts_at: Option<String>,
    pub ends_at: Option<String>,
    pub rsvp_deadline: Option<String>,
    pub headcount_cap: Option<i64>,
    pub passcode_hash: Option<String>,
    pub hide_guest_list: bool,
    pub allow_guest_items: bool,
    pub theme: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct PollSlot {
    pub id: i64,
    pub event_id: i64,
    pub label: String,
    pub starts_at: String,
    pub ends_at: Option<String>,
    pub is_locked: bool,
    pub sort_order: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct PollVote {
    pub id: i64,
    pub event_id: i64,
    pub slot_id: i64,
    pub voter_token_hash: String,
    pub voter_name: String,
    pub choice: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct Rsvp {
    pub id: i64,
    pub event_id: i64,
    pub edit_token_hash: String,
    pub name: String,
    pub status: String,
    pub guest_count: i64,
    pub note: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct BringItem {
    pub id: i64,
    pub event_id: i64,
    pub name: String,
    pub quantity_needed: i64,
    pub created_by_host: bool,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct ItemClaim {
    pub id: i64,
    pub item_id: i64,
    pub event_id: i64,
    pub claimer_token_hash: String,
    pub claimer_name: String,
    pub quantity: i64,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct EventUpdate {
    pub id: i64,
    pub event_id: i64,
    pub message: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RsvpSummary {
    pub going_people: i64,
    pub going_responses: i64,
    pub maybe_responses: i64,
    pub no_responses: i64,
    pub waitlist_responses: i64,
    pub waitlist_people: i64,
    pub total_responses: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PollSlotView {
    pub slot: PollSlot,
    pub yes_count: usize,
    pub maybe_count: usize,
    pub no_count: usize,
    pub is_winner: bool,
    pub display_starts_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PollVoterRow {
    pub voter_name: String,
    pub choices: Vec<String>,
    pub is_me: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BringItemView {
    pub item: BringItem,
    pub claimed_qty: i64,
    pub remaining_qty: i64,
    pub is_full: bool,
    pub claims: Vec<ItemClaim>,
    pub my_claim_qty: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateEventInput {
    pub title: String,
    pub description: String,
    pub location: String,
    pub map_url: String,
    pub host_name: String,
    pub mode: String,
    pub starts_at: Option<String>,
    pub ends_at: Option<String>,
    pub rsvp_deadline: Option<String>,
    pub headcount_cap: Option<i64>,
    pub hide_guest_list: bool,
    pub allow_guest_items: bool,
    pub theme: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateEventInput {
    pub title: String,
    pub description: String,
    pub location: String,
    pub map_url: String,
    pub host_name: String,
    pub status: String,
    pub starts_at: Option<String>,
    pub ends_at: Option<String>,
    pub rsvp_deadline: Option<String>,
    pub headcount_cap: Option<i64>,
    pub hide_guest_list: bool,
    pub allow_guest_items: bool,
    pub theme: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpsertRsvpInput {
    pub name: String,
    pub status: String,
    pub guest_count: i64,
    pub note: String,
}

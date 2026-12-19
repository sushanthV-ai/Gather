use std::{
    collections::{BTreeMap, HashMap},
    str::FromStr,
    time::Duration,
};

use sqlx::{
    sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions},
    SqlitePool,
};

use crate::{
    error::AppError,
    models::{
        BringItem, BringItemView, CreateEventInput, Event, EventUpdate, ItemClaim, PollSlot,
        PollSlotView, PollVote, PollVoterRow, Rsvp, RsvpSummary, UpdateEventInput, UpsertRsvpInput,
    },
    util::{format_display_dt, now_iso},
};

pub async fn init_pool(database_url: &str) -> Result<SqlitePool, AppError> {
    let is_memory = database_url.contains(":memory:") || database_url.contains("mode=memory");
    let mut options = SqliteConnectOptions::from_str(database_url)
        .map_err(|e| AppError::Internal(format!("invalid database URL: {e}")))?
        .create_if_missing(true)
        .foreign_keys(true)
        .busy_timeout(Duration::from_secs(5));

    if !is_memory {
        options = options.journal_mode(SqliteJournalMode::Wal);
    }

    let pool = SqlitePoolOptions::new()
        .max_connections(if is_memory { 1 } else { 8 })
        .connect_with(options)
        .await?;

    sqlx::raw_sql(include_str!("../migrations/001_init.sql"))
        .execute(&pool)
        .await?;

    Ok(pool)
}

pub async fn health_check(pool: &SqlitePool) -> Result<(), AppError> {
    sqlx::query("SELECT 1").execute(pool).await?;
    Ok(())
}

pub async fn create_event(
    pool: &SqlitePool,
    input: &CreateEventInput,
    slug: &str,
    host_token_hash: &str,
    passcode_hash: Option<&str>,
) -> Result<Event, AppError> {
    let now = now_iso();
    let mode = if input.mode == "poll" {
        "poll"
    } else {
        "fixed"
    };

    let row = sqlx::query_as::<_, Event>(
        r#"
        INSERT INTO events (
            slug, host_token_hash, title, description, location, map_url, host_name,
            mode, status, starts_at, ends_at, rsvp_deadline, headcount_cap,
            passcode_hash, hide_guest_list, allow_guest_items, theme, created_at, updated_at
        )
        VALUES (?, ?, ?, ?, ?, ?, ?, ?, 'open', ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
        RETURNING *
        "#,
    )
    .bind(slug)
    .bind(host_token_hash)
    .bind(&input.title)
    .bind(&input.description)
    .bind(&input.location)
    .bind(&input.map_url)
    .bind(&input.host_name)
    .bind(mode)
    .bind(&input.starts_at)
    .bind(&input.ends_at)
    .bind(&input.rsvp_deadline)
    .bind(input.headcount_cap)
    .bind(passcode_hash)
    .bind(input.hide_guest_list)
    .bind(input.allow_guest_items)
    .bind(&input.theme)
    .bind(&now)
    .bind(&now)
    .fetch_one(pool)
    .await?;

    Ok(row)
}

pub async fn get_event_by_slug(pool: &SqlitePool, slug: &str) -> Result<Option<Event>, AppError> {
    let event = sqlx::query_as::<_, Event>("SELECT * FROM events WHERE slug = ?")
        .bind(slug)
        .fetch_optional(pool)
        .await?;
    Ok(event)
}

pub async fn update_event(
    pool: &SqlitePool,
    event_id: i64,
    input: &UpdateEventInput,
    passcode_hash_update: Option<Option<&str>>,
) -> Result<Event, AppError> {
    let now = now_iso();
    let status = if input.status == "closed" {
        "closed"
    } else {
        "open"
    };

    let row = match passcode_hash_update {
        Some(new_passcode_hash) => {
            sqlx::query_as::<_, Event>(
                r#"
                UPDATE events
                SET title = ?, description = ?, location = ?, map_url = ?, host_name = ?,
                    status = ?, starts_at = ?, ends_at = ?, rsvp_deadline = ?, headcount_cap = ?,
                    passcode_hash = ?, hide_guest_list = ?, allow_guest_items = ?, theme = ?,
                    updated_at = ?
                WHERE id = ?
                RETURNING *
                "#,
            )
            .bind(&input.title)
            .bind(&input.description)
            .bind(&input.location)
            .bind(&input.map_url)
            .bind(&input.host_name)
            .bind(status)
            .bind(&input.starts_at)
            .bind(&input.ends_at)
            .bind(&input.rsvp_deadline)
            .bind(input.headcount_cap)
            .bind(new_passcode_hash)
            .bind(input.hide_guest_list)
            .bind(input.allow_guest_items)
            .bind(&input.theme)
            .bind(&now)
            .bind(event_id)
            .fetch_optional(pool)
            .await?
        }
        None => {
            sqlx::query_as::<_, Event>(
                r#"
                UPDATE events
                SET title = ?, description = ?, location = ?, map_url = ?, host_name = ?,
                    status = ?, starts_at = ?, ends_at = ?, rsvp_deadline = ?, headcount_cap = ?,
                    hide_guest_list = ?, allow_guest_items = ?, theme = ?, updated_at = ?
                WHERE id = ?
                RETURNING *
                "#,
            )
            .bind(&input.title)
            .bind(&input.description)
            .bind(&input.location)
            .bind(&input.map_url)
            .bind(&input.host_name)
            .bind(status)
            .bind(&input.starts_at)
            .bind(&input.ends_at)
            .bind(&input.rsvp_deadline)
            .bind(input.headcount_cap)
            .bind(input.hide_guest_list)
            .bind(input.allow_guest_items)
            .bind(&input.theme)
            .bind(&now)
            .bind(event_id)
            .fetch_optional(pool)
            .await?
        }
    };

    row.ok_or_else(|| AppError::NotFound("Event not found.".to_string()))
}

pub async fn delete_event(pool: &SqlitePool, event_id: i64) -> Result<(), AppError> {
    let result = sqlx::query("DELETE FROM events WHERE id = ?")
        .bind(event_id)
        .execute(pool)
        .await?;
    if result.rows_affected() == 0 {
        return Err(AppError::NotFound("Event not found.".to_string()));
    }
    Ok(())
}

pub async fn list_poll_slots(pool: &SqlitePool, event_id: i64) -> Result<Vec<PollSlot>, AppError> {
    let slots = sqlx::query_as::<_, PollSlot>(
        "SELECT * FROM poll_slots WHERE event_id = ? ORDER BY sort_order ASC, id ASC",
    )
    .bind(event_id)
    .fetch_all(pool)
    .await?;
    Ok(slots)
}

pub async fn add_poll_slot(
    pool: &SqlitePool,
    event_id: i64,
    starts_at: &str,
    ends_at: Option<&str>,
    label: &str,
) -> Result<PollSlot, AppError> {
    let next_order: i64 = sqlx::query_scalar(
        "SELECT COALESCE(MAX(sort_order), -1) + 1 FROM poll_slots WHERE event_id = ?",
    )
    .bind(event_id)
    .fetch_one(pool)
    .await?;

    let slot = sqlx::query_as::<_, PollSlot>(
        r#"
        INSERT INTO poll_slots (event_id, label, starts_at, ends_at, is_locked, sort_order)
        VALUES (?, ?, ?, ?, 0, ?)
        RETURNING *
        "#,
    )
    .bind(event_id)
    .bind(label)
    .bind(starts_at)
    .bind(ends_at)
    .bind(next_order)
    .fetch_one(pool)
    .await?;

    Ok(slot)
}

pub async fn delete_poll_slot(
    pool: &SqlitePool,
    event_id: i64,
    slot_id: i64,
) -> Result<(), AppError> {
    sqlx::query("DELETE FROM poll_slots WHERE id = ? AND event_id = ?")
        .bind(slot_id)
        .bind(event_id)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn lock_poll_slot(
    pool: &SqlitePool,
    event_id: i64,
    slot_id: i64,
) -> Result<PollSlot, AppError> {
    let mut tx = pool.begin().await?;

    let exists =
        sqlx::query_as::<_, PollSlot>("SELECT * FROM poll_slots WHERE id = ? AND event_id = ?")
            .bind(slot_id)
            .bind(event_id)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or_else(|| AppError::NotFound("Poll slot not found.".to_string()))?;

    sqlx::query("UPDATE poll_slots SET is_locked = 0 WHERE event_id = ?")
        .bind(event_id)
        .execute(&mut *tx)
        .await?;

    let locked = sqlx::query_as::<_, PollSlot>(
        "UPDATE poll_slots SET is_locked = 1 WHERE id = ? AND event_id = ? RETURNING *",
    )
    .bind(slot_id)
    .bind(event_id)
    .fetch_one(&mut *tx)
    .await?;

    let now = now_iso();
    sqlx::query(
        r#"
        UPDATE events
        SET mode = 'fixed', starts_at = ?, ends_at = ?, updated_at = ?
        WHERE id = ?
        "#,
    )
    .bind(&exists.starts_at)
    .bind(&exists.ends_at)
    .bind(&now)
    .bind(event_id)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(locked)
}

pub async fn list_poll_votes(pool: &SqlitePool, event_id: i64) -> Result<Vec<PollVote>, AppError> {
    let votes = sqlx::query_as::<_, PollVote>(
        "SELECT * FROM poll_votes WHERE event_id = ? ORDER BY updated_at ASC, id ASC",
    )
    .bind(event_id)
    .fetch_all(pool)
    .await?;
    Ok(votes)
}

pub async fn upsert_poll_votes(
    pool: &SqlitePool,
    event_id: i64,
    voter_token_hash: &str,
    voter_name: &str,
    choices: &[(i64, String)],
) -> Result<(), AppError> {
    let mut tx = pool.begin().await?;
    let now = now_iso();

    for (slot_id, raw_choice) in choices {
        let choice = match raw_choice.as_str() {
            "yes" | "maybe" | "no" => raw_choice.as_str(),
            _ => continue,
        };

        let belongs: Option<i64> =
            sqlx::query_scalar("SELECT id FROM poll_slots WHERE id = ? AND event_id = ?")
                .bind(*slot_id)
                .bind(event_id)
                .fetch_optional(&mut *tx)
                .await?;

        if belongs.is_none() {
            continue;
        }

        sqlx::query(
            r#"
            INSERT INTO poll_votes (event_id, slot_id, voter_token_hash, voter_name, choice, updated_at)
            VALUES (?, ?, ?, ?, ?, ?)
            ON CONFLICT(slot_id, voter_token_hash) DO UPDATE SET
                voter_name = excluded.voter_name,
                choice = excluded.choice,
                updated_at = excluded.updated_at
            "#,
        )
        .bind(event_id)
        .bind(*slot_id)
        .bind(voter_token_hash)
        .bind(voter_name)
        .bind(choice)
        .bind(&now)
        .execute(&mut *tx)
        .await?;
    }

    sqlx::query(
        "UPDATE poll_votes SET voter_name = ?, updated_at = ? WHERE event_id = ? AND voter_token_hash = ?",
    )
    .bind(voter_name)
    .bind(&now)
    .bind(event_id)
    .bind(voter_token_hash)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(())
}

pub fn build_poll_matrix(
    slots: &[PollSlot],
    votes: &[PollVote],
) -> (Vec<PollSlotView>, Vec<PollVoterRow>) {
    build_poll_matrix_for_viewer(slots, votes, None)
}

pub fn build_poll_matrix_for_viewer(
    slots: &[PollSlot],
    votes: &[PollVote],
    viewer_token_hash: Option<&str>,
) -> (Vec<PollSlotView>, Vec<PollVoterRow>) {
    let mut slot_counts: HashMap<i64, (usize, usize, usize)> = HashMap::new();
    let mut voter_map: BTreeMap<String, (String, HashMap<i64, String>)> = BTreeMap::new();

    for vote in votes {
        let counts = slot_counts.entry(vote.slot_id).or_insert((0, 0, 0));
        match vote.choice.as_str() {
            "yes" => counts.0 += 1,
            "maybe" => counts.1 += 1,
            "no" => counts.2 += 1,
            _ => {}
        }

        let entry = voter_map
            .entry(vote.voter_token_hash.clone())
            .or_insert_with(|| (vote.voter_name.clone(), HashMap::new()));
        entry.0 = vote.voter_name.clone();
        entry.1.insert(vote.slot_id, vote.choice.clone());
    }

    let best_score = slots
        .iter()
        .map(|s| {
            let (yes, maybe, _) = slot_counts.get(&s.id).copied().unwrap_or((0, 0, 0));
            (yes, maybe)
        })
        .max()
        .unwrap_or((0, 0));

    let has_winner = best_score.0 > 0 || best_score.1 > 0;

    let slot_views = slots
        .iter()
        .map(|slot| {
            let (yes_count, maybe_count, no_count) =
                slot_counts.get(&slot.id).copied().unwrap_or((0, 0, 0));
            let is_winner =
                slot.is_locked || (has_winner && (yes_count, maybe_count) == best_score);
            PollSlotView {
                slot: slot.clone(),
                yes_count,
                maybe_count,
                no_count,
                is_winner,
                display_starts_at: format_display_dt(&slot.starts_at),
            }
        })
        .collect();

    let mut voter_rows: Vec<PollVoterRow> = voter_map
        .into_iter()
        .map(|(token_hash, (voter_name, choice_map))| {
            let choices = slots
                .iter()
                .map(|s| choice_map.get(&s.id).cloned().unwrap_or_default())
                .collect();
            let is_me = viewer_token_hash.is_some_and(|v| v == token_hash);
            PollVoterRow {
                voter_name,
                choices,
                is_me,
            }
        })
        .collect();

    voter_rows.sort_by(|a, b| {
        b.is_me.cmp(&a.is_me).then_with(|| {
            a.voter_name
                .to_lowercase()
                .cmp(&b.voter_name.to_lowercase())
        })
    });

    (slot_views, voter_rows)
}

pub async fn list_rsvps(pool: &SqlitePool, event_id: i64) -> Result<Vec<Rsvp>, AppError> {
    let rsvps = sqlx::query_as::<_, Rsvp>(
        r#"
        SELECT * FROM rsvps
        WHERE event_id = ?
        ORDER BY
            CASE status
                WHEN 'going' THEN 0
                WHEN 'maybe' THEN 1
                WHEN 'waitlist' THEN 2
                WHEN 'no' THEN 3
                ELSE 4
            END,
            created_at ASC,
            id ASC
        "#,
    )
    .bind(event_id)
    .fetch_all(pool)
    .await?;
    Ok(rsvps)
}

pub async fn get_rsvp_by_token_hash(
    pool: &SqlitePool,
    event_id: i64,
    edit_token_hash: &str,
) -> Result<Option<Rsvp>, AppError> {
    let rsvp =
        sqlx::query_as::<_, Rsvp>("SELECT * FROM rsvps WHERE event_id = ? AND edit_token_hash = ?")
            .bind(event_id)
            .bind(edit_token_hash)
            .fetch_optional(pool)
            .await?;
    Ok(rsvp)
}

pub async fn upsert_rsvp(
    pool: &SqlitePool,
    event: &Event,
    edit_token_hash: &str,
    input: &UpsertRsvpInput,
) -> Result<Rsvp, AppError> {
    let mut tx = pool.begin().await?;
    let now = now_iso();

    let requested_status = match input.status.as_str() {
        "going" | "maybe" | "no" | "waitlist" => input.status.as_str(),
        _ => return Err(AppError::BadRequest("Invalid RSVP status.".to_string())),
    };

    let guest_count = if requested_status == "no" {
        0
    } else {
        input.guest_count.clamp(1, 50)
    };

    let existing =
        sqlx::query_as::<_, Rsvp>("SELECT * FROM rsvps WHERE event_id = ? AND edit_token_hash = ?")
            .bind(event.id)
            .bind(edit_token_hash)
            .fetch_optional(&mut *tx)
            .await?;

    let final_status = if requested_status == "going" {
        if existing
            .as_ref()
            .is_some_and(|prev| prev.status == "going" && guest_count <= prev.guest_count)
        {
            "going"
        } else if let Some(cap) = event.headcount_cap {
            let other_going: i64 = sqlx::query_scalar(
                r#"
                SELECT COALESCE(SUM(guest_count), 0)
                FROM rsvps
                WHERE event_id = ? AND status = 'going' AND edit_token_hash != ?
                "#,
            )
            .bind(event.id)
            .bind(edit_token_hash)
            .fetch_one(&mut *tx)
            .await?;

            if other_going + guest_count > cap {
                "waitlist"
            } else {
                "going"
            }
        } else {
            "going"
        }
    } else {
        requested_status
    };

    let rsvp = if let Some(prev) = existing {
        sqlx::query_as::<_, Rsvp>(
            r#"
            UPDATE rsvps
            SET name = ?, status = ?, guest_count = ?, note = ?, updated_at = ?
            WHERE id = ? AND event_id = ?
            RETURNING *
            "#,
        )
        .bind(&input.name)
        .bind(final_status)
        .bind(guest_count)
        .bind(&input.note)
        .bind(&now)
        .bind(prev.id)
        .bind(event.id)
        .fetch_one(&mut *tx)
        .await?
    } else {
        sqlx::query_as::<_, Rsvp>(
            r#"
            INSERT INTO rsvps (
                event_id, edit_token_hash, name, status, guest_count, note, created_at, updated_at
            )
            VALUES (?, ?, ?, ?, ?, ?, ?, ?)
            RETURNING *
            "#,
        )
        .bind(event.id)
        .bind(edit_token_hash)
        .bind(&input.name)
        .bind(final_status)
        .bind(guest_count)
        .bind(&input.note)
        .bind(&now)
        .bind(&now)
        .fetch_one(&mut *tx)
        .await?
    };

    tx.commit().await?;
    Ok(rsvp)
}

pub async fn delete_rsvp(pool: &SqlitePool, event_id: i64, rsvp_id: i64) -> Result<(), AppError> {
    sqlx::query("DELETE FROM rsvps WHERE id = ? AND event_id = ?")
        .bind(rsvp_id)
        .bind(event_id)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn promote_rsvp(pool: &SqlitePool, event_id: i64, rsvp_id: i64) -> Result<(), AppError> {
    let now = now_iso();
    let result = sqlx::query(
        r#"
        UPDATE rsvps
        SET status = 'going', guest_count = CASE WHEN guest_count < 1 THEN 1 ELSE guest_count END, updated_at = ?
        WHERE id = ? AND event_id = ?
        "#,
    )
    .bind(&now)
    .bind(rsvp_id)
    .bind(event_id)
    .execute(pool)
    .await?;

    if result.rows_affected() == 0 {
        return Err(AppError::NotFound("RSVP not found.".to_string()));
    }
    Ok(())
}

pub fn summarize_rsvps(rsvps: &[Rsvp]) -> RsvpSummary {
    let mut summary = RsvpSummary {
        total_responses: rsvps.len() as i64,
        ..Default::default()
    };

    for r in rsvps {
        match r.status.as_str() {
            "going" => {
                summary.going_responses += 1;
                summary.going_people += r.guest_count.max(0);
            }
            "maybe" => summary.maybe_responses += 1,
            "no" => summary.no_responses += 1,
            "waitlist" => {
                summary.waitlist_responses += 1;
                summary.waitlist_people += r.guest_count.max(0);
            }
            _ => {}
        }
    }

    summary
}

pub async fn list_bring_items_with_claims(
    pool: &SqlitePool,
    event_id: i64,
    viewer_token_hash: Option<&str>,
) -> Result<Vec<BringItemView>, AppError> {
    let items = sqlx::query_as::<_, BringItem>(
        "SELECT * FROM bring_items WHERE event_id = ? ORDER BY id ASC",
    )
    .bind(event_id)
    .fetch_all(pool)
    .await?;

    let claims = sqlx::query_as::<_, ItemClaim>(
        "SELECT * FROM item_claims WHERE event_id = ? ORDER BY created_at ASC, id ASC",
    )
    .bind(event_id)
    .fetch_all(pool)
    .await?;

    let mut claims_by_item: HashMap<i64, Vec<ItemClaim>> = HashMap::new();
    for claim in claims {
        claims_by_item.entry(claim.item_id).or_default().push(claim);
    }

    let views = items
        .into_iter()
        .map(|item| {
            let item_claims = claims_by_item.remove(&item.id).unwrap_or_default();
            let claimed_qty: i64 = item_claims.iter().map(|c| c.quantity.max(0)).sum();
            let remaining_qty = (item.quantity_needed - claimed_qty).max(0);
            let is_full = claimed_qty >= item.quantity_needed;
            let my_claim_qty = viewer_token_hash
                .map(|viewer| {
                    item_claims
                        .iter()
                        .filter(|c| c.claimer_token_hash == viewer)
                        .map(|c| c.quantity.max(0))
                        .sum()
                })
                .unwrap_or(0);

            BringItemView {
                item,
                claimed_qty,
                remaining_qty,
                is_full,
                claims: item_claims,
                my_claim_qty,
            }
        })
        .collect();

    Ok(views)
}

pub async fn add_bring_item(
    pool: &SqlitePool,
    event_id: i64,
    name: &str,
    quantity_needed: i64,
    created_by_host: bool,
) -> Result<BringItem, AppError> {
    let now = now_iso();
    let qty = quantity_needed.clamp(1, 999);

    let item = sqlx::query_as::<_, BringItem>(
        r#"
        INSERT INTO bring_items (event_id, name, quantity_needed, created_by_host, created_at)
        VALUES (?, ?, ?, ?, ?)
        RETURNING *
        "#,
    )
    .bind(event_id)
    .bind(name)
    .bind(qty)
    .bind(created_by_host)
    .bind(&now)
    .fetch_one(pool)
    .await?;

    Ok(item)
}

pub async fn delete_bring_item(
    pool: &SqlitePool,
    event_id: i64,
    item_id: i64,
) -> Result<(), AppError> {
    sqlx::query("DELETE FROM bring_items WHERE id = ? AND event_id = ?")
        .bind(item_id)
        .bind(event_id)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn claim_item(
    pool: &SqlitePool,
    event_id: i64,
    item_id: i64,
    claimer_token_hash: &str,
    claimer_name: &str,
    quantity: i64,
) -> Result<(), AppError> {
    let mut tx = pool.begin().await?;
    let qty = quantity.clamp(1, 999);

    let item =
        sqlx::query_as::<_, BringItem>("SELECT * FROM bring_items WHERE id = ? AND event_id = ?")
            .bind(item_id)
            .bind(event_id)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or_else(|| AppError::NotFound("Item not found.".to_string()))?;

    let other_claimed: i64 = sqlx::query_scalar(
        r#"
        SELECT COALESCE(SUM(quantity), 0)
        FROM item_claims
        WHERE item_id = ? AND event_id = ? AND claimer_token_hash != ?
        "#,
    )
    .bind(item_id)
    .bind(event_id)
    .bind(claimer_token_hash)
    .fetch_one(&mut *tx)
    .await?;

    let remaining = (item.quantity_needed - other_claimed).max(0);
    if remaining == 0 {
        return Err(AppError::Conflict(
            "This item has already been fully claimed.".to_string(),
        ));
    }

    let final_qty = qty.min(remaining);
    let now = now_iso();

    sqlx::query(
        "DELETE FROM item_claims WHERE item_id = ? AND event_id = ? AND claimer_token_hash = ?",
    )
    .bind(item_id)
    .bind(event_id)
    .bind(claimer_token_hash)
    .execute(&mut *tx)
    .await?;

    sqlx::query(
        r#"
        INSERT INTO item_claims (item_id, event_id, claimer_token_hash, claimer_name, quantity, created_at)
        VALUES (?, ?, ?, ?, ?, ?)
        "#,
    )
    .bind(item_id)
    .bind(event_id)
    .bind(claimer_token_hash)
    .bind(claimer_name)
    .bind(final_qty)
    .bind(&now)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(())
}

pub async fn unclaim_item(
    pool: &SqlitePool,
    event_id: i64,
    item_id: i64,
    claimer_token_hash: &str,
) -> Result<(), AppError> {
    sqlx::query(
        "DELETE FROM item_claims WHERE item_id = ? AND event_id = ? AND claimer_token_hash = ?",
    )
    .bind(item_id)
    .bind(event_id)
    .bind(claimer_token_hash)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn list_event_updates(
    pool: &SqlitePool,
    event_id: i64,
) -> Result<Vec<EventUpdate>, AppError> {
    let updates = sqlx::query_as::<_, EventUpdate>(
        "SELECT * FROM event_updates WHERE event_id = ? ORDER BY created_at DESC, id DESC",
    )
    .bind(event_id)
    .fetch_all(pool)
    .await?;
    Ok(updates)
}

pub async fn add_event_update(
    pool: &SqlitePool,
    event_id: i64,
    message: &str,
) -> Result<EventUpdate, AppError> {
    let now = now_iso();
    let update = sqlx::query_as::<_, EventUpdate>(
        r#"
        INSERT INTO event_updates (event_id, message, created_at)
        VALUES (?, ?, ?)
        RETURNING *
        "#,
    )
    .bind(event_id)
    .bind(message)
    .bind(&now)
    .fetch_one(pool)
    .await?;
    Ok(update)
}

pub async fn delete_event_update(
    pool: &SqlitePool,
    event_id: i64,
    update_id: i64,
) -> Result<(), AppError> {
    sqlx::query("DELETE FROM event_updates WHERE id = ? AND event_id = ?")
        .bind(update_id)
        .bind(event_id)
        .execute(pool)
        .await?;
    Ok(())
}

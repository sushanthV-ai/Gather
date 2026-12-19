use gather::{
    db::{
        add_bring_item, add_event_update, add_poll_slot, build_poll_matrix, claim_item,
        create_event, delete_bring_item, delete_event, delete_event_update, delete_poll_slot,
        delete_rsvp, get_event_by_slug, get_rsvp_by_token_hash, health_check, init_pool,
        list_bring_items_with_claims, list_event_updates, list_poll_slots, list_poll_votes,
        list_rsvps, lock_poll_slot, promote_rsvp, summarize_rsvps, unclaim_item, update_event,
        upsert_poll_votes, upsert_rsvp,
    },
    error::AppError,
    models::{CreateEventInput, UpdateEventInput, UpsertRsvpInput},
};

fn base_event_input(mode: &str, headcount_cap: Option<i64>) -> CreateEventInput {
    CreateEventInput {
        title: "Rooftop Supper Club".to_string(),
        description: "Sunset tacos and board games.".to_string(),
        location: "42 Oak Ave".to_string(),
        map_url: "https://maps.example.com/oak".to_string(),
        host_name: "Sam".to_string(),
        mode: mode.to_string(),
        starts_at: if mode == "fixed" {
            Some("2026-12-26T18:00".to_string())
        } else {
            None
        },
        ends_at: if mode == "fixed" {
            Some("2026-12-26T21:00".to_string())
        } else {
            None
        },
        rsvp_deadline: None,
        headcount_cap,
        hide_guest_list: false,
        allow_guest_items: true,
        theme: "terracotta".to_string(),
    }
}

#[tokio::test]
async fn create_fetch_update_and_health_check_event() {
    let pool = init_pool("sqlite::memory:")
        .await
        .expect("init_pool failed");
    health_check(&pool).await.expect("health_check failed");

    let created = create_event(
        &pool,
        &base_event_input("fixed", Some(12)),
        "supper1234",
        "host_hash_1",
        Some("pass_hash_1"),
    )
    .await
    .expect("create_event failed");

    assert_eq!(created.slug, "supper1234");
    assert_eq!(created.status, "open");
    assert_eq!(created.mode, "fixed");
    assert_eq!(created.headcount_cap, Some(12));
    assert_eq!(created.passcode_hash.as_deref(), Some("pass_hash_1"));

    let fetched = get_event_by_slug(&pool, "supper1234")
        .await
        .expect("get_event_by_slug failed")
        .expect("event should exist");
    assert_eq!(fetched.id, created.id);
    assert_eq!(fetched.title, "Rooftop Supper Club");

    let missing = get_event_by_slug(&pool, "nonexistent")
        .await
        .expect("query failed");
    assert!(missing.is_none());

    let updated = update_event(
        &pool,
        created.id,
        &UpdateEventInput {
            title: "Updated Supper Club".to_string(),
            description: "Moved indoors.".to_string(),
            location: "42 Oak Ave, Loft".to_string(),
            map_url: "https://maps.example.com/oak".to_string(),
            host_name: "Sam".to_string(),
            status: "closed".to_string(),
            starts_at: Some("2026-12-26T19:00".to_string()),
            ends_at: Some("2026-12-26T22:00".to_string()),
            rsvp_deadline: None,
            headcount_cap: Some(15),
            hide_guest_list: true,
            allow_guest_items: false,
            theme: "forest".to_string(),
        },
        Some(None), // clear passcode
    )
    .await
    .expect("update_event failed");

    assert_eq!(updated.title, "Updated Supper Club");
    assert_eq!(updated.status, "closed");
    assert!(updated.hide_guest_list);
    assert!(!updated.allow_guest_items);
    assert_eq!(updated.theme, "forest");
    assert!(updated.passcode_hash.is_none());
}

#[tokio::test]
async fn rsvp_upsert_edit_cap_waitlist_promote_and_delete() {
    let pool = init_pool("sqlite::memory:")
        .await
        .expect("init_pool failed");
    let event = create_event(
        &pool,
        &base_event_input("fixed", Some(3)),
        "captest123",
        "host_hash",
        None,
    )
    .await
    .expect("create_event failed");

    // Alice +1 (2 people) -> going (2/3)
    let alice = upsert_rsvp(
        &pool,
        &event,
        "tok_alice",
        &UpsertRsvpInput {
            name: "Alice".to_string(),
            status: "going".to_string(),
            guest_count: 2,
            note: "Bringing salsa".to_string(),
        },
    )
    .await
    .expect("alice rsvp failed");
    assert_eq!(alice.status, "going");
    assert_eq!(alice.guest_count, 2);

    // Alice edits her own RSVP to 3 people -> still going (excludes her previous 2; 3/3)
    let alice_edited = upsert_rsvp(
        &pool,
        &event,
        "tok_alice",
        &UpsertRsvpInput {
            name: "Alice".to_string(),
            status: "going".to_string(),
            guest_count: 3,
            note: "Bringing salsa + chips".to_string(),
        },
    )
    .await
    .expect("alice edit failed");
    assert_eq!(alice_edited.id, alice.id);
    assert_eq!(alice_edited.status, "going");
    assert_eq!(alice_edited.guest_count, 3);

    // Fetch by token hash
    let found = get_rsvp_by_token_hash(&pool, event.id, "tok_alice")
        .await
        .expect("lookup failed")
        .expect("alice should exist");
    assert_eq!(found.note, "Bringing salsa + chips");

    // Bob tries to join as going (1 person) -> exceeds cap 3, auto-waitlisted
    let bob = upsert_rsvp(
        &pool,
        &event,
        "tok_bob",
        &UpsertRsvpInput {
            name: "Bob".to_string(),
            status: "going".to_string(),
            guest_count: 1,
            note: "Count me in if space opens".to_string(),
        },
    )
    .await
    .expect("bob rsvp failed");
    assert_eq!(bob.status, "waitlist");
    assert_eq!(bob.guest_count, 1);

    // Carol declines -> guest_count forced to 0
    let carol = upsert_rsvp(
        &pool,
        &event,
        "tok_carol",
        &UpsertRsvpInput {
            name: "Carol".to_string(),
            status: "no".to_string(),
            guest_count: 4,
            note: "Out of town".to_string(),
        },
    )
    .await
    .expect("carol rsvp failed");
    assert_eq!(carol.status, "no");
    assert_eq!(carol.guest_count, 0);

    let summary = summarize_rsvps(&list_rsvps(&pool, event.id).await.unwrap());
    assert_eq!(summary.going_people, 3);
    assert_eq!(summary.going_responses, 1);
    assert_eq!(summary.waitlist_people, 1);
    assert_eq!(summary.waitlist_responses, 1);
    assert_eq!(summary.no_responses, 1);
    assert_eq!(summary.total_responses, 3);

    // Host promotes Bob from waitlist to going
    promote_rsvp(&pool, event.id, bob.id)
        .await
        .expect("promote_rsvp failed");
    let after_promote = get_rsvp_by_token_hash(&pool, event.id, "tok_bob")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(after_promote.status, "going");

    // Host deletes Carol's RSVP
    delete_rsvp(&pool, event.id, carol.id)
        .await
        .expect("delete_rsvp failed");
    let remaining = list_rsvps(&pool, event.id).await.unwrap();
    assert_eq!(remaining.len(), 2);
}

#[tokio::test]
async fn date_poll_votes_matrix_winner_and_lock_transition() {
    let pool = init_pool("sqlite::memory:")
        .await
        .expect("init_pool failed");
    let event = create_event(
        &pool,
        &base_event_input("poll", None),
        "polltest01",
        "host_hash",
        None,
    )
    .await
    .expect("create_event failed");
    assert_eq!(event.mode, "poll");
    assert!(event.starts_at.is_none());

    let slot1 = add_poll_slot(&pool, event.id, "2026-12-26T18:00", None, "Sat")
        .await
        .unwrap();
    let slot2 = add_poll_slot(
        &pool,
        event.id,
        "2026-12-27T18:00",
        Some("2026-12-27T21:00"),
        "Sun",
    )
    .await
    .unwrap();
    let slot3 = add_poll_slot(&pool, event.id, "2026-12-28T18:00", None, "Mon")
        .await
        .unwrap();

    // Remove unused slot3
    delete_poll_slot(&pool, event.id, slot3.id).await.unwrap();
    let slots = list_poll_slots(&pool, event.id).await.unwrap();
    assert_eq!(slots.len(), 2);

    // Two voters vote; slot2 wins with 2 yes votes vs 1 yes + 1 maybe
    upsert_poll_votes(
        &pool,
        event.id,
        "voter_a",
        "Alex",
        &[(slot1.id, "yes".to_string()), (slot2.id, "yes".to_string())],
    )
    .await
    .unwrap();
    upsert_poll_votes(
        &pool,
        event.id,
        "voter_b",
        "Blake",
        &[
            (slot1.id, "maybe".to_string()),
            (slot2.id, "yes".to_string()),
        ],
    )
    .await
    .unwrap();

    // Updating Alex's vote overwrites prior choice cleanly
    upsert_poll_votes(
        &pool,
        event.id,
        "voter_a",
        "Alex K",
        &[(slot1.id, "no".to_string())],
    )
    .await
    .unwrap();

    let votes = list_poll_votes(&pool, event.id).await.unwrap();
    let (slot_views, voter_rows) = build_poll_matrix(&slots, &votes);

    assert_eq!(slot_views.len(), 2);
    assert_eq!(slot_views[0].yes_count, 0);
    assert_eq!(slot_views[0].maybe_count, 1);
    assert_eq!(slot_views[0].no_count, 1);
    assert!(!slot_views[0].is_winner);

    assert_eq!(slot_views[1].yes_count, 2);
    assert_eq!(slot_views[1].maybe_count, 0);
    assert_eq!(slot_views[1].no_count, 0);
    assert!(slot_views[1].is_winner);

    assert_eq!(voter_rows.len(), 2);
    assert_eq!(voter_rows[0].voter_name, "Alex K");
    assert_eq!(
        voter_rows[0].choices,
        vec!["no".to_string(), "yes".to_string()]
    );

    // Lock winning slot -> transitions event to fixed mode
    let locked = lock_poll_slot(&pool, event.id, slot2.id)
        .await
        .expect("lock_poll_slot failed");
    assert!(locked.is_locked);

    let updated_event = get_event_by_slug(&pool, "polltest01")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(updated_event.mode, "fixed");
    assert_eq!(updated_event.starts_at.as_deref(), Some("2026-12-27T18:00"));
    assert_eq!(updated_event.ends_at.as_deref(), Some("2026-12-27T21:00"));
}

#[tokio::test]
async fn bring_items_claim_conflict_unclaim_and_delete() {
    let pool = init_pool("sqlite::memory:")
        .await
        .expect("init_pool failed");
    let event = create_event(
        &pool,
        &base_event_input("fixed", None),
        "bringtest1",
        "host_hash",
        None,
    )
    .await
    .unwrap();

    let drinks = add_bring_item(&pool, event.id, "Sparkling water", 3, true)
        .await
        .unwrap();
    let chips = add_bring_item(&pool, event.id, "Tortilla chips", 1, false)
        .await
        .unwrap();

    claim_item(&pool, event.id, drinks.id, "claimer_a", "Alice", 2)
        .await
        .unwrap();
    // Requesting 5 when only 1 remains clamps to 1
    claim_item(&pool, event.id, drinks.id, "claimer_b", "Bob", 5)
        .await
        .unwrap();

    let views = list_bring_items_with_claims(&pool, event.id, Some("claimer_a"))
        .await
        .unwrap();
    let drink_view = views.iter().find(|v| v.item.id == drinks.id).unwrap();
    assert_eq!(drink_view.claimed_qty, 3);
    assert_eq!(drink_view.remaining_qty, 0);
    assert!(drink_view.is_full);
    assert_eq!(drink_view.my_claim_qty, 2);
    assert_eq!(drink_view.claims.len(), 2);

    // Third person claiming a full item returns Conflict
    let err = claim_item(&pool, event.id, drinks.id, "claimer_c", "Cara", 1)
        .await
        .expect_err("expected conflict when item is already full");
    assert!(matches!(err, AppError::Conflict(_)));

    // Alice unclaims -> 2 remaining
    unclaim_item(&pool, event.id, drinks.id, "claimer_a")
        .await
        .unwrap();
    let views_after = list_bring_items_with_claims(&pool, event.id, Some("claimer_a"))
        .await
        .unwrap();
    let drink_after = views_after.iter().find(|v| v.item.id == drinks.id).unwrap();
    assert_eq!(drink_after.claimed_qty, 1);
    assert_eq!(drink_after.remaining_qty, 2);
    assert!(!drink_after.is_full);
    assert_eq!(drink_after.my_claim_qty, 0);

    // Host deletes chips item
    delete_bring_item(&pool, event.id, chips.id).await.unwrap();
    let final_views = list_bring_items_with_claims(&pool, event.id, None)
        .await
        .unwrap();
    assert_eq!(final_views.len(), 1);
    assert_eq!(final_views[0].item.id, drinks.id);
}

#[tokio::test]
async fn event_updates_crud_and_cascading_event_delete() {
    let pool = init_pool("sqlite::memory:")
        .await
        .expect("init_pool failed");
    let event = create_event(
        &pool,
        &base_event_input("poll", None),
        "cascadetest",
        "host_hash",
        None,
    )
    .await
    .unwrap();

    // Updates CRUD
    let u1 = add_event_update(&pool, event.id, "Gate code is 1234.")
        .await
        .unwrap();
    let u2 = add_event_update(&pool, event.id, "Running 15 minutes late!")
        .await
        .unwrap();
    let updates = list_event_updates(&pool, event.id).await.unwrap();
    assert_eq!(updates.len(), 2);
    assert_eq!(updates[0].id, u2.id); // newest first

    delete_event_update(&pool, event.id, u1.id).await.unwrap();
    assert_eq!(list_event_updates(&pool, event.id).await.unwrap().len(), 1);

    // Seed rows in every child table
    let slot = add_poll_slot(&pool, event.id, "2026-12-26T18:00", None, "Sat")
        .await
        .unwrap();
    upsert_poll_votes(
        &pool,
        event.id,
        "voter_1",
        "Pat",
        &[(slot.id, "yes".to_string())],
    )
    .await
    .unwrap();
    upsert_rsvp(
        &pool,
        &event,
        "rsvp_1",
        &UpsertRsvpInput {
            name: "Pat".to_string(),
            status: "going".to_string(),
            guest_count: 1,
            note: String::new(),
        },
    )
    .await
    .unwrap();
    let item = add_bring_item(&pool, event.id, "Chairs", 2, true)
        .await
        .unwrap();
    claim_item(&pool, event.id, item.id, "claim_1", "Pat", 1)
        .await
        .unwrap();

    // Delete parent event -> ON DELETE CASCADE removes every child row
    delete_event(&pool, event.id).await.unwrap();
    assert!(get_event_by_slug(&pool, "cascadetest")
        .await
        .unwrap()
        .is_none());

    for table in [
        "poll_slots",
        "poll_votes",
        "rsvps",
        "bring_items",
        "item_claims",
        "event_updates",
    ] {
        let query = format!("SELECT COUNT(*) FROM {table} WHERE event_id = ?");
        let count: i64 = sqlx::query_scalar(&query)
            .bind(event.id)
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(count, 0, "expected {table} rows to cascade-delete");
    }
}

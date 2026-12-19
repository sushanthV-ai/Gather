CREATE TABLE IF NOT EXISTS events (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    slug TEXT NOT NULL UNIQUE,
    host_token_hash TEXT NOT NULL,
    title TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    location TEXT NOT NULL DEFAULT '',
    map_url TEXT NOT NULL DEFAULT '',
    host_name TEXT NOT NULL DEFAULT '',
    mode TEXT NOT NULL DEFAULT 'fixed' CHECK(mode IN ('fixed', 'poll')),
    status TEXT NOT NULL DEFAULT 'open' CHECK(status IN ('open', 'closed')),
    starts_at TEXT,
    ends_at TEXT,
    rsvp_deadline TEXT,
    headcount_cap INTEGER,
    passcode_hash TEXT,
    hide_guest_list INTEGER NOT NULL DEFAULT 0,
    allow_guest_items INTEGER NOT NULL DEFAULT 1,
    theme TEXT NOT NULL DEFAULT 'terracotta' CHECK(theme IN ('terracotta', 'forest', 'cobalt', 'plum')),
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS poll_slots (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    event_id INTEGER NOT NULL,
    label TEXT NOT NULL DEFAULT '',
    starts_at TEXT NOT NULL,
    ends_at TEXT,
    is_locked INTEGER NOT NULL DEFAULT 0,
    sort_order INTEGER NOT NULL DEFAULT 0,
    FOREIGN KEY (event_id) REFERENCES events(id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS poll_votes (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    event_id INTEGER NOT NULL,
    slot_id INTEGER NOT NULL,
    voter_token_hash TEXT NOT NULL,
    voter_name TEXT NOT NULL,
    choice TEXT NOT NULL CHECK(choice IN ('yes', 'maybe', 'no')),
    updated_at TEXT NOT NULL,
    UNIQUE(slot_id, voter_token_hash),
    FOREIGN KEY (event_id) REFERENCES events(id) ON DELETE CASCADE,
    FOREIGN KEY (slot_id) REFERENCES poll_slots(id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS rsvps (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    event_id INTEGER NOT NULL,
    edit_token_hash TEXT NOT NULL UNIQUE,
    name TEXT NOT NULL,
    status TEXT NOT NULL CHECK(status IN ('going', 'maybe', 'no', 'waitlist')),
    guest_count INTEGER NOT NULL DEFAULT 1,
    note TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    FOREIGN KEY (event_id) REFERENCES events(id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS bring_items (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    event_id INTEGER NOT NULL,
    name TEXT NOT NULL,
    quantity_needed INTEGER NOT NULL DEFAULT 1,
    created_by_host INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL,
    FOREIGN KEY (event_id) REFERENCES events(id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS item_claims (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    item_id INTEGER NOT NULL,
    event_id INTEGER NOT NULL,
    claimer_token_hash TEXT NOT NULL,
    claimer_name TEXT NOT NULL,
    quantity INTEGER NOT NULL DEFAULT 1,
    created_at TEXT NOT NULL,
    FOREIGN KEY (item_id) REFERENCES bring_items(id) ON DELETE CASCADE,
    FOREIGN KEY (event_id) REFERENCES events(id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS event_updates (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    event_id INTEGER NOT NULL,
    message TEXT NOT NULL,
    created_at TEXT NOT NULL,
    FOREIGN KEY (event_id) REFERENCES events(id) ON DELETE CASCADE
);

CREATE INDEX IF NOT EXISTS idx_events_slug ON events(slug);
CREATE INDEX IF NOT EXISTS idx_poll_slots_event ON poll_slots(event_id, sort_order, id);
CREATE INDEX IF NOT EXISTS idx_poll_votes_event ON poll_votes(event_id);
CREATE INDEX IF NOT EXISTS idx_poll_votes_slot ON poll_votes(slot_id);
CREATE INDEX IF NOT EXISTS idx_rsvps_event ON rsvps(event_id, status, created_at);
CREATE INDEX IF NOT EXISTS idx_bring_items_event ON bring_items(event_id, id);
CREATE INDEX IF NOT EXISTS idx_item_claims_event ON item_claims(event_id);
CREATE INDEX IF NOT EXISTS idx_item_claims_item ON item_claims(item_id);
CREATE INDEX IF NOT EXISTS idx_event_updates_event ON event_updates(event_id, created_at DESC);

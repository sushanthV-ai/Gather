# Gather

**Self-hosted Event RSVP, Date Poll & Bring-List — in a single Rust binary.**

Create an invite link in seconds. Let guests vote on dates, RSVP without creating an account, claim items to bring, and download a calendar invite or scan a QR code. Zero trackers, zero external CDNs, zero bloated stacks.

[![CI](https://github.com/sushanthV-ai/Gather/actions/workflows/ci.yml/badge.svg)](https://github.com/sushanthV-ai/Gather/actions/workflows/ci.yml)
![License: MIT](https://img.shields.io/badge/license-MIT-c25536.svg)
![Built with Rust](https://img.shields.io/badge/built%20with-Rust%20%2B%20Axum-2d6a4f.svg)
![Database: SQLite](https://img.shields.io/badge/database-SQLite%20WAL-2c5cc5.svg)
![Docker Ready](https://img.shields.io/badge/docker-ready-7c3f68.svg)
![Zero Accounts](https://img.shields.io/badge/accounts-none-333333.svg)

---

## Screenshots

| Landing Page | Guest Invite & Capacity Bar |
| --- | --- |
| ![Gather landing page](docs/screenshots/home.png) | ![Gather event invite page](docs/screenshots/event.png) |

| Date Poll Matrix | Host Dashboard & QR Share |
| --- | --- |
| ![Gather date poll matrix](docs/screenshots/poll.png) | ![Gather host dashboard](docs/screenshots/host.png) |

---

## Why Gather?

Most self-hosted event and scheduling tools ship a web server, Node/PHP/Elixir runtime, PostgreSQL, Redis, and background workers just to coordinate dinner with friends. Gather compiles into one native binary backed by embedded SQLite.

| Tool | Primary Focus | Typical Stack | Approx. RAM Footprint* | Accounts Required? |
| --- | --- | --- | --- | --- |
| **Gather** | RSVPs, date polls & bring-lists | Single Rust binary (`5.3 MB`) + SQLite | **~7.3 MiB idle** _(measured RSS)_ | No (zero accounts) |
| **Cal.com** | 1:1 booking & calendar routing | Next.js + PostgreSQL + Redis | ~1.5–3+ GB | Host (and integrations) |
| **Mobilizon** | Federated community events | Elixir/Phoenix + PostgreSQL | ~500 MB–1 GB | Host |
| **Hi.events** | Ticketing & conferences | Laravel + React + PostgreSQL + Redis | ~600 MB–1.5 GB | Host |
| **Rallly** | Group date polling | Next.js + PostgreSQL | ~400–800 MB | Host (optional guest) |
| **Framadate** | Simple date/text polls | PHP + MariaDB/PostgreSQL | ~200–450 MB | No |

_*Gather's idle RSS (`7,520 KB`) and binary size (`5.3 MB`) were measured on a Linux x86_64 release build. Other tools' figures are approximate idle Docker stack footprints (including required databases/caches) and vary by configuration, traffic, and architecture._

---

## Features

- **Fixed-Date Events or Date Polls** — Start with a fixed time or collect `Yes / Maybe / No` votes in a matrix; the leading slot is highlighted automatically, and the host can lock the winner in one click to transition the event into fixed-date mode.
- **Zero-Account RSVPs & Automatic Waitlist** — Guests respond with their name, party size, and note — no email or password needed. A private edit link lets them revise their answer from any device. Optional `headcount_cap` automatically moves overflow `Going` RSVPs to the waitlist, and hosts can promote them anytime.
- **Bring / Sign-Up Lists** — Coordinate potlucks, picnics, and gear. Hosts seed items with needed quantities, guests claim partial or full quantities (and can unclaim), and hosts can toggle whether guests may suggest new items.
- **Secret-Link Host Console** — Manage event details, post host announcements, toggle open/closed status, hide the guest list for privacy, manage poll slots, bring items, and RSVPs, or export everything to CSV.
- **Calendar `.ics` & Built-in QR Code** — RFC 5545 `.ics` download and inline SVG QR generation directly from the binary, with no third-party APIs.
- **Warm Editorial UI & 4 Themes** — Server-rendered HTML with inline CSS/JS (zero external fonts or CDNs), dark mode (`prefers-color-scheme`), print-friendly stylesheet, and 4 selectable accent themes: `terracotta`, `forest`, `cobalt`, and `plum`.
- **Single-File Persistence** — SQLite runs in WAL mode with foreign keys enabled and automatic schema migration on startup.

---

## Quick Start

### 1. Docker Compose (recommended)

```bash
git clone https://github.com/sushanthV-ai/Gather.git
cd Gather
docker compose up -d --build
```

Open `http://localhost:3000`. Data persists in the named Docker volume `gather_data` mounted at `/data`.

### 2. Docker Run

```bash
docker build -t gather .
docker run -d \
  --name gather \
  -p 3000:3000 \
  -v gather_data:/data \
  -e GATHER_BASE_URL="http://localhost:3000" \
  gather
```

### 3. GitHub Codespaces (Zero Local Install)

Click **Code → Codespaces → Create codespace on main** on GitHub. Rust and port `3000` forwarding are preconfigured via `.devcontainer/devcontainer.json` — just run `cargo run`.

### 4. Build from Source

Requires Rust (stable, edition 2021).

```bash
cp .env.example .env
cargo run --release
```

On first run, Gather creates `gather.db` and applies `migrations/001_init.sql` automatically.

---

## Environment Variables

| Variable | Default | Description |
| --- | --- | --- |
| `GATHER_BIND` | `0.0.0.0:3000` | Socket address the HTTP server binds to. |
| `GATHER_DATABASE_URL` | `sqlite://gather.db?mode=rwc` | SQLite connection string. In Docker, defaults to `sqlite:///data/gather.db?mode=rwc`. |
| `GATHER_BASE_URL` | `http://localhost:3000` | Public base URL used for share links, secret host links, `.ics` URLs, QR codes, and enabling `Secure` cookies when starting with `https://`. |
| `GATHER_MAX_BODY_BYTES` | `262144` | Maximum HTTP request body size in bytes (256 KiB). |
| `RUST_LOG` | `gather=info,tower_http=info` | `tracing-subscriber` log filter (e.g., `info,gather=debug`). |

> **Tip:** When deploying behind a reverse proxy (Caddy, Nginx, Traefik) with TLS, set `GATHER_BASE_URL=https://events.example.com` so Gather emits `Secure` cookies and correct canonical links.

---

## Security & Privacy

Gather is designed to keep small groups private without requiring user accounts:

- **Zero accounts & zero tracking** — No emails, no analytics, no third-party fonts, no external CDNs, and no outbound requests.
- **Constant-time host token verification** — Host secrets are stored only as SHA-256 hashes and verified with constant-time equality (`subtle::ConstantTimeEq`). Visiting `/e/{slug}/host?token=...` stores the token in an `HttpOnly; SameSite=Lax` cookie and immediately redirects (`303 See Other`) to strip the secret from the browser URL bar and history.
- **Argon2id event passcodes** — Optional event passcodes are hashed with Argon2id. Unlock cookies are derived from the passcode hash, so rotating or clearing the passcode automatically invalidates old guest unlock cookies.
- **Cookie hardening** — Cookies are scoped to their event path (`/e/{slug}`), marked `HttpOnly; SameSite=Lax`, and automatically gain `Secure` when `GATHER_BASE_URL` starts with `https://`.
- **CSV formula-injection neutralization** — Host CSV exports follow RFC 4180 quoting and prefix spreadsheet formula triggers (`=`, `+`, `-`, `@`, `\t`, `\r`) with a leading single quote (`'`).
- **Safe links & flash messages** — User-supplied `map_url` values are restricted to `http://` and `https://` schemes (blocking `javascript:`, `data:`, etc.). Flash banners map query keys against a fixed allowlist rather than echoing arbitrary input.
- **Parameterized SQL & bounded payloads** — Every database query uses bound `sqlx` parameters with SQLite `FOREIGN KEY` cascading enabled, and request bodies are bounded by `GATHER_MAX_BODY_BYTES`.

---

## Route Overview

| Method | Path | Access | Purpose |
| --- | --- | --- | --- |
| `GET` | `/healthz` | Public | Health check (verifies DB connectivity) |
| `GET` | `/static/style.css`, `/static/app.js` | Public | Embedded CSS & progressive JS assets |
| `GET` | `/` | Public | Landing page + recent events from cookie |
| `GET` / `POST` | `/new` | Public | Create a new event (fixed date or poll) |
| `GET` | `/e/{slug}` | Guest* | Event invite, poll matrix, RSVP, bring-list & guest list |
| `GET` / `POST` | `/e/{slug}/unlock` | Public | Passcode gate for protected events |
| `POST` | `/e/{slug}/rsvp` | Guest* | Submit or update an RSVP |
| `GET` | `/e/{slug}/rsvp/{token}` | Guest* | Restore guest edit cookie & jump to RSVP |
| `POST` | `/e/{slug}/poll` | Guest* | Submit or update date poll votes |
| `POST` | `/e/{slug}/items/claim` | Guest* | Claim a quantity of a bring-list item |
| `POST` | `/e/{slug}/items/{item_id}/unclaim` | Guest* | Remove your claim on a bring-list item |
| `POST` | `/e/{slug}/items/add` | Guest* | Suggest an item (when enabled by host) |
| `GET` | `/e/{slug}/calendar.ics` | Guest* | Download RFC 5545 calendar invite |
| `GET` | `/e/{slug}/qr.svg` | Guest* | Inline SVG QR code for the guest link |
| `GET` | `/e/{slug}/host` | Host | Host dashboard (accepts `?token=...` once to set cookie) |
| `POST` | `/e/{slug}/host/update` | Host | Update event settings, status, theme & passcode |
| `POST` | `/e/{slug}/host/slots` | Host | Add a date poll slot |
| `POST` | `/e/{slug}/host/slots/{slot_id}/lock` | Host | Lock a poll slot & switch event to fixed mode |
| `POST` | `/e/{slug}/host/slots/{slot_id}/delete` | Host | Delete a poll slot |
| `POST` | `/e/{slug}/host/items` | Host | Add a bring-list item |
| `POST` | `/e/{slug}/host/items/{item_id}/delete` | Host | Delete a bring-list item |
| `POST` | `/e/{slug}/host/rsvps/{rsvp_id}/promote` | Host | Promote a waitlisted guest to `going` |
| `POST` | `/e/{slug}/host/rsvps/{rsvp_id}/delete` | Host | Remove a guest RSVP |
| `POST` | `/e/{slug}/host/updates` | Host | Post a host announcement |
| `POST` | `/e/{slug}/host/updates/{update_id}/delete` | Host | Delete an announcement |
| `GET` | `/e/{slug}/host/export.csv` | Host | Export guest list as sanitized RFC 4180 CSV |
| `POST` | `/e/{slug}/host/delete` | Host | Permanently delete the event & all child data |

_\*Protected by passcode unlock if the host has configured an event passcode._

---

## Architecture

Gather uses a clean, server-rendered monolith architecture:

- **HTTP & Routing:** `axum 0.8` + `tower-http 0.6` (`trace`, `compression-gzip`, `limit`)
- **Templating:** `askama 0.12` compile-time checked HTML templates
- **Database:** `sqlx 0.8` with embedded SQLite (`WAL`, `foreign_keys = ON`, `busy_timeout = 5000`) and runtime parameterized queries
- **Crypto & Encoding:** `argon2`, `sha2`, `subtle`, `hex`, `uuid`, `qrcode` (SVG)
- **Single Binary Assets:** `static/style.css`, `static/app.js`, and `migrations/001_init.sql` are compiled directly into the executable via `include_str!`

```text
gather/
├── Cargo.toml
├── Dockerfile
├── docker-compose.yml
├── migrations/
│   └── 001_init.sql        # SQLite schema & indexes
├── src/
│   ├── main.rs             # Boot, middleware stack & graceful shutdown
│   ├── lib.rs              # Library module exports
│   ├── config.rs           # Env var configuration
│   ├── error.rs            # AppError & HTML error responses
│   ├── models.rs           # Domain, DB & view structs
│   ├── db.rs               # Parameterized SQLite repository layer
│   ├── util.rs             # Tokens, hashing, sanitization, ICS/CSV/QR
│   ├── state.rs            # Shared AppState
│   ├── views.rs            # Askama template structs
│   └── routes/             # home.rs, guest.rs, host.rs
├── static/
│   ├── style.css           # Editorial CSS, 4 themes, dark mode & print
│   └── app.js              # Minimal progressive enhancement
├── templates/              # Askama HTML templates
└── tests/
    ├── util_tests.rs       # Unit tests for security & export helpers
    └── db_tests.rs         # Integration tests against in-memory SQLite
```

Run tests locally (with Rust installed):

```bash
cargo test
```

---

## Roadmap

- [ ] Optional timezone selector per event (currently stores & formats local ISO timestamps)
- [ ] Optional SMTP webhook / reminder integration for self-hosters who want email notifications
- [ ] Event cloning ("Duplicate this event") for recurring meetups
- [ ] Multi-language (i18n) template strings
- [ ] Exportable JSON backup / restore per event

---

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md) for local setup, project layout, and PR checks.

---

## License

Released under the [MIT License](LICENSE).

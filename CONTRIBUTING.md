# Contributing to Gather

Thanks for taking an interest in Gather! Contributions—bug reports, documentation improvements, UI polish, and focused pull requests—are welcome.

## Guiding Principles

- **Zero accounts, zero trackers, zero external CDNs.** Features should work cleanly without JavaScript where practical and never phone home.
- **Single binary + embedded SQLite.** Avoid adding heavy runtime dependencies or external services (Redis, Postgres, Node build steps).
- **Keep it calm and readable.** Favor small, clear Rust modules, safe parameterized SQL, and accessible HTML/CSS.

## Local Development

Requires stable Rust (edition 2021).

```bash
git clone https://github.com/sushanthV-ai/Gather.git
cd Gather
cp .env.example .env
cargo test
cargo run
```

Open `http://localhost:3000`. Data is stored in `gather.db` (ignored by git).

### Or use GitHub Codespaces

Open the repository on GitHub and choose **Code → Codespaces → Create codespace on main**. Rust and port `3000` forwarding are preconfigured in `.devcontainer/devcontainer.json`.

## Before Opening a PR

Please run the same checks CI enforces:

```bash
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test
```

If you change `Dockerfile` or startup configuration, verify the container builds and `/healthz` responds `ok`:

```bash
docker build -t gather:local .
docker run --rm -p 3000:3000 gather:local
```

## Project Layout

- `src/config.rs` — Environment configuration
- `src/db.rs` — SQLite pool initialization and transactional queries
- `src/models.rs` — Database rows and view structs
- `src/util.rs` — Tokens, Argon2id passcodes, `.ics`, CSV, QR SVG, sanitizers
- `src/routes/` — Axum 0.8 route handlers (`home`, `guest`, `host`)
- `src/views.rs` — Askama template structs
- `templates/` & `static/` — Server-rendered HTML, CSS, and minimal progressive JS
- `migrations/` — Startup SQLite schema
- `tests/` — Utility and SQLite integration tests

## Security Issues

If you discover a security vulnerability, please avoid posting exploit details in a public issue. Open a private GitHub Security Advisory on the repository if available.

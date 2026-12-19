use axum::{
    http::StatusCode,
    response::{Html, IntoResponse, Response},
};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum AppError {
    #[error("Not found: {0}")]
    NotFound(String),

    #[error("Bad request: {0}")]
    BadRequest(String),

    #[error("Unauthorized: {0}")]
    Unauthorized(String),

    #[error("Forbidden: {0}")]
    Forbidden(String),

    #[error("Conflict: {0}")]
    Conflict(String),

    #[error("Database error: {0}")]
    Database(#[from] sqlx::Error),

    #[error("Template error: {0}")]
    Template(#[from] askama::Error),

    #[error("Internal error: {0}")]
    Internal(String),
}

impl AppError {
    fn status_and_copy(&self) -> (StatusCode, &'static str, String) {
        match self {
            AppError::NotFound(msg) => (StatusCode::NOT_FOUND, "Not found", msg.clone()),
            AppError::BadRequest(msg) => (StatusCode::BAD_REQUEST, "Bad request", msg.clone()),
            AppError::Unauthorized(msg) => (StatusCode::UNAUTHORIZED, "Unauthorized", msg.clone()),
            AppError::Forbidden(msg) => (StatusCode::FORBIDDEN, "Forbidden", msg.clone()),
            AppError::Conflict(msg) => (StatusCode::CONFLICT, "Conflict", msg.clone()),
            AppError::Database(err) => {
                tracing::error!(error = %err, "database error");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "Something went wrong",
                    "A database error occurred. Please try again.".to_string(),
                )
            }
            AppError::Template(err) => {
                tracing::error!(error = %err, "template error");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "Something went wrong",
                    "Could not render this page. Please try again.".to_string(),
                )
            }
            AppError::Internal(msg) => {
                tracing::error!(error = %msg, "internal error");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "Something went wrong",
                    "An unexpected error occurred. Please try again.".to_string(),
                )
            }
        }
    }
}

fn escape_html(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let (status, title, message) = self.status_and_copy();
        let code = status.as_u16();
        let escaped_title = escape_html(title);
        let escaped_msg = escape_html(&message);

        let body = format!(
            r#"<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1">
  <title>{code} · {escaped_title} — Gather</title>
  <style>
    :root {{ color-scheme: light dark; }}
    body {{
      margin: 0;
      min-height: 100vh;
      display: grid;
      place-items: center;
      font-family: system-ui, -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif;
      background: #f7f4ef;
      color: #1f1d1a;
      padding: 1.5rem;
    }}
    .card {{
      width: min(32rem, 100%);
      background: #fff;
      border: 1px solid #e5dfd5;
      border-radius: 1rem;
      padding: 2rem;
      box-shadow: 0 8px 30px rgba(31, 29, 26, 0.06);
    }}
    .code {{
      display: inline-block;
      font-size: 0.85rem;
      font-weight: 700;
      letter-spacing: 0.04em;
      color: #c25634;
      background: #faebe5;
      padding: 0.25rem 0.65rem;
      border-radius: 999px;
      margin-bottom: 1rem;
    }}
    h1 {{ margin: 0 0 0.5rem; font-size: 1.5rem; }}
    p {{ margin: 0 0 1.5rem; color: #5c564e; line-height: 1.5; }}
    a {{
      display: inline-block;
      text-decoration: none;
      background: #1f1d1a;
      color: #fff;
      padding: 0.65rem 1.1rem;
      border-radius: 0.65rem;
      font-weight: 600;
      font-size: 0.95rem;
    }}
  </style>
</head>
<body>
  <main class="card">
    <span class="code">{code}</span>
    <h1>{escaped_title}</h1>
    <p>{escaped_msg}</p>
    <a href="/">Back to Gather</a>
  </main>
</body>
</html>"#
        );

        (status, Html(body)).into_response()
    }
}

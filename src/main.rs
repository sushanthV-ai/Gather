use std::net::SocketAddr;

use askama::Template;
use axum::{
    http::StatusCode,
    response::{Html, IntoResponse},
};
use gather::{
    config::Config,
    db,
    routes,
    state::AppState,
    views::ErrorTemplate,
};
use tokio::net::TcpListener;
use tower_http::{
    compression::CompressionLayer,
    limit::RequestBodyLimitLayer,
    trace::TraceLayer,
};
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt, EnvFilter};

#[tokio::main]
async fn main() {
    dotenvy::dotenv().ok();

    let env_filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new("gather=info,tower_http=info"));

    tracing_subscriber::registry()
        .with(env_filter)
        .with(tracing_subscriber::fmt::layer())
        .init();

    let config = Config::from_env();

    let pool = db::init_pool(&config.database_url)
        .await
        .expect("failed to initialize SQLite database pool");

    let addr: SocketAddr = config
        .bind
        .parse()
        .unwrap_or_else(|e| panic!("invalid GATHER_BIND address '{}': {e}", config.bind));

    let max_body_bytes = config.max_body_bytes;
    let base_url = config.base_url.clone();

    let state = AppState { pool, config };

    let app = routes::router(state)
        .fallback(not_found_handler)
        .layer(RequestBodyLimitLayer::new(max_body_bytes))
        .layer(CompressionLayer::new())
        .layer(TraceLayer::new_for_http());

    let listener = TcpListener::bind(addr)
        .await
        .unwrap_or_else(|e| panic!("failed to bind to {addr}: {e}"));

    tracing::info!(bind = %addr, base_url = %base_url, "Gather server listening");

    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await
        .expect("HTTP server failed");

    tracing::info!("Gather server shut down cleanly");
}

async fn not_found_handler() -> impl IntoResponse {
    let tmpl = ErrorTemplate {
        theme: "terracotta".to_string(),
        status_code: StatusCode::NOT_FOUND.as_u16(),
        heading: "Page not found".to_string(),
        message: "The page or event link you followed does not exist.".to_string(),
    };

    match tmpl.render() {
        Ok(html) => (StatusCode::NOT_FOUND, Html(html)).into_response(),
        Err(_) => (StatusCode::NOT_FOUND, "404 Not Found").into_response(),
    }
}

async fn shutdown_signal() {
    let ctrl_c = async {
        tokio::signal::ctrl_c()
            .await
            .expect("failed to install Ctrl+C handler");
    };

    #[cfg(unix)]
    let terminate = async {
        tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
            .expect("failed to install SIGTERM handler")
            .recv()
            .await;
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }

    tracing::info!("shutdown signal received");
}

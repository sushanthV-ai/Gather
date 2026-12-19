use std::env;

#[derive(Debug, Clone)]
pub struct Config {
    pub bind: String,
    pub database_url: String,
    pub base_url: String,
    pub max_body_bytes: usize,
}

impl Config {
    pub fn from_env() -> Self {
        let bind = env::var("GATHER_BIND")
            .ok()
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| "0.0.0.0:3000".to_string());

        let database_url = env::var("GATHER_DATABASE_URL")
            .ok()
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| "sqlite://gather.db?mode=rwc".to_string());

        let base_url = env::var("GATHER_BASE_URL")
            .ok()
            .map(|v| v.trim().trim_end_matches('/').to_string())
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| "http://localhost:3000".to_string());

        let max_body_bytes = env::var("GATHER_MAX_BODY_BYTES")
            .ok()
            .and_then(|v| v.trim().parse::<usize>().ok())
            .filter(|&n| n > 0)
            .unwrap_or(262_144);

        Self {
            bind,
            database_url,
            base_url,
            max_body_bytes,
        }
    }
}

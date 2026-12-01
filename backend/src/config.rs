use std::{env, error::Error};

pub struct Config {
    pub database_url: String,
    pub bind_addr: String,
    pub frontend_origins: Vec<String>,
    pub jwt_secret: String,
    pub jwt_ttl_seconds: u64,
    pub gemini_api_key: Option<String>,
}

impl Config {
    pub fn from_env() -> Result<Self, Box<dyn Error>> {
        let database_url = env::var("DATABASE_URL")?;
        let bind_addr = env::var("BIND_ADDR").unwrap_or_else(|_| "127.0.0.1:8080".to_owned());
        let frontend_origins = env::var("FRONTEND_ORIGIN")
            .unwrap_or_else(|_| "http://localhost:5173".to_owned())
            .split(',')
            .map(str::trim)
            .filter(|origin| !origin.is_empty())
            .map(str::to_owned)
            .collect();
        let jwt_secret = env::var("JWT_SECRET")?;
        let jwt_ttl_seconds = env::var("JWT_TTL_SECONDS")
            .unwrap_or_else(|_| "3600".to_owned())
            .parse()?;
        let gemini_api_key = env::var("GEMINI_API_KEY")
            .ok()
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty());

        Ok(Self {
            database_url,
            bind_addr,
            frontend_origins,
            jwt_secret,
            jwt_ttl_seconds,
            gemini_api_key,
        })
    }
}

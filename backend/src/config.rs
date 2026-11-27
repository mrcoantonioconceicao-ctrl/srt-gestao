use std::{env, error::Error};

pub struct Config {
    pub database_url: String,
    pub bind_addr: String,
    pub frontend_origin: String,
    pub jwt_secret: String,
    pub jwt_ttl_seconds: u64,
}

impl Config {
    pub fn from_env() -> Result<Self, Box<dyn Error>> {
        let database_url = env::var("DATABASE_URL")?;
        let bind_addr = env::var("BIND_ADDR").unwrap_or_else(|_| "127.0.0.1:8080".to_owned());
        let frontend_origin =
            env::var("FRONTEND_ORIGIN").unwrap_or_else(|_| "http://localhost:5173".to_owned());
        let jwt_secret = env::var("JWT_SECRET")?;
        let jwt_ttl_seconds = env::var("JWT_TTL_SECONDS")
            .unwrap_or_else(|_| "3600".to_owned())
            .parse()?;

        Ok(Self {
            database_url,
            bind_addr,
            frontend_origin,
            jwt_secret,
            jwt_ttl_seconds,
        })
    }
}

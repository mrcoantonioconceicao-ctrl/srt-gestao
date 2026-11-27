use std::time::Instant;

use axum::{extract::State, http::StatusCode, response::IntoResponse, Json};
use serde::Serialize;
use sqlx::PgPool;

#[derive(Serialize)]
pub struct HealthResponse {
    status: &'static str,
    db_latency_ms: f64,
}

pub async fn health(State(pool): State<PgPool>) -> impl IntoResponse {
    let started = Instant::now();
    match sqlx::query_scalar::<_, i32>("SELECT 1")
        .fetch_one(&pool)
        .await
    {
        Ok(_) => (
            StatusCode::OK,
            Json(HealthResponse {
                status: "ok",
                db_latency_ms: started.elapsed().as_secs_f64() * 1000.0,
            }),
        ),
        Err(error) => {
            tracing::error!(%error, "health check database query failed");
            (
                StatusCode::SERVICE_UNAVAILABLE,
                Json(HealthResponse {
                    status: "database_unavailable",
                    db_latency_ms: started.elapsed().as_secs_f64() * 1000.0,
                }),
            )
        }
    }
}

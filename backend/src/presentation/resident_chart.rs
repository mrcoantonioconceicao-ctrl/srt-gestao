use axum::{
    extract::{Extension, Path, Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use serde::Deserialize;
use serde_json::json;
use uuid::Uuid;

use crate::{
    application::resident_chart::ResidentChartError,
    domain::{
        auth::AuthContext,
        resident_chart::{ChartEventType, ResidentChart},
    },
};

use super::routes::AppState;

#[derive(Debug, Deserialize)]
pub struct ChartQuery {
    pub event_type: Option<ChartEventType>,
}

pub async fn chart(
    State(state): State<AppState>,
    Path(resident_id): Path<Uuid>,
    Query(query): Query<ChartQuery>,
    Extension(auth): Extension<AuthContext>,
) -> Result<impl IntoResponse, ResidentChartError> {
    let chart: ResidentChart = state
        .resident_chart_service
        .chart(auth.unit_id, auth.user_id(), resident_id, query.event_type)
        .await?;
    Ok(Json(chart))
}

impl IntoResponse for ResidentChartError {
    fn into_response(self) -> Response {
        let (status, message) = match self {
            ResidentChartError::NotFound => (
                StatusCode::NOT_FOUND,
                "morador não encontrado nesta unidade",
            ),
            ResidentChartError::Database(error) => {
                tracing::error!(%error, "resident chart database request failed");
                (StatusCode::INTERNAL_SERVER_ERROR, "erro interno")
            }
        };
        (status, Json(json!({ "error": message }))).into_response()
    }
}

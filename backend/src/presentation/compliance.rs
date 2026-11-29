use axum::{
    extract::{Extension, Path, Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use serde_json::json;
use uuid::Uuid;

use crate::application::compliance::{
    CompletePasInput, ComplianceError, CreateAttendanceInput, CreatePasInput,
};
use crate::domain::auth::AuthContext;

use super::{
    dto::{
        CompletePasWrite, CriticalPendencyQuery, PasPlanWrite, TechnicalAttendanceWrite, UnitQuery,
    },
    routes::AppState,
};

pub async fn dashboard(
    State(state): State<AppState>,
    Query(query): Query<UnitQuery>,
    Extension(auth): Extension<AuthContext>,
) -> Result<impl IntoResponse, ComplianceError> {
    let _ = query.unit_id;
    Ok(Json(state.compliance_service.dashboard(auth.unit_id).await?))
}

pub async fn critical_pendencies(
    State(state): State<AppState>,
    Query(query): Query<CriticalPendencyQuery>,
    Extension(auth): Extension<AuthContext>,
) -> Result<impl IntoResponse, ComplianceError> {
    Ok(Json(
        state
            .compliance_service
            .critical_pendencies(auth.unit_id, auth.user_id(), query.kind)
            .await?,
    ))
}

pub async fn create_pas(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Json(input): Json<PasPlanWrite>,
) -> Result<impl IntoResponse, ComplianceError> {
    let _ = input.unit_id;
    let mut pas_input: CreatePasInput = input.into();
    pas_input.responsible_name = auth.user_name.clone();
    pas_input.recorded_by = Some(auth.user_id());
    let plan = state
        .compliance_service
        .create_pas(auth.unit_id, pas_input)
        .await?;
    Ok((StatusCode::CREATED, Json(plan)))
}

pub async fn complete_pas(
    State(state): State<AppState>,
    Path(pas_id): Path<Uuid>,
    Extension(auth): Extension<AuthContext>,
    Json(input): Json<CompletePasWrite>,
) -> Result<impl IntoResponse, ComplianceError> {
    let _ = input.unit_id;
    let mut complete_input: CompletePasInput = input.into();
    complete_input.recorded_by = Some(auth.user_id());
    let plan = state
        .compliance_service
        .complete_pas(auth.unit_id, pas_id, complete_input)
        .await?;
    Ok(Json(plan))
}

pub async fn create_attendance(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Json(input): Json<TechnicalAttendanceWrite>,
) -> Result<impl IntoResponse, ComplianceError> {
    let _ = input.unit_id;
    let mut attendance_input: CreateAttendanceInput = input.into();
    attendance_input.recorded_by = Some(auth.user_id());
    let attendance = state
        .compliance_service
        .create_attendance(auth.unit_id, attendance_input)
        .await?;
    Ok((StatusCode::CREATED, Json(attendance)))
}

impl IntoResponse for ComplianceError {
    fn into_response(self) -> Response {
        let (status, message) = match self {
            ComplianceError::InvalidInput(message) => (StatusCode::BAD_REQUEST, message),
            ComplianceError::NotFound => (
                StatusCode::NOT_FOUND,
                "residente ou plano não encontrado nesta unidade",
            ),
            ComplianceError::AlreadyCompleted => (StatusCode::CONFLICT, "o PAS já está concluído"),
            ComplianceError::Database(error) => {
                tracing::error!(%error, "compliance database request failed");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "erro interno ao processar pendência",
                )
            }
        };
        (status, Json(json!({ "error": message }))).into_response()
    }
}

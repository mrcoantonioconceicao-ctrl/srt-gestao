use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use serde_json::json;
use uuid::Uuid;

use crate::{application::medications::MedicationError, domain::medications::PrescriptionStatus};

use super::{
    dto::{ExternalMedicationMovementWrite, PrescriptionWrite, RegisterAdministration, UnitQuery},
    routes::AppState,
};

pub async fn dashboard(
    State(state): State<AppState>,
    Query(query): Query<UnitQuery>,
    axum::extract::Extension(auth): axum::extract::Extension<crate::domain::auth::AuthContext>,
) -> Result<impl IntoResponse, MedicationError> {
    Ok(Json(
        state
            .medication_service
            .dashboard(query.unit_id.unwrap_or(auth.unit_id))
            .await?,
    ))
}

pub async fn create_prescription(
    State(state): State<AppState>,
    Json(input): Json<PrescriptionWrite>,
) -> Result<impl IntoResponse, MedicationError> {
    let prescription = state
        .medication_service
        .create_prescription(input.unit_id, input.into_input(PrescriptionStatus::Active))
        .await?;
    Ok((StatusCode::CREATED, Json(prescription)))
}

pub async fn update_prescription(
    State(state): State<AppState>,
    Path(prescription_id): Path<Uuid>,
    Json(input): Json<PrescriptionWrite>,
) -> Result<impl IntoResponse, MedicationError> {
    let status = input.status.ok_or(MedicationError::InvalidInput(
        "status é obrigatório ao atualizar prescrição",
    ))?;
    let prescription = state
        .medication_service
        .update_prescription(input.unit_id, prescription_id, input.into_input(status))
        .await?;
    Ok(Json(prescription))
}

pub async fn register_administration(
    State(state): State<AppState>,
    Path(prescription_id): Path<Uuid>,
    Json(input): Json<RegisterAdministration>,
) -> Result<impl IntoResponse, MedicationError> {
    let result = state
        .medication_service
        .register_administration(input.unit_id, prescription_id, input.into())
        .await?;
    Ok((StatusCode::CREATED, Json(result)))
}

pub async fn sync_external_movement(
    State(state): State<AppState>,
    axum::extract::Extension(auth): axum::extract::Extension<crate::domain::auth::AuthContext>,
    Json(input): Json<ExternalMedicationMovementWrite>,
) -> Result<impl IntoResponse, MedicationError> {
    let result = state
        .medication_service
        .sync_external_movement(
            auth.unit_id,
            auth.user_id(),
            input.external_event_id,
            input.prescription_id,
            input.operation,
            input.quantity,
        )
        .await?;
    let status = if result.replayed {
        StatusCode::OK
    } else {
        StatusCode::CREATED
    };
    Ok((status, Json(result)))
}

impl IntoResponse for MedicationError {
    fn into_response(self) -> Response {
        let (status, message) = match self {
            MedicationError::InvalidInput(message) => (StatusCode::BAD_REQUEST, message),
            MedicationError::NotFound => (StatusCode::NOT_FOUND, "registro não encontrado"),
            MedicationError::InsufficientStock => (
                StatusCode::CONFLICT,
                "estoque insuficiente para administrar a dose",
            ),
            MedicationError::ExternalEventConflict => (
                StatusCode::CONFLICT,
                "external_event_id já foi usado com outro conteúdo",
            ),
            MedicationError::StockOverflow => (
                StatusCode::CONFLICT,
                "movimento excede o limite de estoque suportado",
            ),
            MedicationError::InactivePrescription => {
                (StatusCode::CONFLICT, "prescrição não está ativa")
            }
            MedicationError::ExpiredPrescription => (
                StatusCode::CONFLICT,
                "prescrição vencida; administração não permitida",
            ),
            MedicationError::Database(error) => {
                tracing::error!(%error, "medication database request failed");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "erro interno ao processar medicação",
                )
            }
        };
        (status, Json(json!({ "error": message }))).into_response()
    }
}

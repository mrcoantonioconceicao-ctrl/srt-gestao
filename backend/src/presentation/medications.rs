use axum::{
    Json,
    extract::{Extension, Path, Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde_json::json;
use uuid::Uuid;

use crate::{
    application::{
        medication_scan::MedicationLabelScanError,
        medications::{AdministrationInput, MedicationError},
    },
    domain::{auth::AuthContext, medications::PrescriptionStatus},
};

use super::{
    dto::{ExternalMedicationMovementWrite, PrescriptionWrite, RegisterAdministration, UnitQuery},
    routes::AppState,
};

pub async fn dashboard(
    State(state): State<AppState>,
    Query(query): Query<UnitQuery>,
    Extension(auth): Extension<AuthContext>,
) -> Result<impl IntoResponse, MedicationError> {
    let _ = query.unit_id;
    Ok(Json(
        state.medication_service.dashboard(auth.unit_id).await?,
    ))
}

pub async fn create_prescription(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Json(input): Json<PrescriptionWrite>,
) -> Result<impl IntoResponse, MedicationError> {
    let _ = input.unit_id;
    let mut prescription_input = input.into_input(PrescriptionStatus::Active);
    prescription_input.recorded_by = Some(auth.user_id());
    let prescription = state
        .medication_service
        .create_prescription(auth.unit_id, prescription_input)
        .await?;
    Ok((StatusCode::CREATED, Json(prescription)))
}

pub async fn update_prescription(
    State(state): State<AppState>,
    Path(prescription_id): Path<Uuid>,
    Extension(auth): Extension<AuthContext>,
    Json(input): Json<PrescriptionWrite>,
) -> Result<impl IntoResponse, MedicationError> {
    let _ = input.unit_id;
    let status = input.status.ok_or(MedicationError::InvalidInput(
        "status é obrigatório ao atualizar prescrição",
    ))?;
    let mut prescription_input = input.into_input(status);
    prescription_input.recorded_by = Some(auth.user_id());
    let prescription = state
        .medication_service
        .update_prescription(auth.unit_id, prescription_id, prescription_input)
        .await?;
    Ok(Json(prescription))
}

pub async fn register_administration(
    State(state): State<AppState>,
    Path(prescription_id): Path<Uuid>,
    Extension(auth): Extension<AuthContext>,
    Json(input): Json<RegisterAdministration>,
) -> Result<impl IntoResponse, MedicationError> {
    let _ = input.unit_id;
    let mut administration_input: AdministrationInput = input.into();
    administration_input.recorded_by = Some(auth.user_id());
    let result = state
        .medication_service
        .register_administration(auth.unit_id, prescription_id, administration_input)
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

#[derive(serde::Deserialize)]
pub struct ScanLabelWrite {
    image_base64: String,
    mime_type: String,
}

pub async fn scan_label(
    State(state): State<AppState>,
    Json(input): Json<ScanLabelWrite>,
) -> Result<impl IntoResponse, MedicationLabelScanError> {
    let service = state
        .medication_label_scan_service
        .as_ref()
        .ok_or(MedicationLabelScanError::NotConfigured)?;
    Ok(Json(
        service.scan(&input.image_base64, &input.mime_type).await?,
    ))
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

impl IntoResponse for MedicationLabelScanError {
    fn into_response(self) -> Response {
        let (status, message) = match self {
            MedicationLabelScanError::InvalidInput(message) => (StatusCode::BAD_REQUEST, message),
            MedicationLabelScanError::NotConfigured => (
                StatusCode::SERVICE_UNAVAILABLE,
                "leitura por imagem não está configurada",
            ),
            MedicationLabelScanError::ProviderUnavailable => (
                StatusCode::BAD_GATEWAY,
                "serviço de leitura temporariamente indisponível",
            ),
            MedicationLabelScanError::InvalidResponse => (
                StatusCode::BAD_GATEWAY,
                "não foi possível interpretar a resposta de leitura",
            ),
        };
        (status, Json(json!({ "error": message }))).into_response()
    }
}

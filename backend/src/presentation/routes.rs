use std::sync::Arc;

use axum::{
    extract::{Extension, FromRef, Path, Query, State},
    http::StatusCode,
    middleware,
    response::{IntoResponse, Response},
    routing::{get, patch, post},
    Json, Router,
};
use serde_json::json;
use sqlx::PgPool;
use uuid::Uuid;

use crate::application::{
    assistant::AssistantService, auth::AuthService, compliance::ComplianceService,
    management::ManagementService, medications::MedicationService,
    resident_chart::ResidentChartService, AppError, ShiftService,
};
use crate::domain::auth::AuthContext;

use super::{
    compliance as compliance_routes,
    dto::{CreateEvolution, CreateHandover, ShiftQuery, UnitQuery},
    health, medications as medication_routes,
};

#[derive(Clone)]
pub(super) struct AppState {
    pub(super) service: Arc<ShiftService>,
    pub(super) medication_service: Arc<MedicationService>,
    pub(super) compliance_service: Arc<ComplianceService>,
    pub(super) auth_service: Arc<AuthService>,
    pub(super) management_service: Arc<ManagementService>,
    pub(super) resident_chart_service: Arc<ResidentChartService>,
    pub(super) assistant_service: Arc<AssistantService>,
    pub(super) pool: PgPool,
}

pub fn router(
    service: Arc<ShiftService>,
    medication_service: Arc<MedicationService>,
    compliance_service: Arc<ComplianceService>,
    auth_service: Arc<AuthService>,
    management_service: Arc<ManagementService>,
    resident_chart_service: Arc<ResidentChartService>,
    assistant_service: Arc<AssistantService>,
    pool: PgPool,
) -> Router {
    let state = AppState {
        service,
        medication_service,
        compliance_service,
        auth_service,
        management_service,
        resident_chart_service,
        assistant_service,
        pool,
    };
    let public_routes = Router::<AppState>::new()
        .route("/health", get(health::health))
        .route("/api/auth/login", axum::routing::post(super::auth::login));
    let protected_routes = Router::<AppState>::new()
        .route(
            "/api/residents",
            get(super::management::list_residents).post(super::management::create_resident),
        )
        .route(
            "/api/residents/{resident_id}",
            patch(super::management::update_resident),
        )
        .route(
            "/api/residents/{resident_id}/chart",
            get(super::resident_chart::chart),
        )
        .route("/api/assistant/draft", post(super::assistant::draft))
        .route(
            "/api/users",
            get(super::management::list_users).post(super::management::create_user),
        )
        .route(
            "/api/users/{user_id}/status",
            patch(super::management::update_user_status),
        )
        .route(
            "/api/auth/change-password",
            axum::routing::post(super::management::change_password),
        )
        .route(
            "/api/reports/operational.csv",
            get(super::management::operational_report),
        )
        .route("/api/shifts", get(list_shifts))
        .route(
            "/api/shifts/{shift_id}/handovers",
            get(list_handovers).post(create_handover),
        )
        .route(
            "/api/shifts/{shift_id}/evolutions",
            get(list_evolutions).post(create_evolution),
        )
        .route("/api/medications", get(medication_routes::dashboard))
        .route(
            "/api/compliance/dashboard",
            get(compliance_routes::dashboard),
        )
        .route(
            "/api/pendencies",
            get(compliance_routes::critical_pendencies),
        )
        .route("/api/compliance/pas", post(compliance_routes::create_pas))
        .route(
            "/api/compliance/pas/{pas_id}/complete",
            patch(compliance_routes::complete_pas),
        )
        .route(
            "/api/compliance/attendances",
            post(compliance_routes::create_attendance),
        )
        .route(
            "/api/medications/prescriptions",
            axum::routing::post(medication_routes::create_prescription),
        )
        .route(
            "/api/medications/prescriptions/{prescription_id}",
            axum::routing::put(medication_routes::update_prescription),
        )
        .route(
            "/api/medications/prescriptions/{prescription_id}/administrations",
            axum::routing::post(medication_routes::register_administration),
        )
        .route(
            "/api/integrations/medications/sync",
            post(medication_routes::sync_external_movement),
        )
        .route_layer(middleware::from_fn_with_state(
            state.clone(),
            super::auth::authenticate,
        ));
    public_routes.merge(protected_routes).with_state(state)
}

impl FromRef<AppState> for PgPool {
    fn from_ref(state: &AppState) -> Self {
        state.pool.clone()
    }
}

async fn list_shifts(
    State(state): State<AppState>,
    Query(query): Query<ShiftQuery>,
    Extension(auth): Extension<AuthContext>,
) -> Result<impl IntoResponse, AppError> {
    Ok(Json(
        state
            .service
            .list_shifts(query.unit_id.unwrap_or(auth.unit_id), query.date)
            .await?,
    ))
}

async fn list_handovers(
    State(state): State<AppState>,
    Path(shift_id): Path<Uuid>,
    Query(query): Query<UnitQuery>,
    Extension(auth): Extension<AuthContext>,
) -> Result<impl IntoResponse, AppError> {
    Ok(Json(
        state
            .service
            .list_handovers(query.unit_id.unwrap_or(auth.unit_id), shift_id)
            .await?,
    ))
}

async fn create_handover(
    State(state): State<AppState>,
    Path(shift_id): Path<Uuid>,
    Json(input): Json<CreateHandover>,
) -> Result<impl IntoResponse, AppError> {
    let result = state
        .service
        .create_handover(input.unit_id, shift_id, input.author_id, input.content)
        .await?;
    Ok((StatusCode::CREATED, Json(result)))
}

async fn list_evolutions(
    State(state): State<AppState>,
    Path(shift_id): Path<Uuid>,
    Query(query): Query<UnitQuery>,
    Extension(auth): Extension<AuthContext>,
) -> Result<impl IntoResponse, AppError> {
    Ok(Json(
        state
            .service
            .list_evolutions(query.unit_id.unwrap_or(auth.unit_id), shift_id)
            .await?,
    ))
}

async fn create_evolution(
    State(state): State<AppState>,
    Path(shift_id): Path<Uuid>,
    Json(input): Json<CreateEvolution>,
) -> Result<impl IntoResponse, AppError> {
    let result = state
        .service
        .create_evolution(
            input.unit_id,
            shift_id,
            input.resident_id,
            input.author_id,
            input.content,
        )
        .await?;
    Ok((StatusCode::CREATED, Json(result)))
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let (status, message) = match self {
            AppError::EmptyContent => (StatusCode::BAD_REQUEST, "conteúdo obrigatório".to_owned()),
            AppError::ContentTooLong => (
                StatusCode::BAD_REQUEST,
                "conteúdo excede o limite de 10000 bytes".to_owned(),
            ),
            AppError::NotFound => (StatusCode::NOT_FOUND, self.to_string()),
            AppError::Database(error) => {
                tracing::error!(%error, "database request failed");
                (StatusCode::INTERNAL_SERVER_ERROR, "erro interno".to_owned())
            }
        };
        (status, Json(json!({ "error": message }))).into_response()
    }
}

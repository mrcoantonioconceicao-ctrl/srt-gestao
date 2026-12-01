use std::sync::Arc;

use axum::{
    Json, Router,
    body::Body,
    extract::{DefaultBodyLimit, Extension, FromRef, Path, Query, State},
    http::{HeaderValue, Request, StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, patch, post},
};
use serde_json::json;
use sqlx::PgPool;
use uuid::Uuid;

use crate::application::{
    AppError, ShiftService, assistant::AssistantService, auth::AuthService,
    compliance::ComplianceService, management::ManagementService,
    medication_scan::MedicationLabelScanService, medications::MedicationService,
    resident_chart::ResidentChartService,
};
use crate::domain::auth::AuthContext;

use super::{
    compliance as compliance_routes,
    dto::{CreateEvolution, CreateHandover, ShiftQuery, UnitQuery},
    health, medications as medication_routes,
};

#[derive(Clone)]
pub(crate) struct AppState {
    pub(crate) service: Arc<ShiftService>,
    pub(crate) medication_service: Arc<MedicationService>,
    pub(crate) compliance_service: Arc<ComplianceService>,
    pub(crate) auth_service: Arc<AuthService>,
    pub(crate) management_service: Arc<ManagementService>,
    pub(crate) resident_chart_service: Arc<ResidentChartService>,
    pub(crate) assistant_service: Arc<AssistantService>,
    pub(crate) medication_label_scan_service: Option<Arc<MedicationLabelScanService>>,
    pub(crate) pool: PgPool,
}

pub(crate) fn router(state: AppState) -> Router {
    let public_routes = Router::<AppState>::new()
        .route("/health", get(health::health))
        .route("/api/auth/login", axum::routing::post(super::auth::login))
        .layer(DefaultBodyLimit::max(16 * 1024));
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
        .route("/api/shifts", get(list_shifts).post(create_shift))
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
            "/api/medications/scan-label",
            post(medication_routes::scan_label).layer(DefaultBodyLimit::max(3 * 1024 * 1024)),
        )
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
    public_routes
        .merge(protected_routes)
        .layer(middleware::from_fn(security_headers))
        .with_state(state)
}

async fn security_headers(request: Request<Body>, next: Next) -> Response {
    let is_api = request.uri().path().starts_with("/api/");
    let mut response = next.run(request).await;
    apply_security_headers(response.headers_mut(), is_api);
    response
}

fn apply_security_headers(headers: &mut axum::http::HeaderMap, is_api: bool) {
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    headers.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static("default-src 'none'; frame-ancestors 'none'"),
    );
    if is_api {
        headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    }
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
    let _ = query.unit_id;
    Ok(Json(
        state.service.list_shifts(auth.unit_id, query.date).await?,
    ))
}

async fn create_shift(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Json(input): Json<super::dto::CreateShiftWrite>,
) -> Result<impl IntoResponse, AppError> {
    let (shift, created) = state
        .service
        .create_shift(
            auth.unit_id,
            auth.user_id(),
            input.shift_date,
            input.shift_type,
        )
        .await?;
    let status = if created {
        StatusCode::CREATED
    } else {
        StatusCode::OK
    };
    Ok((status, Json(shift)))
}

async fn list_handovers(
    State(state): State<AppState>,
    Path(shift_id): Path<Uuid>,
    Query(query): Query<UnitQuery>,
    Extension(auth): Extension<AuthContext>,
) -> Result<impl IntoResponse, AppError> {
    let _ = query.unit_id;
    Ok(Json(
        state.service.list_handovers(auth.unit_id, shift_id).await?,
    ))
}

async fn create_handover(
    State(state): State<AppState>,
    Path(shift_id): Path<Uuid>,
    Extension(auth): Extension<AuthContext>,
    Json(input): Json<CreateHandover>,
) -> Result<impl IntoResponse, AppError> {
    let _ = (&input.unit_id, &input.author_id);
    let result = state
        .service
        .create_handover(auth.unit_id, shift_id, Some(auth.user_id()), input.content)
        .await?;
    Ok((StatusCode::CREATED, Json(result)))
}

async fn list_evolutions(
    State(state): State<AppState>,
    Path(shift_id): Path<Uuid>,
    Query(query): Query<UnitQuery>,
    Extension(auth): Extension<AuthContext>,
) -> Result<impl IntoResponse, AppError> {
    let _ = query.unit_id;
    Ok(Json(
        state
            .service
            .list_evolutions(auth.unit_id, shift_id)
            .await?,
    ))
}

async fn create_evolution(
    State(state): State<AppState>,
    Path(shift_id): Path<Uuid>,
    Extension(auth): Extension<AuthContext>,
    Json(input): Json<CreateEvolution>,
) -> Result<impl IntoResponse, AppError> {
    let _ = (&input.unit_id, &input.author_id);
    let result = state
        .service
        .create_evolution(
            auth.unit_id,
            shift_id,
            input.resident_id,
            Some(auth.user_id()),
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

#[cfg(test)]
mod tests {
    use axum::http::{HeaderMap, header};

    use super::apply_security_headers;

    #[test]
    fn security_headers_protect_api_and_health_responses() {
        let mut api_headers = HeaderMap::new();
        apply_security_headers(&mut api_headers, true);
        assert_eq!(
            api_headers.get(header::X_CONTENT_TYPE_OPTIONS).unwrap(),
            "nosniff"
        );
        assert_eq!(api_headers.get(header::X_FRAME_OPTIONS).unwrap(), "DENY");
        assert_eq!(
            api_headers.get(header::REFERRER_POLICY).unwrap(),
            "no-referrer"
        );
        assert_eq!(
            api_headers.get(header::CONTENT_SECURITY_POLICY).unwrap(),
            "default-src 'none'; frame-ancestors 'none'"
        );
        assert_eq!(api_headers.get(header::CACHE_CONTROL).unwrap(), "no-store");

        let mut health_headers = HeaderMap::new();
        apply_security_headers(&mut health_headers, false);
        assert!(health_headers.get(header::CACHE_CONTROL).is_none());
    }
}

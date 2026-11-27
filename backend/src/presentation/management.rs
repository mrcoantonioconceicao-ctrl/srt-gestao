use axum::{
    extract::{Extension, Path, Query, State},
    http::{header, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use chrono::NaiveDate;
use serde::Deserialize;
use serde_json::json;
use uuid::Uuid;

use crate::{
    application::management::ManagementError,
    domain::auth::{AuthContext, Role},
};

use super::routes::AppState;

#[derive(Deserialize)]
pub struct CreateResident {
    name: String,
    admitted_at: NaiveDate,
    current_phase: String,
}

#[derive(Deserialize)]
pub struct UpdateResident {
    current_phase: Option<String>,
    active: Option<bool>,
}

#[derive(Deserialize)]
pub struct CreateUser {
    name: String,
    email: String,
    password: String,
    role: Role,
}

#[derive(Deserialize)]
pub struct UpdateUserStatus {
    active: bool,
}

#[derive(Deserialize)]
pub struct ChangePassword {
    current_password: String,
    new_password: String,
}

#[derive(Deserialize)]
pub struct ReportQuery {
    date: NaiveDate,
}

pub async fn list_residents(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
) -> Result<impl IntoResponse, ManagementError> {
    Ok(Json(
        state
            .management_service
            .list_residents(auth.unit_id)
            .await?,
    ))
}

pub async fn create_resident(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Json(input): Json<CreateResident>,
) -> Result<impl IntoResponse, ManagementError> {
    let resident = state
        .management_service
        .create_resident(
            auth.unit_id,
            auth.user_id(),
            input.name,
            input.admitted_at,
            input.current_phase,
        )
        .await?;
    Ok((StatusCode::CREATED, Json(resident)))
}

pub async fn update_resident(
    State(state): State<AppState>,
    Path(resident_id): Path<Uuid>,
    Extension(auth): Extension<AuthContext>,
    Json(input): Json<UpdateResident>,
) -> Result<impl IntoResponse, ManagementError> {
    Ok(Json(
        state
            .management_service
            .update_resident(
                auth.unit_id,
                auth.user_id(),
                resident_id,
                input.current_phase,
                input.active,
            )
            .await?,
    ))
}

pub async fn list_users(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
) -> Result<impl IntoResponse, ManagementError> {
    Ok(Json(
        state.management_service.list_users(auth.unit_id).await?,
    ))
}

pub async fn create_user(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Json(input): Json<CreateUser>,
) -> Result<impl IntoResponse, ManagementError> {
    let user = state
        .management_service
        .create_user(
            auth.unit_id,
            auth.user_id(),
            input.name,
            input.email,
            input.password,
            input.role,
        )
        .await?;
    Ok((StatusCode::CREATED, Json(user)))
}

pub async fn update_user_status(
    State(state): State<AppState>,
    Path(user_id): Path<Uuid>,
    Extension(auth): Extension<AuthContext>,
    Json(input): Json<UpdateUserStatus>,
) -> Result<impl IntoResponse, ManagementError> {
    Ok(Json(
        state
            .management_service
            .update_user_status(auth.unit_id, auth.user_id(), user_id, input.active)
            .await?,
    ))
}

pub async fn change_password(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Json(input): Json<ChangePassword>,
) -> Result<StatusCode, crate::application::auth::AuthError> {
    state
        .auth_service
        .change_password(&auth, &input.current_password, &input.new_password)
        .await?;
    Ok(StatusCode::OK)
}

pub async fn operational_report(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Query(query): Query<ReportQuery>,
) -> Result<Response, ManagementError> {
    let report = state
        .management_service
        .operational_report(auth.unit_id, auth.user_id(), query.date)
        .await?;
    let mut response = Response::new(axum::body::Body::from(report));
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/csv; charset=utf-8"),
    );
    response.headers_mut().insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_static("attachment; filename=\"relatorio-operacional.csv\""),
    );
    Ok(response)
}

impl IntoResponse for ManagementError {
    fn into_response(self) -> Response {
        let (status, message) = match self {
            ManagementError::InvalidInput(message) => (StatusCode::BAD_REQUEST, message),
            ManagementError::NotFound => (
                StatusCode::NOT_FOUND,
                "morador ou usuário não encontrado nesta unidade",
            ),
            ManagementError::SelfDeactivation => (
                StatusCode::FORBIDDEN,
                "o coordenador não pode inativar a própria conta",
            ),
            ManagementError::Database(error) => {
                if error
                    .as_database_error()
                    .is_some_and(|database_error| database_error.code().as_deref() == Some("23505"))
                {
                    return (
                        StatusCode::CONFLICT,
                        Json(json!({ "error": "e-mail já cadastrado" })),
                    )
                        .into_response();
                }
                tracing::error!(%error, "unit management request failed");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "erro interno ao processar gestão da unidade",
                )
            }
        };
        (status, Json(json!({ "error": message }))).into_response()
    }
}

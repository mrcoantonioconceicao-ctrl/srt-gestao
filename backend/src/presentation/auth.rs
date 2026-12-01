use axum::{
    Json,
    body::{Body, to_bytes},
    extract::State,
    http::{Request, StatusCode},
    middleware::Next,
    response::{IntoResponse, Response},
};
use serde::Deserialize;
use serde_json::{Value, json};
use url::form_urlencoded;
use uuid::Uuid;

use crate::{
    application::auth::{AuthError, LoginResponse},
    domain::auth::{AuthContext, ProtectedWrite, Role, validate_unit_scope},
};

use super::routes::AppState;

const MAX_AUTHENTICATED_BODY_BYTES: usize = 1_048_576;
const MAX_LABEL_SCAN_BODY_BYTES: usize = 3 * 1_048_576;

#[derive(Debug, Deserialize)]
pub struct LoginRequest {
    pub email: String,
    pub password: String,
}

pub async fn login(
    State(state): State<AppState>,
    Json(input): Json<LoginRequest>,
) -> Result<Json<LoginResponse>, AuthError> {
    state
        .auth_service
        .login(&input.email, &input.password)
        .await
        .map(Json)
}

pub async fn authenticate(
    State(state): State<AppState>,
    request: Request<Body>,
    next: Next,
) -> Result<Response, AuthError> {
    let token = request
        .headers()
        .get(axum::http::header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "))
        .filter(|value| !value.is_empty())
        .ok_or(AuthError::InvalidToken)?;
    let context = state.auth_service.decode_token(token)?;
    let context = state.auth_service.verify_active_session(context).await?;

    if request.uri().path() == "/api/users"
        && request.method() == axum::http::Method::GET
        && !can_list_users(context.role)
    {
        return Err(AuthError::Forbidden);
    }
    if let Some(resource) = write_resource(&request) {
        require_write(&context, resource)?;
    }
    validate_query_unit(request.uri().query(), context.unit_id)?;

    let is_json = request
        .headers()
        .get(axum::http::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .is_some_and(is_json_content_type);

    let max_body_bytes = if request.uri().path() == "/api/medications/scan-label" {
        MAX_LABEL_SCAN_BODY_BYTES
    } else {
        MAX_AUTHENTICATED_BODY_BYTES
    };
    let (parts, body) = request.into_parts();
    let bytes = to_bytes(body, max_body_bytes)
        .await
        .map_err(|_| AuthError::PayloadTooLarge)?;
    let bytes = if is_json && !bytes.is_empty() {
        match serde_json::from_slice::<Value>(&bytes) {
            Ok(Value::Object(mut object)) => {
                if let Some(value) = object.get("unit_id") {
                    if !value.is_null() {
                        let requested = value
                            .as_str()
                            .and_then(|value| Uuid::parse_str(value).ok())
                            .ok_or(AuthError::InvalidUnit)?;
                        validate_unit_scope(context.unit_id, requested)
                            .map_err(|_| AuthError::Forbidden)?;
                    }
                }
                object.insert(
                    "unit_id".to_owned(),
                    Value::String(context.unit_id.to_string()),
                );
                let user_id = context.user_id().to_string();
                for field in ["recorded_by", "actor_id", "author_id"] {
                    object.insert(field.to_owned(), Value::String(user_id.clone()));
                }
                if parts.uri.path() == "/api/compliance/pas"
                    && parts.method == axum::http::Method::POST
                {
                    object.insert(
                        "responsible_name".to_owned(),
                        Value::String(context.user_name.clone()),
                    );
                }
                serde_json::to_vec(&Value::Object(object))
                    .map_err(|_| AuthError::InvalidConfiguration)?
                    .into()
            }
            Ok(_) => bytes,
            Err(_) => bytes,
        }
    } else {
        bytes
    };

    let mut request = Request::from_parts(parts, Body::from(bytes));
    request.extensions_mut().insert(context);
    Ok(next.run(request).await)
}

fn is_json_content_type(value: &str) -> bool {
    let media_type = value
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    media_type == "application/json" || media_type.ends_with("+json")
}

fn validate_query_unit(query: Option<&str>, authenticated_unit: Uuid) -> Result<(), AuthError> {
    if let Some(query) = query {
        for (key, value) in form_urlencoded::parse(query.as_bytes()) {
            if key == "unit_id" {
                let requested = Uuid::parse_str(&value).map_err(|_| AuthError::InvalidUnit)?;
                validate_unit_scope(authenticated_unit, requested)
                    .map_err(|_| AuthError::Forbidden)?;
            }
        }
    }
    Ok(())
}

pub fn require_write(context: &AuthContext, resource: ProtectedWrite) -> Result<(), AuthError> {
    if context.role.can_write(resource) {
        Ok(())
    } else {
        Err(AuthError::Forbidden)
    }
}

fn can_list_users(role: Role) -> bool {
    role == Role::Coordinator
}

fn write_resource(request: &Request<Body>) -> Option<ProtectedWrite> {
    let path = request.uri().path();
    let method = request.method();
    match (method, path) {
        (&axum::http::Method::POST, "/api/shifts") => Some(ProtectedWrite::Handover),
        (&axum::http::Method::POST, "/api/compliance/pas") => Some(ProtectedWrite::Pas),
        (&axum::http::Method::POST, "/api/residents") => Some(ProtectedWrite::ResidentManagement),
        (&axum::http::Method::PATCH, path) if path.starts_with("/api/residents/") => {
            Some(ProtectedWrite::ResidentManagement)
        }
        (&axum::http::Method::POST, "/api/users") => Some(ProtectedWrite::UserManagement),
        (&axum::http::Method::PATCH, path) if path.starts_with("/api/users/") => {
            Some(ProtectedWrite::UserManagement)
        }
        (&axum::http::Method::PATCH, path) if path.ends_with("/complete") => {
            Some(ProtectedWrite::Pas)
        }
        (&axum::http::Method::POST, "/api/compliance/attendances") => {
            Some(ProtectedWrite::Attendance)
        }
        (&axum::http::Method::POST, "/api/medications/prescriptions") => {
            Some(ProtectedWrite::Prescription)
        }
        (&axum::http::Method::POST, "/api/integrations/medications/sync") => {
            Some(ProtectedWrite::Prescription)
        }
        (&axum::http::Method::POST, "/api/medications/scan-label") => {
            Some(ProtectedWrite::Prescription)
        }
        (&axum::http::Method::PUT, path) if path.starts_with("/api/medications/prescriptions/") => {
            Some(ProtectedWrite::Prescription)
        }
        (&axum::http::Method::POST, path)
            if path.ends_with("/administrations")
                && path.starts_with("/api/medications/prescriptions/") =>
        {
            Some(ProtectedWrite::Administration)
        }
        (&axum::http::Method::POST, path) if path.ends_with("/handovers") => {
            Some(ProtectedWrite::Handover)
        }
        (&axum::http::Method::POST, path) if path.ends_with("/evolutions") => {
            Some(ProtectedWrite::Evolution)
        }
        _ => None,
    }
}

impl IntoResponse for AuthError {
    fn into_response(self) -> Response {
        let (status, message) = match self {
            AuthError::Unauthorized => (StatusCode::UNAUTHORIZED, "credenciais inválidas"),
            AuthError::InvalidToken => (StatusCode::UNAUTHORIZED, "token inválido ou expirado"),
            AuthError::Forbidden => (StatusCode::FORBIDDEN, "acesso negado"),
            AuthError::CurrentPasswordMismatch => (StatusCode::BAD_REQUEST, "senha atual inválida"),
            AuthError::InvalidPassword(message) => (StatusCode::BAD_REQUEST, message),
            AuthError::InvalidUnit => (StatusCode::BAD_REQUEST, "unit_id inválido"),
            AuthError::TooManyAttempts => (
                StatusCode::TOO_MANY_REQUESTS,
                "muitas tentativas de login; tente novamente em instantes",
            ),
            AuthError::PayloadTooLarge => (
                StatusCode::PAYLOAD_TOO_LARGE,
                "payload excede o limite permitido",
            ),
            AuthError::InvalidConfiguration
            | AuthError::PasswordHash(_)
            | AuthError::Database(_)
            | AuthError::Jwt(_) => {
                tracing::error!(error = %self, "authentication request failed");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "erro interno de autenticação",
                )
            }
        };
        (status, Json(json!({ "error": message }))).into_response()
    }
}

#[cfg(test)]
mod tests {
    use axum::{
        body::Body,
        http::{Request, StatusCode},
        response::IntoResponse,
    };
    use uuid::Uuid;

    use super::{AuthError, can_list_users, is_json_content_type, require_write, write_resource};
    use crate::domain::auth::{AuthContext, ProtectedWrite, Role, validate_unit_scope};

    #[test]
    fn cross_unit_requests_map_to_forbidden() {
        let result = validate_unit_scope(Uuid::from_u128(1), Uuid::from_u128(2))
            .map_err(|_| AuthError::Forbidden);
        let response = result
            .expect_err("cross-unit request must be denied")
            .into_response();
        assert_eq!(response.status(), StatusCode::FORBIDDEN);
    }

    #[test]
    fn caregiver_is_forbidden_from_creating_prescriptions() {
        let context = AuthContext {
            sub: Uuid::from_u128(1),
            unit_id: Uuid::from_u128(2),
            user_name: "Cuidador Demo".to_owned(),
            role: Role::Caregiver,
            exp: usize::MAX,
        };
        let error = require_write(&context, ProtectedWrite::Prescription)
            .expect_err("caregivers cannot create prescriptions");
        assert_eq!(error.into_response().status(), StatusCode::FORBIDDEN);
    }

    #[test]
    fn external_medication_sync_uses_prescription_rbac() {
        let request = Request::builder()
            .method("POST")
            .uri("/api/integrations/medications/sync")
            .body(Body::empty())
            .expect("valid request");
        let resource = write_resource(&request).expect("sync route is protected");

        assert_eq!(resource, ProtectedWrite::Prescription);
        assert!(!Role::Caregiver.can_write(resource));
        assert!(Role::TechnicalStaff.can_write(resource));
    }

    #[test]
    fn medication_label_scan_uses_prescription_rbac() {
        let request = Request::builder()
            .method("POST")
            .uri("/api/medications/scan-label")
            .body(Body::empty())
            .expect("valid request");
        let resource = write_resource(&request).expect("scan route is protected");

        assert_eq!(resource, ProtectedWrite::Prescription);
        assert!(!Role::Caregiver.can_write(resource));
        assert!(Role::TechnicalStaff.can_write(resource));
    }

    #[test]
    fn opening_shifts_uses_handover_rbac() {
        let request = Request::builder()
            .method("POST")
            .uri("/api/shifts")
            .body(Body::empty())
            .expect("valid request");
        let resource = write_resource(&request).expect("shift creation route is protected");

        assert_eq!(resource, ProtectedWrite::Handover);
        assert!(Role::Caregiver.can_write(resource));
        assert!(Role::TechnicalStaff.can_write(resource));
    }

    #[test]
    fn only_coordinators_can_list_unit_users() {
        assert!(can_list_users(Role::Coordinator));
        assert!(!can_list_users(Role::TechnicalStaff));
        assert!(!can_list_users(Role::Caregiver));
    }

    #[test]
    fn json_content_type_detection_is_case_insensitive() {
        assert!(is_json_content_type("application/json"));
        assert!(is_json_content_type("Application/Json"));
        assert!(is_json_content_type("APPLICATION/JSON; charset=utf-8"));
        assert!(is_json_content_type("application/problem+JSON"));
        assert!(!is_json_content_type("text/plain"));
    }

    #[test]
    fn too_many_attempts_maps_to_429() {
        assert_eq!(
            AuthError::TooManyAttempts.into_response().status(),
            StatusCode::TOO_MANY_REQUESTS
        );
    }
}

use std::collections::BTreeMap;

use axum::{
    extract::{Extension, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use serde::Deserialize;
use serde_json::json;
use tracing::error;
use uuid::Uuid;

use crate::{
    application::assistant::AssistantError,
    domain::{
        assistant::AssistantTemplate,
        auth::{AuthContext, ProtectedWrite},
    },
};

use super::routes::AppState;

#[derive(Deserialize)]
pub struct AssistantDraftWrite {
    resident_id: Uuid,
    template: AssistantTemplate,
    answers: BTreeMap<String, String>,
}

pub async fn draft(
    State(state): State<AppState>,
    Extension(auth): Extension<AuthContext>,
    Json(input): Json<AssistantDraftWrite>,
) -> Result<impl IntoResponse, AssistantError> {
    if !auth.role.can_write(required_write(input.template)) {
        return Err(AssistantError::Forbidden);
    }

    Ok(Json(
        state
            .assistant_service
            .generate_draft(
                auth.unit_id,
                auth.user_id(),
                input.resident_id,
                input.template,
                input.answers,
            )
            .await?,
    ))
}

fn required_write(template: AssistantTemplate) -> ProtectedWrite {
    match template {
        AssistantTemplate::PasReview => ProtectedWrite::Pas,
        AssistantTemplate::DailyEvolution | AssistantTemplate::IncidentReport => {
            ProtectedWrite::Evolution
        }
    }
}

impl IntoResponse for AssistantError {
    fn into_response(self) -> Response {
        let (status, message) = match self {
            AssistantError::InvalidInput(message) => (StatusCode::BAD_REQUEST, message),
            AssistantError::NotFound => (
                StatusCode::NOT_FOUND,
                "morador não encontrado nesta unidade",
            ),
            AssistantError::Forbidden => (StatusCode::FORBIDDEN, "acesso negado"),
            AssistantError::Database(cause) => {
                error!(%cause, "assistant draft request failed");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "erro interno ao gerar rascunho",
                )
            }
        };
        (status, Json(json!({ "error": message }))).into_response()
    }
}

#[cfg(test)]
mod tests {
    use crate::domain::{
        assistant::AssistantTemplate,
        auth::{ProtectedWrite, Role},
    };

    use super::required_write;

    #[test]
    fn pas_review_uses_existing_pas_permissions() {
        assert_eq!(
            required_write(AssistantTemplate::PasReview),
            ProtectedWrite::Pas
        );
        assert!(!Role::Caregiver.can_write(required_write(AssistantTemplate::PasReview)));
        assert!(Role::TechnicalStaff.can_write(required_write(AssistantTemplate::PasReview)));
    }

    #[test]
    fn daily_evolution_uses_existing_evolution_permissions() {
        assert_eq!(
            required_write(AssistantTemplate::DailyEvolution),
            ProtectedWrite::Evolution
        );
        assert!(Role::Caregiver.can_write(required_write(AssistantTemplate::DailyEvolution)));
    }
}

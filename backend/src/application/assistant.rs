use std::{collections::BTreeMap, sync::Arc};

use async_trait::async_trait;
use thiserror::Error;
use uuid::Uuid;

use crate::domain::assistant::{AssistantDraftContent, AssistantTemplate, GroundedFacts};

#[derive(Debug, Error)]
pub enum AssistantError {
    #[error("{0}")]
    InvalidInput(&'static str),
    #[error("morador não encontrado nesta unidade")]
    NotFound,
    #[error("perfil sem permissão para este modelo")]
    Forbidden,
    #[error(transparent)]
    Database(sqlx::Error),
}

impl From<sqlx::Error> for AssistantError {
    fn from(error: sqlx::Error) -> Self {
        match error {
            sqlx::Error::RowNotFound => Self::NotFound,
            other => Self::Database(other),
        }
    }
}

#[derive(Debug, serde::Serialize)]
pub struct AssistantDraftResponse {
    pub draft_text: String,
    pub missing_fields: Vec<String>,
    pub grounded_facts: GroundedFacts,
    pub audit_id: Uuid,
}

#[async_trait]
pub trait AssistantRepository: Send + Sync {
    async fn generate_draft(
        &self,
        unit_id: Uuid,
        actor_id: Uuid,
        resident_id: Uuid,
        template: AssistantTemplate,
        answers: BTreeMap<String, String>,
    ) -> Result<AssistantDraftResponse, AssistantError>;
}

pub struct AssistantService {
    repository: Arc<dyn AssistantRepository>,
}

impl AssistantService {
    pub fn new(repository: Arc<dyn AssistantRepository>) -> Self {
        Self { repository }
    }

    pub async fn generate_draft(
        &self,
        unit_id: Uuid,
        actor_id: Uuid,
        resident_id: Uuid,
        template: AssistantTemplate,
        answers: BTreeMap<String, String>,
    ) -> Result<AssistantDraftResponse, AssistantError> {
        let mut normalized = BTreeMap::new();
        let mut total_bytes = 0;
        for (field, value) in answers {
            if !template.fields().iter().any(|(key, _)| *key == field) {
                return Err(AssistantError::InvalidInput(
                    "resposta contém campo não aceito pelo modelo",
                ));
            }
            let value = value.split_whitespace().collect::<Vec<_>>().join(" ");
            if value.len() > 2_000 {
                return Err(AssistantError::InvalidInput(
                    "cada resposta deve ter até 2000 bytes",
                ));
            }
            total_bytes += value.len();
            normalized.insert(field, value);
        }
        if total_bytes > 5_000 {
            return Err(AssistantError::InvalidInput(
                "respostas excedem 5000 bytes no total",
            ));
        }

        self.repository
            .generate_draft(unit_id, actor_id, resident_id, template, normalized)
            .await
    }
}

pub fn complete_response(content: AssistantDraftContent, audit_id: Uuid) -> AssistantDraftResponse {
    AssistantDraftResponse {
        draft_text: content.draft_text,
        missing_fields: content.missing_fields,
        grounded_facts: content.grounded_facts,
        audit_id,
    }
}

#[cfg(test)]
mod tests {
    use std::{collections::BTreeMap, sync::Arc};

    use async_trait::async_trait;
    use uuid::Uuid;

    use super::{AssistantDraftResponse, AssistantError, AssistantRepository, AssistantService};
    use crate::domain::assistant::AssistantTemplate;

    struct UnusedRepository;

    #[async_trait]
    impl AssistantRepository for UnusedRepository {
        async fn generate_draft(
            &self,
            _: Uuid,
            _: Uuid,
            _: Uuid,
            _: AssistantTemplate,
            _: BTreeMap<String, String>,
        ) -> Result<AssistantDraftResponse, AssistantError> {
            panic!("invalid answers must be rejected before repository access");
        }
    }

    #[tokio::test]
    async fn rejects_answer_fields_not_defined_by_template() {
        let service = AssistantService::new(Arc::new(UnusedRepository));
        let error = service
            .generate_draft(
                Uuid::nil(),
                Uuid::nil(),
                Uuid::nil(),
                AssistantTemplate::DailyEvolution,
                BTreeMap::from([("invented_fact".to_owned(), "value".to_owned())]),
            )
            .await
            .expect_err("unknown answer fields must be rejected");

        assert!(matches!(error, AssistantError::InvalidInput(_)));
    }
}

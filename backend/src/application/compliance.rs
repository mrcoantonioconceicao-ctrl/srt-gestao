use std::sync::Arc;

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use thiserror::Error;
use uuid::Uuid;

use crate::domain::compliance::{
    ComplianceDashboard, CriticalPendencyKind, CriticalPendencyQueue, PasPlan, PasPlanType,
    PasStatus, TechnicalAttendance,
};

#[derive(Debug, Error)]
pub enum ComplianceError {
    #[error("{0}")]
    InvalidInput(&'static str),
    #[error("residente ou plano não encontrado nesta unidade")]
    NotFound,
    #[error("o PAS já está concluído")]
    AlreadyCompleted,
    #[error(transparent)]
    Database(sqlx::Error),
}

impl From<sqlx::Error> for ComplianceError {
    fn from(error: sqlx::Error) -> Self {
        match error {
            sqlx::Error::RowNotFound => Self::NotFound,
            other => Self::Database(other),
        }
    }
}

pub struct CreatePasInput {
    pub resident_id: Uuid,
    pub plan_type: PasPlanType,
    pub due_date: NaiveDate,
    pub summary: Option<String>,
    pub responsible_name: String,
    pub recorded_by: Option<Uuid>,
}

pub struct CompletePasInput {
    pub summary: Option<String>,
    pub recorded_by: Option<Uuid>,
}

pub struct CreateAttendanceInput {
    pub resident_id: Uuid,
    pub attended_at: DateTime<Utc>,
    pub professional_role: String,
    pub notes: Option<String>,
    pub recorded_by: Option<Uuid>,
}

#[async_trait]
pub trait ComplianceRepository: Send + Sync {
    async fn dashboard(&self, unit_id: Uuid) -> Result<ComplianceDashboard, ComplianceError>;
    async fn critical_pendencies(
        &self,
        unit_id: Uuid,
        actor_id: Uuid,
        kind: Option<CriticalPendencyKind>,
    ) -> Result<CriticalPendencyQueue, ComplianceError>;
    async fn create_pas(
        &self,
        unit_id: Uuid,
        input: CreatePasInput,
        status: PasStatus,
    ) -> Result<PasPlan, ComplianceError>;
    async fn complete_pas(
        &self,
        unit_id: Uuid,
        pas_id: Uuid,
        input: CompletePasInput,
    ) -> Result<PasPlan, ComplianceError>;
    async fn create_attendance(
        &self,
        unit_id: Uuid,
        input: CreateAttendanceInput,
    ) -> Result<TechnicalAttendance, ComplianceError>;
}

pub struct ComplianceService {
    repository: Arc<dyn ComplianceRepository>,
}

impl ComplianceService {
    pub fn new(repository: Arc<dyn ComplianceRepository>) -> Self {
        Self { repository }
    }

    pub async fn dashboard(&self, unit_id: Uuid) -> Result<ComplianceDashboard, ComplianceError> {
        self.repository.dashboard(unit_id).await
    }

    pub async fn critical_pendencies(
        &self,
        unit_id: Uuid,
        actor_id: Uuid,
        kind: Option<CriticalPendencyKind>,
    ) -> Result<CriticalPendencyQueue, ComplianceError> {
        self.repository
            .critical_pendencies(unit_id, actor_id, kind)
            .await
    }

    pub async fn create_pas(
        &self,
        unit_id: Uuid,
        mut input: CreatePasInput,
    ) -> Result<PasPlan, ComplianceError> {
        input.responsible_name = validate_required(
            &input.responsible_name,
            150,
            "responsável é obrigatório e deve ter até 150 bytes",
        )?;
        input.summary = validate_optional(input.summary, 10_000, "resumo excede 10000 bytes")?;
        let status = input.plan_type.initial_status();
        self.repository.create_pas(unit_id, input, status).await
    }

    pub async fn complete_pas(
        &self,
        unit_id: Uuid,
        pas_id: Uuid,
        mut input: CompletePasInput,
    ) -> Result<PasPlan, ComplianceError> {
        input.summary = validate_optional(input.summary, 10_000, "resumo excede 10000 bytes")?;
        self.repository.complete_pas(unit_id, pas_id, input).await
    }

    pub async fn create_attendance(
        &self,
        unit_id: Uuid,
        mut input: CreateAttendanceInput,
    ) -> Result<TechnicalAttendance, ComplianceError> {
        input.professional_role = validate_required(
            &input.professional_role,
            150,
            "função profissional é obrigatória e deve ter até 150 bytes",
        )?;
        input.notes = validate_optional(input.notes, 2_000, "observações excedem 2000 bytes")?;
        if input.attended_at > Utc::now() {
            return Err(ComplianceError::InvalidInput(
                "atendimento não pode ter data futura",
            ));
        }
        self.repository.create_attendance(unit_id, input).await
    }
}

fn validate_required(
    value: &str,
    max_bytes: usize,
    message: &'static str,
) -> Result<String, ComplianceError> {
    let value = value.trim();
    if value.is_empty() || value.len() > max_bytes {
        return Err(ComplianceError::InvalidInput(message));
    }
    Ok(value.to_owned())
}

fn validate_optional(
    value: Option<String>,
    max_bytes: usize,
    message: &'static str,
) -> Result<Option<String>, ComplianceError> {
    let Some(value) = value else {
        return Ok(None);
    };
    let value = value.trim();
    if value.is_empty() {
        return Ok(None);
    }
    if value.len() > max_bytes {
        return Err(ComplianceError::InvalidInput(message));
    }
    Ok(Some(value.to_owned()))
}

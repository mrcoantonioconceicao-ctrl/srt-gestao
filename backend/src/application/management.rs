use std::sync::Arc;

use async_trait::async_trait;
use chrono::NaiveDate;
use serde::Serialize;
use thiserror::Error;
use uuid::Uuid;

use crate::domain::auth::Role;

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct ResidentRecord {
    pub id: Uuid,
    pub name: String,
    pub admitted_at: Option<NaiveDate>,
    pub current_phase: String,
    pub active: bool,
}

#[derive(Debug, Serialize)]
pub struct UserRecord {
    pub id: Uuid,
    pub name: String,
    pub email: String,
    pub role: Role,
    pub active: bool,
}

#[derive(Debug)]
pub struct OperationalReportEntry {
    pub section: String,
    pub date: String,
    pub shift: String,
    pub resident: String,
    pub detail: String,
    pub status: String,
}

#[derive(Debug, Error)]
pub enum ManagementError {
    #[error("{0}")]
    InvalidInput(&'static str),
    #[error("morador ou usuário não encontrado nesta unidade")]
    NotFound,
    #[error("o coordenador não pode inativar a própria conta")]
    SelfDeactivation,
    #[error(transparent)]
    Database(sqlx::Error),
}

impl From<sqlx::Error> for ManagementError {
    fn from(error: sqlx::Error) -> Self {
        match error {
            sqlx::Error::RowNotFound => Self::NotFound,
            other => Self::Database(other),
        }
    }
}

#[async_trait]
pub trait ManagementRepository: Send + Sync {
    async fn list_residents(&self, unit_id: Uuid) -> Result<Vec<ResidentRecord>, ManagementError>;
    async fn create_resident(
        &self,
        unit_id: Uuid,
        actor_id: Uuid,
        name: &str,
        admitted_at: NaiveDate,
        current_phase: &str,
    ) -> Result<ResidentRecord, ManagementError>;
    async fn update_resident(
        &self,
        unit_id: Uuid,
        actor_id: Uuid,
        resident_id: Uuid,
        current_phase: Option<&str>,
        active: Option<bool>,
    ) -> Result<ResidentRecord, ManagementError>;
    async fn list_users(&self, unit_id: Uuid) -> Result<Vec<UserRecord>, ManagementError>;
    async fn create_user(
        &self,
        unit_id: Uuid,
        actor_id: Uuid,
        name: &str,
        email: &str,
        password_hash: &str,
        role: Role,
    ) -> Result<UserRecord, ManagementError>;
    async fn update_user_status(
        &self,
        unit_id: Uuid,
        actor_id: Uuid,
        user_id: Uuid,
        active: bool,
    ) -> Result<UserRecord, ManagementError>;
    async fn operational_report(
        &self,
        unit_id: Uuid,
        date: NaiveDate,
    ) -> Result<Vec<OperationalReportEntry>, ManagementError>;
    async fn record_report_export(
        &self,
        unit_id: Uuid,
        actor_id: Uuid,
        date: NaiveDate,
    ) -> Result<(), ManagementError>;
}

pub struct ManagementService {
    repository: Arc<dyn ManagementRepository>,
}

impl ManagementService {
    pub fn new(repository: Arc<dyn ManagementRepository>) -> Self {
        Self { repository }
    }

    pub async fn list_residents(
        &self,
        unit_id: Uuid,
    ) -> Result<Vec<ResidentRecord>, ManagementError> {
        self.repository.list_residents(unit_id).await
    }

    pub async fn create_resident(
        &self,
        unit_id: Uuid,
        actor_id: Uuid,
        name: String,
        admitted_at: NaiveDate,
        current_phase: String,
    ) -> Result<ResidentRecord, ManagementError> {
        let name = validate_required(&name, 150, "nome deve ter entre 1 e 150 bytes")?;
        let phase = validate_phase(&current_phase)?;
        self.repository
            .create_resident(unit_id, actor_id, &name, admitted_at, phase)
            .await
    }

    pub async fn update_resident(
        &self,
        unit_id: Uuid,
        actor_id: Uuid,
        resident_id: Uuid,
        current_phase: Option<String>,
        active: Option<bool>,
    ) -> Result<ResidentRecord, ManagementError> {
        if current_phase.is_none() && active.is_none() {
            return Err(ManagementError::InvalidInput(
                "informe a fase atual ou o status ativo",
            ));
        }
        let phase = current_phase.as_deref().map(validate_phase).transpose()?;
        self.repository
            .update_resident(unit_id, actor_id, resident_id, phase, active)
            .await
    }

    pub async fn list_users(&self, unit_id: Uuid) -> Result<Vec<UserRecord>, ManagementError> {
        self.repository.list_users(unit_id).await
    }

    pub async fn create_user(
        &self,
        unit_id: Uuid,
        actor_id: Uuid,
        name: String,
        email: String,
        password: String,
        role: Role,
    ) -> Result<UserRecord, ManagementError> {
        let name = validate_required(&name, 150, "nome deve ter entre 1 e 150 bytes")?;
        let email = email.trim().to_ascii_lowercase();
        if !is_valid_email(&email) {
            return Err(ManagementError::InvalidInput("e-mail inválido"));
        }
        validate_password(&password)?;
        let password_hash = super::auth::hash_password_async(password)
            .await
            .map_err(|_| ManagementError::InvalidInput("não foi possível processar a senha"))?;
        self.repository
            .create_user(unit_id, actor_id, &name, &email, &password_hash, role)
            .await
    }

    pub async fn update_user_status(
        &self,
        unit_id: Uuid,
        actor_id: Uuid,
        user_id: Uuid,
        active: bool,
    ) -> Result<UserRecord, ManagementError> {
        validate_user_status_change(actor_id, user_id, active)?;
        self.repository
            .update_user_status(unit_id, actor_id, user_id, active)
            .await
    }

    pub async fn operational_report(
        &self,
        unit_id: Uuid,
        actor_id: Uuid,
        date: NaiveDate,
    ) -> Result<String, ManagementError> {
        let mut entries = self.repository.operational_report(unit_id, date).await?;
        self.repository
            .record_report_export(unit_id, actor_id, date)
            .await?;
        let mut csv = String::from("Seção,Data,Turno,Morador,Registro/Pendência,Status\r\n");
        for (section, detail, status) in [
            (
                "1 - Passagens e evoluções",
                "Nenhum registro no dia",
                "Sem registros",
            ),
            ("2 - Medicações", "Nenhum alerta na data", "Sem alertas"),
            (
                "3 - Pendências críticas",
                "Nenhuma pendência crítica",
                "Regular",
            ),
        ] {
            if !entries.iter().any(|entry| entry.section == section) {
                entries.push(OperationalReportEntry {
                    section: section.to_owned(),
                    date: date.to_string(),
                    shift: String::new(),
                    resident: String::new(),
                    detail: detail.to_owned(),
                    status: status.to_owned(),
                });
            }
        }
        for entry in entries {
            let cells = [
                entry.section,
                entry.date,
                entry.shift,
                entry.resident,
                entry.detail,
                entry.status,
            ];
            csv.push_str(
                &cells
                    .iter()
                    .map(|cell| csv_cell(cell))
                    .collect::<Vec<_>>()
                    .join(","),
            );
            csv.push_str("\r\n");
        }
        Ok(csv)
    }
}

fn validate_required(
    value: &str,
    max_bytes: usize,
    message: &'static str,
) -> Result<String, ManagementError> {
    let value = value.trim();
    if value.is_empty() || value.len() > max_bytes {
        return Err(ManagementError::InvalidInput(message));
    }
    Ok(value.to_owned())
}

pub fn validate_password(password: &str) -> Result<(), ManagementError> {
    if password.chars().count() < 10 || password.len() > 1024 {
        return Err(ManagementError::InvalidInput(
            "a senha deve ter no mínimo 10 caracteres e no máximo 1024 bytes",
        ));
    }
    Ok(())
}

fn validate_phase(phase: &str) -> Result<&'static str, ManagementError> {
    match phase {
        "acolhimento" => Ok("acolhimento"),
        "adaptacao" => Ok("adaptacao"),
        "autonomia" => Ok("autonomia"),
        "reintegracao" => Ok("reintegracao"),
        _ => Err(ManagementError::InvalidInput("fase do morador inválida")),
    }
}

pub fn validate_user_status_change(
    actor_id: Uuid,
    user_id: Uuid,
    active: bool,
) -> Result<(), ManagementError> {
    if !active && actor_id == user_id {
        return Err(ManagementError::SelfDeactivation);
    }
    Ok(())
}

fn is_valid_email(email: &str) -> bool {
    if email.is_empty()
        || email.len() > 254
        || email
            .chars()
            .any(|character| character.is_whitespace() || character.is_control())
    {
        return false;
    }
    let Some((local, domain)) = email.split_once('@') else {
        return false;
    };
    !local.is_empty()
        && !domain.is_empty()
        && !domain.contains('@')
        && domain.contains('.')
        && !domain.starts_with('.')
        && !domain.ends_with('.')
}

fn csv_cell(value: &str) -> String {
    let value = if value
        .chars()
        .next()
        .is_some_and(|character| matches!(character, '=' | '+' | '-' | '@' | '\t' | '\r' | '\n'))
    {
        format!("'{value}")
    } else {
        value.to_owned()
    };
    format!("\"{}\"", value.replace('"', "\"\""))
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::{
        csv_cell, is_valid_email, validate_password, validate_user_status_change, ManagementError,
    };

    #[test]
    fn password_minimum_is_ten_characters() {
        assert!(validate_password("Senha123!").is_err());
        assert!(validate_password("SenhaForte123!").is_ok());
        assert!(validate_password("áááááááááá").is_ok());
    }

    #[test]
    fn coordinator_cannot_deactivate_self_but_can_reactivate_self() {
        let user_id = Uuid::from_u128(10);
        assert!(matches!(
            validate_user_status_change(user_id, user_id, false),
            Err(ManagementError::SelfDeactivation)
        ));
        assert!(validate_user_status_change(user_id, user_id, true).is_ok());
        assert!(validate_user_status_change(user_id, Uuid::from_u128(11), false).is_ok());
    }

    #[test]
    fn csv_escapes_quotes_commas_line_breaks_and_formula_prefixes() {
        assert_eq!(
            csv_cell("Nome, \"Teste\"\r\nOutro"),
            "\"Nome, \"\"Teste\"\"\r\nOutro\""
        );
        assert_eq!(csv_cell("=1+1"), "\"'=1+1\"");
        assert_eq!(csv_cell("\n=1+1"), "\"'\n=1+1\"");
    }

    #[test]
    fn email_validation_rejects_malformed_addresses() {
        assert!(is_valid_email("coord@srt.local"));
        assert!(!is_valid_email("@"));
        assert!(!is_valid_email("a b@srt.local"));
        assert!(!is_valid_email("coord@localhost"));
        assert!(!is_valid_email("coord@.local"));
    }
}

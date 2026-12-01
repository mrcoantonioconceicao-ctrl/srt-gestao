use std::sync::Arc;

use chrono::NaiveDate;
use thiserror::Error;
use uuid::Uuid;

use super::ShiftRepository;
use crate::domain::{Evolution, Handover, Shift, ShiftType};

#[derive(Debug, Error)]
pub enum AppError {
    #[error("conteúdo obrigatório")]
    EmptyContent,
    #[error("conteúdo excede o limite de 10000 bytes")]
    ContentTooLong,
    #[error("turno ou residente não encontrado nesta unidade")]
    NotFound,
    #[error(transparent)]
    Database(sqlx::Error),
}

impl From<sqlx::Error> for AppError {
    fn from(error: sqlx::Error) -> Self {
        match error {
            sqlx::Error::RowNotFound => Self::NotFound,
            other => Self::Database(other),
        }
    }
}

pub struct ShiftService {
    repository: Arc<dyn ShiftRepository>,
}

impl ShiftService {
    pub fn new(repository: Arc<dyn ShiftRepository>) -> Self {
        Self { repository }
    }

    pub async fn list_shifts(
        &self,
        unit_id: Uuid,
        date: NaiveDate,
    ) -> Result<Vec<Shift>, AppError> {
        Ok(self.repository.list_shifts(unit_id, date).await?)
    }

    pub async fn create_shift(
        &self,
        unit_id: Uuid,
        actor_id: Uuid,
        date: NaiveDate,
        shift_type: ShiftType,
    ) -> Result<(Shift, bool), AppError> {
        Ok(self
            .repository
            .create_shift(unit_id, actor_id, date, shift_type)
            .await?)
    }

    pub async fn list_handovers(
        &self,
        unit_id: Uuid,
        shift_id: Uuid,
    ) -> Result<Vec<Handover>, AppError> {
        Ok(self.repository.list_handovers(unit_id, shift_id).await?)
    }

    pub async fn list_evolutions(
        &self,
        unit_id: Uuid,
        shift_id: Uuid,
    ) -> Result<Vec<Evolution>, AppError> {
        Ok(self.repository.list_evolutions(unit_id, shift_id).await?)
    }

    pub async fn create_handover(
        &self,
        unit_id: Uuid,
        shift_id: Uuid,
        author_id: Option<Uuid>,
        content: String,
    ) -> Result<Handover, AppError> {
        let content = validate_content(content)?;
        Ok(self
            .repository
            .create_handover(unit_id, shift_id, author_id, &content)
            .await?)
    }

    pub async fn create_evolution(
        &self,
        unit_id: Uuid,
        shift_id: Uuid,
        resident_id: Uuid,
        author_id: Option<Uuid>,
        content: String,
    ) -> Result<Evolution, AppError> {
        let content = validate_content(content)?;
        Ok(self
            .repository
            .create_evolution(unit_id, shift_id, resident_id, author_id, &content)
            .await?)
    }
}

fn validate_content(content: String) -> Result<String, AppError> {
    let content = content.trim();
    if content.is_empty() {
        return Err(AppError::EmptyContent);
    }
    if content.len() > 10_000 {
        return Err(AppError::ContentTooLong);
    }
    Ok(content.to_owned())
}

#[cfg(test)]
mod tests {
    use super::{validate_content, AppError};

    #[test]
    fn trims_content_before_saving() {
        assert_eq!(
            validate_content("  evolução  ".to_owned()).unwrap(),
            "evolução"
        );
    }

    #[test]
    fn rejects_empty_content() {
        assert!(matches!(
            validate_content(" \n ".to_owned()),
            Err(AppError::EmptyContent)
        ));
    }

    #[test]
    fn enforces_content_limit_in_utf8_bytes() {
        assert!(matches!(
            validate_content("é".repeat(5_001)),
            Err(AppError::ContentTooLong)
        ));
    }
}

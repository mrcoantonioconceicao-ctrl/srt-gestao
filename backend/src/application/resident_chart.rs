use std::sync::Arc;

use async_trait::async_trait;
use thiserror::Error;
use uuid::Uuid;

use crate::domain::resident_chart::{ChartEventType, ResidentChart};

#[derive(Debug, Error)]
pub enum ResidentChartError {
    #[error("morador não encontrado nesta unidade")]
    NotFound,
    #[error(transparent)]
    Database(sqlx::Error),
}

impl From<sqlx::Error> for ResidentChartError {
    fn from(error: sqlx::Error) -> Self {
        match error {
            sqlx::Error::RowNotFound => Self::NotFound,
            other => Self::Database(other),
        }
    }
}

#[async_trait]
pub trait ResidentChartRepository: Send + Sync {
    async fn chart(
        &self,
        unit_id: Uuid,
        actor_id: Uuid,
        resident_id: Uuid,
        event_type: Option<ChartEventType>,
    ) -> Result<ResidentChart, ResidentChartError>;
}

pub struct ResidentChartService {
    repository: Arc<dyn ResidentChartRepository>,
}

impl ResidentChartService {
    pub fn new(repository: Arc<dyn ResidentChartRepository>) -> Self {
        Self { repository }
    }

    pub async fn chart(
        &self,
        unit_id: Uuid,
        actor_id: Uuid,
        resident_id: Uuid,
        event_type: Option<ChartEventType>,
    ) -> Result<ResidentChart, ResidentChartError> {
        self.repository
            .chart(unit_id, actor_id, resident_id, event_type)
            .await
    }
}

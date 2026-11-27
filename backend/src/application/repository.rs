use async_trait::async_trait;
use chrono::NaiveDate;
use uuid::Uuid;

use crate::domain::{Evolution, Handover, Resident, Shift};

#[async_trait]
pub trait ShiftRepository: Send + Sync {
    async fn list_residents(&self, unit_id: Uuid) -> Result<Vec<Resident>, sqlx::Error>;
    async fn list_shifts(&self, unit_id: Uuid, date: NaiveDate) -> Result<Vec<Shift>, sqlx::Error>;
    async fn list_handovers(
        &self,
        unit_id: Uuid,
        shift_id: Uuid,
    ) -> Result<Vec<Handover>, sqlx::Error>;
    async fn list_evolutions(
        &self,
        unit_id: Uuid,
        shift_id: Uuid,
    ) -> Result<Vec<Evolution>, sqlx::Error>;
    async fn create_handover(
        &self,
        unit_id: Uuid,
        shift_id: Uuid,
        author_id: Option<Uuid>,
        content: &str,
    ) -> Result<Handover, sqlx::Error>;
    async fn create_evolution(
        &self,
        unit_id: Uuid,
        shift_id: Uuid,
        resident_id: Uuid,
        author_id: Option<Uuid>,
        content: &str,
    ) -> Result<Evolution, sqlx::Error>;
}

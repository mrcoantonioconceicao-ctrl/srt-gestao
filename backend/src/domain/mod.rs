use chrono::{DateTime, NaiveDate, Utc};
use serde::Serialize;
use sqlx::FromRow;
use uuid::Uuid;

#[derive(Debug, Serialize, FromRow)]
pub struct Resident {
    pub id: Uuid,
    pub unit_id: Uuid,
    pub full_name: String,
    pub active: bool,
}

#[derive(Debug, Serialize, FromRow)]
pub struct Shift {
    pub id: Uuid,
    pub unit_id: Uuid,
    pub shift_date: NaiveDate,
    pub shift_type: String,
}

#[derive(Debug, Serialize, FromRow)]
pub struct Handover {
    pub id: Uuid,
    pub unit_id: Uuid,
    pub shift_id: Uuid,
    pub content: String,
    pub author_id: Option<Uuid>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, FromRow)]
pub struct Evolution {
    pub id: Uuid,
    pub unit_id: Uuid,
    pub shift_id: Uuid,
    pub resident_id: Uuid,
    pub content: String,
    pub author_id: Option<Uuid>,
    pub occurred_at: DateTime<Utc>,
}

pub mod auth;
pub mod compliance;
pub mod medications;

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ShiftType {
    Morning,
    Afternoon,
    Night,
}

impl ShiftType {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Morning => "morning",
            Self::Afternoon => "afternoon",
            Self::Night => "night",
        }
    }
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

pub mod assistant;
pub mod auth;
pub mod compliance;
pub mod medication_scan;
pub mod medications;
pub mod resident_chart;

#[cfg(test)]
mod shift_type_tests {
    use super::ShiftType;

    #[test]
    fn shift_type_accepts_only_database_values() {
        assert_eq!(
            serde_json::from_str::<ShiftType>("\"morning\"")
                .expect("morning should be a valid shift type")
                .as_str(),
            "morning"
        );
        assert!(serde_json::from_str::<ShiftType>("\"day\"").is_err());
    }
}

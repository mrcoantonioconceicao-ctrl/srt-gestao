use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use thiserror::Error;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PrescriptionStatus {
    Active,
    Paused,
    Cancelled,
}

impl PrescriptionStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Paused => "paused",
            Self::Cancelled => "cancelled",
        }
    }
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AdministrationStatus {
    Administered,
    Refused,
    Pending,
}

impl AdministrationStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Administered => "administered",
            Self::Refused => "refused",
            Self::Pending => "pending",
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct MedicationPrescription {
    pub id: Uuid,
    pub unit_id: Uuid,
    pub resident_id: Uuid,
    pub resident_name: String,
    pub medication_name: String,
    pub dosage: String,
    pub posology: String,
    pub expires_at: NaiveDate,
    pub stock_quantity: i32,
    pub low_stock_threshold: i32,
    pub alert_expiration: bool,
    pub status: PrescriptionStatus,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct MedicationSummary {
    pub ativas: i64,
    pub a_vencer_10_dias: i64,
    pub vencidas: i64,
    pub estoque_baixo: i64,
    pub estoque_zerado: i64,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct MedicationDashboard {
    pub prescriptions: Vec<MedicationPrescription>,
    pub summary: MedicationSummary,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct MedicationAdministration {
    pub id: Uuid,
    pub unit_id: Uuid,
    pub prescription_id: Uuid,
    pub dose: String,
    pub scheduled_at: DateTime<Utc>,
    pub administered_at: Option<DateTime<Utc>>,
    pub status: AdministrationStatus,
    pub notes: Option<String>,
    pub recorded_by: Option<Uuid>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Serialize)]
pub struct MedicationAdministrationResult {
    pub administration: MedicationAdministration,
    pub stock_quantity: i32,
    pub low_stock: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExpiryState {
    Expired,
    ExpiresWithinTenDays,
    Valid,
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum StockError {
    #[error("estoque insuficiente")]
    InsufficientStock,
}

pub fn is_low_stock(stock_quantity: i32, low_stock_threshold: i32) -> bool {
    stock_quantity > 0 && stock_quantity <= low_stock_threshold
}

pub fn stock_after_administration(
    stock_quantity: i32,
    status: AdministrationStatus,
) -> Result<i32, StockError> {
    if status != AdministrationStatus::Administered {
        return Ok(stock_quantity);
    }
    stock_quantity
        .checked_sub(1)
        .filter(|remaining| *remaining >= 0)
        .ok_or(StockError::InsufficientStock)
}

pub fn expiry_state(expires_at: NaiveDate, today: NaiveDate) -> ExpiryState {
    if expires_at < today {
        ExpiryState::Expired
    } else if expires_at <= today + chrono::Duration::days(10) {
        ExpiryState::ExpiresWithinTenDays
    } else {
        ExpiryState::Valid
    }
}

#[cfg(test)]
mod tests {
    use chrono::{Duration, NaiveDate};

    use super::{
        expiry_state, is_low_stock, stock_after_administration, AdministrationStatus, ExpiryState,
        StockError,
    };

    #[test]
    fn low_stock_is_positive_and_at_or_below_threshold() {
        assert!(is_low_stock(2, 2));
        assert!(!is_low_stock(0, 2));
        assert!(!is_low_stock(3, 2));
    }

    #[test]
    fn refusal_and_pending_do_not_deduct_stock() {
        assert_eq!(
            stock_after_administration(3, AdministrationStatus::Refused),
            Ok(3)
        );
        assert_eq!(
            stock_after_administration(3, AdministrationStatus::Pending),
            Ok(3)
        );
    }

    #[test]
    fn administration_deducts_one_and_rejects_empty_stock() {
        assert_eq!(
            stock_after_administration(1, AdministrationStatus::Administered),
            Ok(0)
        );
        assert_eq!(
            stock_after_administration(0, AdministrationStatus::Administered),
            Err(StockError::InsufficientStock)
        );
    }

    #[test]
    fn expiration_window_includes_today_and_day_ten() {
        let today = NaiveDate::from_ymd_opt(2026, 11, 26).expect("valid date");
        assert_eq!(
            expiry_state(today, today),
            ExpiryState::ExpiresWithinTenDays
        );
        assert_eq!(
            expiry_state(today + Duration::days(10), today),
            ExpiryState::ExpiresWithinTenDays
        );
        assert_eq!(
            expiry_state(today + Duration::days(11), today),
            ExpiryState::Valid
        );
        assert_eq!(
            expiry_state(today - Duration::days(1), today),
            ExpiryState::Expired
        );
    }
}

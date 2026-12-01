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

#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum StockMovementOperation {
    In,
    Out,
}

impl StockMovementOperation {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::In => "in",
            Self::Out => "out",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExternalMedicationMovement {
    pub external_event_id: String,
    pub prescription_id: Uuid,
    pub operation: StockMovementOperation,
    pub quantity: i32,
}

impl ExternalMedicationMovement {
    pub fn new(
        external_event_id: String,
        prescription_id: Uuid,
        operation: StockMovementOperation,
        quantity: i32,
    ) -> Result<Self, MovementValidationError> {
        let external_event_id = external_event_id.trim().to_owned();
        if external_event_id.is_empty() {
            return Err(MovementValidationError::MissingEventId);
        }
        if external_event_id.len() > 200 {
            return Err(MovementValidationError::EventIdTooLong);
        }
        if quantity <= 0 {
            return Err(MovementValidationError::InvalidQuantity);
        }
        Ok(Self {
            external_event_id,
            prescription_id,
            operation,
            quantity,
        })
    }

    pub fn matches_request(&self, other: &Self) -> bool {
        self == other
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MovementValidationError {
    MissingEventId,
    EventIdTooLong,
    InvalidQuantity,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StockMovementError {
    InvalidQuantity,
    InsufficientStock,
    Overflow,
}

#[derive(Debug, Serialize)]
pub struct MedicationSyncResult {
    pub event_id: Uuid,
    pub external_event_id: String,
    pub prescription_id: Uuid,
    pub operation: StockMovementOperation,
    pub quantity: i32,
    pub stock_before: i32,
    pub stock_after: i32,
    pub replayed: bool,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct MedicationPrescription {
    pub id: Uuid,
    pub unit_id: Uuid,
    pub resident_id: Uuid,
    pub resident_name: String,
    pub medication_name: String,
    #[serde(default)]
    pub active_ingredient: Option<String>,
    pub dosage: String,
    #[serde(default)]
    pub pharmaceutical_form: Option<String>,
    pub posology: String,
    pub expires_at: NaiveDate,
    #[serde(default)]
    pub batch_number: Option<String>,
    #[serde(default)]
    pub barcode: Option<String>,
    #[serde(default)]
    pub is_high_alert: bool,
    #[serde(default)]
    pub nursing_notes: Option<String>,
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

pub fn stock_after_movement(
    stock_quantity: i32,
    quantity: i32,
    operation: StockMovementOperation,
) -> Result<i32, StockMovementError> {
    if quantity <= 0 {
        return Err(StockMovementError::InvalidQuantity);
    }
    match operation {
        StockMovementOperation::In => stock_quantity
            .checked_add(quantity)
            .ok_or(StockMovementError::Overflow),
        StockMovementOperation::Out => stock_quantity
            .checked_sub(quantity)
            .filter(|remaining| *remaining >= 0)
            .ok_or(StockMovementError::InsufficientStock),
    }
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
        AdministrationStatus, ExpiryState, ExternalMedicationMovement, MovementValidationError,
        StockError, StockMovementError, StockMovementOperation, expiry_state, is_low_stock,
        stock_after_administration, stock_after_movement,
    };
    use uuid::Uuid;

    #[test]
    fn external_movement_requires_nonempty_id_and_positive_quantity() {
        let prescription_id = Uuid::from_u128(1);
        assert_eq!(
            ExternalMedicationMovement::new(
                "  ".to_owned(),
                prescription_id,
                StockMovementOperation::In,
                1
            ),
            Err(MovementValidationError::MissingEventId)
        );
        assert_eq!(
            ExternalMedicationMovement::new(
                "event-1".to_owned(),
                prescription_id,
                StockMovementOperation::Out,
                0
            ),
            Err(MovementValidationError::InvalidQuantity)
        );
        assert_eq!(
            ExternalMedicationMovement::new(
                "x".repeat(201),
                prescription_id,
                StockMovementOperation::In,
                1
            ),
            Err(MovementValidationError::EventIdTooLong)
        );
        assert_eq!(
            ExternalMedicationMovement::new(
                "event-1".to_owned(),
                prescription_id,
                StockMovementOperation::Out,
                -1
            ),
            Err(MovementValidationError::InvalidQuantity)
        );
    }

    #[test]
    fn external_event_id_is_idempotent_only_for_the_same_payload() {
        let event = ExternalMedicationMovement::new(
            " event-1 ".to_owned(),
            Uuid::from_u128(1),
            StockMovementOperation::In,
            4,
        )
        .expect("valid movement");
        let retry = ExternalMedicationMovement::new(
            "event-1".to_owned(),
            Uuid::from_u128(1),
            StockMovementOperation::In,
            4,
        )
        .expect("valid retry");
        let conflicting_reuse = ExternalMedicationMovement::new(
            "event-1".to_owned(),
            Uuid::from_u128(1),
            StockMovementOperation::Out,
            4,
        )
        .expect("valid movement");

        assert!(event.matches_request(&retry));
        assert!(!event.matches_request(&conflicting_reuse));
    }

    #[test]
    fn stock_movement_rejects_insufficient_stock_and_overflow() {
        assert_eq!(
            stock_after_movement(3, 2, StockMovementOperation::In),
            Ok(5)
        );
        assert_eq!(
            stock_after_movement(3, 3, StockMovementOperation::Out),
            Ok(0)
        );
        assert_eq!(
            stock_after_movement(2, 3, StockMovementOperation::Out),
            Err(StockMovementError::InsufficientStock)
        );
        assert_eq!(
            stock_after_movement(i32::MAX, 1, StockMovementOperation::In),
            Err(StockMovementError::Overflow)
        );
    }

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

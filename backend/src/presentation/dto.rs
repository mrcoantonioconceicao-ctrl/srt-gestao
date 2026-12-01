use chrono::{DateTime, NaiveDate, Utc};
use serde::Deserialize;
use uuid::Uuid;

use crate::{
    application::compliance::{CompletePasInput, CreateAttendanceInput, CreatePasInput},
    application::medications::{AdministrationInput, PrescriptionInput},
    domain::compliance::{CriticalPendencyKind, PasPlanType},
    domain::{
        medications::{AdministrationStatus, PrescriptionStatus, StockMovementOperation},
        ShiftType,
    },
};

#[derive(Deserialize)]
pub struct UnitQuery {
    pub unit_id: Option<Uuid>,
}

#[derive(Deserialize)]
pub struct CriticalPendencyQuery {
    pub kind: Option<CriticalPendencyKind>,
}

#[derive(Deserialize)]
pub struct PasPlanWrite {
    #[serde(default)]
    pub unit_id: Option<Uuid>,
    pub resident_id: Uuid,
    pub plan_type: PasPlanType,
    pub due_date: NaiveDate,
    pub summary: Option<String>,
    #[serde(default)]
    pub responsible_name: String,
    pub recorded_by: Option<Uuid>,
}

impl From<PasPlanWrite> for CreatePasInput {
    fn from(value: PasPlanWrite) -> Self {
        Self {
            resident_id: value.resident_id,
            plan_type: value.plan_type,
            due_date: value.due_date,
            summary: value.summary,
            responsible_name: value.responsible_name,
            recorded_by: value.recorded_by,
        }
    }
}

#[derive(Deserialize)]
pub struct CompletePasWrite {
    #[serde(default)]
    pub unit_id: Option<Uuid>,
    pub summary: Option<String>,
    pub recorded_by: Option<Uuid>,
}

impl From<CompletePasWrite> for CompletePasInput {
    fn from(value: CompletePasWrite) -> Self {
        Self {
            summary: value.summary,
            recorded_by: value.recorded_by,
        }
    }
}

#[derive(Deserialize)]
pub struct TechnicalAttendanceWrite {
    #[serde(default)]
    pub unit_id: Option<Uuid>,
    pub resident_id: Uuid,
    pub attended_at: DateTime<Utc>,
    pub professional_role: String,
    pub notes: Option<String>,
    pub recorded_by: Option<Uuid>,
}

impl From<TechnicalAttendanceWrite> for CreateAttendanceInput {
    fn from(value: TechnicalAttendanceWrite) -> Self {
        Self {
            resident_id: value.resident_id,
            attended_at: value.attended_at,
            professional_role: value.professional_role,
            notes: value.notes,
            recorded_by: value.recorded_by,
        }
    }
}

#[derive(Deserialize)]
pub struct ShiftQuery {
    pub unit_id: Option<Uuid>,
    pub date: chrono::NaiveDate,
}

#[derive(Deserialize)]
pub struct CreateShiftWrite {
    pub shift_date: NaiveDate,
    pub shift_type: ShiftType,
}

#[derive(Deserialize)]
pub struct CreateHandover {
    #[serde(default)]
    pub unit_id: Option<Uuid>,
    pub author_id: Option<Uuid>,
    pub content: String,
}

#[derive(Deserialize)]
pub struct CreateEvolution {
    #[serde(default)]
    pub unit_id: Option<Uuid>,
    pub resident_id: Uuid,
    pub author_id: Option<Uuid>,
    pub content: String,
}

#[derive(Deserialize)]
pub struct PrescriptionWrite {
    #[serde(default)]
    pub unit_id: Option<Uuid>,
    pub resident_id: Uuid,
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
    pub status: Option<PrescriptionStatus>,
    pub recorded_by: Option<Uuid>,
}

impl PrescriptionWrite {
    pub fn into_input(self, default_status: PrescriptionStatus) -> PrescriptionInput {
        PrescriptionInput {
            resident_id: self.resident_id,
            medication_name: self.medication_name,
            active_ingredient: self.active_ingredient,
            dosage: self.dosage,
            pharmaceutical_form: self.pharmaceutical_form,
            posology: self.posology,
            expires_at: self.expires_at,
            batch_number: self.batch_number,
            barcode: self.barcode,
            is_high_alert: self.is_high_alert,
            nursing_notes: self.nursing_notes,
            stock_quantity: self.stock_quantity,
            low_stock_threshold: self.low_stock_threshold,
            alert_expiration: self.alert_expiration,
            status: self.status.unwrap_or(default_status),
            recorded_by: self.recorded_by,
        }
    }
}

#[derive(Deserialize)]
pub struct RegisterAdministration {
    #[serde(default)]
    pub unit_id: Option<Uuid>,
    pub scheduled_at: DateTime<Utc>,
    pub administered_at: Option<DateTime<Utc>>,
    pub status: AdministrationStatus,
    pub notes: Option<String>,
    pub recorded_by: Option<Uuid>,
}

#[derive(Deserialize)]
pub struct ExternalMedicationMovementWrite {
    pub external_event_id: String,
    pub prescription_id: Uuid,
    pub operation: StockMovementOperation,
    pub quantity: i32,
}

impl From<RegisterAdministration> for AdministrationInput {
    fn from(value: RegisterAdministration) -> Self {
        Self {
            scheduled_at: value.scheduled_at,
            administered_at: value.administered_at,
            status: value.status,
            notes: value.notes,
            recorded_by: value.recorded_by,
        }
    }
}

use std::sync::Arc;

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use thiserror::Error;
use uuid::Uuid;

use crate::domain::medications::{
    AdministrationStatus, ExternalMedicationMovement, MedicationAdministrationResult,
    MedicationDashboard, MedicationPrescription, MedicationSyncResult, MovementValidationError,
    PrescriptionStatus, StockMovementError, StockMovementOperation,
};

#[derive(Debug, Error)]
pub enum MedicationError {
    #[error("{0}")]
    InvalidInput(&'static str),
    #[error("prescrição ou morador não encontrado nesta unidade")]
    NotFound,
    #[error("estoque insuficiente para administrar a dose")]
    InsufficientStock,
    #[error("prescrição não está ativa")]
    InactivePrescription,
    #[error("prescrição vencida; administração não permitida")]
    ExpiredPrescription,
    #[error("external_event_id já foi usado com outro conteúdo")]
    ExternalEventConflict,
    #[error("movimento excede o limite de estoque suportado")]
    StockOverflow,
    #[error(transparent)]
    Database(sqlx::Error),
}

impl From<sqlx::Error> for MedicationError {
    fn from(error: sqlx::Error) -> Self {
        match error {
            sqlx::Error::RowNotFound => Self::NotFound,
            other => Self::Database(other),
        }
    }
}

pub struct PrescriptionInput {
    pub resident_id: Uuid,
    pub medication_name: String,
    pub active_ingredient: Option<String>,
    pub dosage: String,
    pub pharmaceutical_form: Option<String>,
    pub posology: String,
    pub expires_at: NaiveDate,
    pub batch_number: Option<String>,
    pub barcode: Option<String>,
    pub is_high_alert: bool,
    pub nursing_notes: Option<String>,
    pub stock_quantity: i32,
    pub low_stock_threshold: i32,
    pub alert_expiration: bool,
    pub status: PrescriptionStatus,
    pub recorded_by: Option<Uuid>,
}

pub struct AdministrationInput {
    pub scheduled_at: DateTime<Utc>,
    pub administered_at: Option<DateTime<Utc>>,
    pub status: AdministrationStatus,
    pub notes: Option<String>,
    pub recorded_by: Option<Uuid>,
}

#[async_trait]
pub trait MedicationRepository: Send + Sync {
    async fn dashboard(&self, unit_id: Uuid) -> Result<MedicationDashboard, MedicationError>;
    async fn create_prescription(
        &self,
        unit_id: Uuid,
        input: PrescriptionInput,
    ) -> Result<MedicationPrescription, MedicationError>;
    async fn update_prescription(
        &self,
        unit_id: Uuid,
        prescription_id: Uuid,
        input: PrescriptionInput,
    ) -> Result<MedicationPrescription, MedicationError>;
    async fn register_administration(
        &self,
        unit_id: Uuid,
        prescription_id: Uuid,
        input: AdministrationInput,
    ) -> Result<MedicationAdministrationResult, MedicationError>;
    async fn sync_external_movement(
        &self,
        unit_id: Uuid,
        actor_id: Uuid,
        movement: ExternalMedicationMovement,
    ) -> Result<MedicationSyncResult, MedicationError>;
}

pub struct MedicationService {
    repository: Arc<dyn MedicationRepository>,
}

impl MedicationService {
    pub fn new(repository: Arc<dyn MedicationRepository>) -> Self {
        Self { repository }
    }

    pub async fn dashboard(&self, unit_id: Uuid) -> Result<MedicationDashboard, MedicationError> {
        self.repository.dashboard(unit_id).await
    }

    pub async fn create_prescription(
        &self,
        unit_id: Uuid,
        mut input: PrescriptionInput,
    ) -> Result<MedicationPrescription, MedicationError> {
        validate_prescription(&mut input)?;
        self.repository.create_prescription(unit_id, input).await
    }

    pub async fn update_prescription(
        &self,
        unit_id: Uuid,
        prescription_id: Uuid,
        mut input: PrescriptionInput,
    ) -> Result<MedicationPrescription, MedicationError> {
        validate_prescription(&mut input)?;
        self.repository
            .update_prescription(unit_id, prescription_id, input)
            .await
    }

    pub async fn register_administration(
        &self,
        unit_id: Uuid,
        prescription_id: Uuid,
        mut input: AdministrationInput,
    ) -> Result<MedicationAdministrationResult, MedicationError> {
        if (input.status == AdministrationStatus::Administered) != input.administered_at.is_some() {
            return Err(MedicationError::InvalidInput(
                "administered_at deve existir somente para dose administrada",
            ));
        }
        if let Some(notes) = input.notes.as_mut() {
            *notes = notes.trim().to_owned();
            if notes.is_empty() {
                input.notes = None;
            } else if notes.len() > 2_000 {
                return Err(MedicationError::InvalidInput(
                    "observações excedem o limite de 2000 bytes",
                ));
            }
        }
        self.repository
            .register_administration(unit_id, prescription_id, input)
            .await
    }

    pub async fn sync_external_movement(
        &self,
        unit_id: Uuid,
        actor_id: Uuid,
        external_event_id: String,
        prescription_id: Uuid,
        operation: StockMovementOperation,
        quantity: i32,
    ) -> Result<MedicationSyncResult, MedicationError> {
        let movement = ExternalMedicationMovement::new(
            external_event_id,
            prescription_id,
            operation,
            quantity,
        )
        .map_err(|error| {
            let message = match error {
                MovementValidationError::MissingEventId => "external_event_id é obrigatório",
                MovementValidationError::EventIdTooLong => "external_event_id excede 200 bytes",
                MovementValidationError::InvalidQuantity => "quantidade deve ser positiva",
            };
            MedicationError::InvalidInput(message)
        })?;

        self.repository
            .sync_external_movement(unit_id, actor_id, movement)
            .await
    }
}

pub fn stock_movement_result(
    current_stock: i32,
    quantity: i32,
    operation: StockMovementOperation,
) -> Result<i32, MedicationError> {
    crate::domain::medications::stock_after_movement(current_stock, quantity, operation).map_err(
        |error| match error {
            StockMovementError::InvalidQuantity => {
                MedicationError::InvalidInput("quantidade deve ser positiva")
            }
            StockMovementError::InsufficientStock => MedicationError::InsufficientStock,
            StockMovementError::Overflow => MedicationError::StockOverflow,
        },
    )
}

fn validate_prescription(input: &mut PrescriptionInput) -> Result<(), MedicationError> {
    input.medication_name = normalized_required(&input.medication_name, 200, "medicamento")?;
    input.active_ingredient =
        normalized_optional(input.active_ingredient.take(), 200, "princípio ativo")?;
    input.dosage = normalized_required(&input.dosage, 100, "dosagem")?;
    input.pharmaceutical_form =
        normalized_optional(input.pharmaceutical_form.take(), 100, "forma farmacêutica")?;
    input.posology = normalized_required(&input.posology, 1_000, "posologia")?;
    input.batch_number = normalized_optional(input.batch_number.take(), 100, "lote")?;
    input.barcode = normalized_optional(input.barcode.take(), 100, "código de barras")?;
    input.nursing_notes = normalized_optional(
        input.nursing_notes.take(),
        2_000,
        "observações de enfermagem",
    )?;
    if input.stock_quantity < 0 || input.low_stock_threshold < 0 {
        return Err(MedicationError::InvalidInput(
            "estoque e limite de estoque devem ser não negativos",
        ));
    }
    Ok(())
}

fn normalized_optional(
    value: Option<String>,
    max_bytes: usize,
    field: &'static str,
) -> Result<Option<String>, MedicationError> {
    let Some(value) = value else {
        return Ok(None);
    };
    let value = value.trim();
    if value.is_empty() {
        return Ok(None);
    }
    if value.len() > max_bytes {
        return Err(MedicationError::InvalidInput(match field {
            "princípio ativo" => "princípio ativo excede 200 bytes",
            "forma farmacêutica" => "forma farmacêutica excede 100 bytes",
            "lote" => "lote excede 100 bytes",
            "código de barras" => "código de barras excede 100 bytes",
            _ => "observações de enfermagem excedem 2000 bytes",
        }));
    }
    Ok(Some(value.to_owned()))
}

fn normalized_required(
    value: &str,
    max_bytes: usize,
    field: &'static str,
) -> Result<String, MedicationError> {
    let value = value.trim();
    if value.is_empty() {
        return Err(MedicationError::InvalidInput(match field {
            "medicamento" => "medicamento é obrigatório",
            "dosagem" => "dosagem é obrigatória",
            _ => "posologia é obrigatória",
        }));
    }
    if value.len() > max_bytes {
        return Err(MedicationError::InvalidInput(match field {
            "medicamento" => "medicamento excede 200 bytes",
            "dosagem" => "dosagem excede 100 bytes",
            _ => "posologia excede 1000 bytes",
        }));
    }
    Ok(value.to_owned())
}

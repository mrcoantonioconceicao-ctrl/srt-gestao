use async_trait::async_trait;
use chrono::NaiveDate;
use serde::de::DeserializeOwned;
use serde_json::Value;
use sqlx::{FromRow, PgPool, Postgres, Transaction};
use uuid::Uuid;

use crate::{
    application::medications::{
        AdministrationInput, MedicationError, MedicationRepository, PrescriptionInput,
        stock_movement_result,
    },
    domain::medications::{
        AdministrationStatus, ExpiryState, ExternalMedicationMovement, MedicationAdministration,
        MedicationAdministrationResult, MedicationDashboard, MedicationPrescription,
        MedicationSyncResult, PrescriptionStatus, StockMovementOperation, expiry_state,
        is_low_stock, stock_after_administration,
    },
};

use super::audit::insert_audit;

pub struct PgMedicationRepository {
    pool: PgPool,
}

impl PgMedicationRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[derive(FromRow)]
struct LockedPrescription {
    dosage: String,
    stock_quantity: i32,
    low_stock_threshold: i32,
    status: String,
    expires_at: NaiveDate,
    today: NaiveDate,
}

#[derive(FromRow)]
struct LockedMovementPrescription {
    stock_quantity: i32,
    status: String,
}

#[derive(FromRow)]
struct ExistingMedicationSync {
    event_id: Uuid,
    prescription_id: Uuid,
    operation: String,
    quantity: i32,
    stock_before: i32,
    stock_after: i32,
}

#[async_trait]
impl MedicationRepository for PgMedicationRepository {
    async fn dashboard(&self, unit_id: Uuid) -> Result<MedicationDashboard, MedicationError> {
        let value = sqlx::query_scalar::<_, Value>(
            "WITH unit_prescriptions AS MATERIALIZED (
                 SELECT p.id, p.unit_id, p.resident_id, r.full_name AS resident_name,
                        p.medication_name, p.active_ingredient, p.dosage,
                        p.pharmaceutical_form, p.posology, p.expires_at,
                        p.batch_number, p.barcode, p.is_high_alert, p.nursing_notes,
                        p.stock_quantity, p.low_stock_threshold, p.alert_expiration,
                        p.status, p.created_at, p.updated_at
                 FROM prescriptions p
                 JOIN residents r
                   ON r.id = p.resident_id AND r.unit_id = p.unit_id
                 WHERE p.unit_id = $1
             ),
             summary AS (
                 SELECT
                     count(*) FILTER (WHERE status = 'active') AS ativas,
                     count(*) FILTER (
                         WHERE status = 'active' AND alert_expiration
                           AND expires_at BETWEEN CURRENT_DATE AND CURRENT_DATE + 10
                     ) AS a_vencer_10_dias,
                     count(*) FILTER (
                         WHERE status = 'active' AND expires_at < CURRENT_DATE
                     ) AS vencidas,
                     count(*) FILTER (
                         WHERE status = 'active' AND stock_quantity > 0
                           AND stock_quantity <= low_stock_threshold
                     ) AS estoque_baixo,
                     count(*) FILTER (
                         WHERE status = 'active' AND stock_quantity = 0
                     ) AS estoque_zerado
                 FROM unit_prescriptions
             ),
             prescription_list AS (
                 SELECT coalesce(
                     jsonb_agg(
                         to_jsonb(p)
                         ORDER BY p.resident_name, p.medication_name, p.expires_at
                     ),
                     '[]'::jsonb
                 ) AS items
                 FROM unit_prescriptions p
             )
             SELECT jsonb_build_object(
                 'prescriptions', prescription_list.items,
                 'summary', to_jsonb(summary)
             )
             FROM summary CROSS JOIN prescription_list",
        )
        .bind(unit_id)
        .fetch_one(&self.pool)
        .await?;

        decode_json(value)
    }

    async fn create_prescription(
        &self,
        unit_id: Uuid,
        input: PrescriptionInput,
    ) -> Result<MedicationPrescription, MedicationError> {
        let mut tx = self.pool.begin().await?;
        ensure_resident(&mut tx, unit_id, input.resident_id).await?;

        let id = sqlx::query_scalar::<_, Uuid>(
            "INSERT INTO prescriptions (
                 unit_id, resident_id, medication_name, active_ingredient, dosage,
                 pharmaceutical_form, posology, expires_at, batch_number, barcode,
                 is_high_alert, nursing_notes, stock_quantity, low_stock_threshold,
                 alert_expiration, status
             )
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16)
             RETURNING id",
        )
        .bind(unit_id)
        .bind(input.resident_id)
        .bind(&input.medication_name)
        .bind(&input.active_ingredient)
        .bind(&input.dosage)
        .bind(&input.pharmaceutical_form)
        .bind(&input.posology)
        .bind(input.expires_at)
        .bind(&input.batch_number)
        .bind(&input.barcode)
        .bind(input.is_high_alert)
        .bind(&input.nursing_notes)
        .bind(input.stock_quantity)
        .bind(input.low_stock_threshold)
        .bind(input.alert_expiration)
        .bind(input.status.as_str())
        .fetch_one(&mut *tx)
        .await?;

        let prescription = fetch_prescription(&mut tx, unit_id, id).await?;
        insert_audit(
            &mut tx,
            unit_id,
            input.recorded_by,
            "prescription",
            id,
            "created",
            serde_json::json!({ "after": prescription }),
        )
        .await?;
        tx.commit().await?;
        Ok(prescription)
    }

    async fn update_prescription(
        &self,
        unit_id: Uuid,
        prescription_id: Uuid,
        input: PrescriptionInput,
    ) -> Result<MedicationPrescription, MedicationError> {
        let mut tx = self.pool.begin().await?;
        ensure_resident(&mut tx, unit_id, input.resident_id).await?;

        let before = sqlx::query_scalar::<_, Value>(
            "SELECT to_jsonb(p) || jsonb_build_object('resident_name', r.full_name)
             FROM prescriptions p
             JOIN residents r
               ON r.id = p.resident_id AND r.unit_id = p.unit_id
             WHERE p.id = $1 AND p.unit_id = $2
             FOR UPDATE OF p",
        )
        .bind(prescription_id)
        .bind(unit_id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(MedicationError::NotFound)?;
        let before: MedicationPrescription = decode_json(before)?;

        sqlx::query(
            "UPDATE prescriptions
             SET resident_id = $3, medication_name = $4, active_ingredient = $5,
                 dosage = $6, pharmaceutical_form = $7, posology = $8,
                 expires_at = $9, batch_number = $10, barcode = $11,
                 is_high_alert = $12, nursing_notes = $13,
                 stock_quantity = $14, low_stock_threshold = $15,
                 alert_expiration = $16, status = $17, updated_at = now()
             WHERE id = $1 AND unit_id = $2",
        )
        .bind(prescription_id)
        .bind(unit_id)
        .bind(input.resident_id)
        .bind(&input.medication_name)
        .bind(&input.active_ingredient)
        .bind(&input.dosage)
        .bind(&input.pharmaceutical_form)
        .bind(&input.posology)
        .bind(input.expires_at)
        .bind(&input.batch_number)
        .bind(&input.barcode)
        .bind(input.is_high_alert)
        .bind(&input.nursing_notes)
        .bind(input.stock_quantity)
        .bind(input.low_stock_threshold)
        .bind(input.alert_expiration)
        .bind(input.status.as_str())
        .execute(&mut *tx)
        .await?;

        let after = fetch_prescription(&mut tx, unit_id, prescription_id).await?;
        insert_audit(
            &mut tx,
            unit_id,
            input.recorded_by,
            "prescription",
            prescription_id,
            "updated",
            serde_json::json!({ "before": before, "after": after }),
        )
        .await?;
        tx.commit().await?;
        Ok(after)
    }

    async fn register_administration(
        &self,
        unit_id: Uuid,
        prescription_id: Uuid,
        input: AdministrationInput,
    ) -> Result<MedicationAdministrationResult, MedicationError> {
        let mut tx = self.pool.begin().await?;
        let prescription = sqlx::query_as::<_, LockedPrescription>(
            "SELECT dosage, stock_quantity, low_stock_threshold, status, expires_at,
                    CURRENT_DATE AS today
             FROM prescriptions
             WHERE id = $1 AND unit_id = $2
             FOR UPDATE",
        )
        .bind(prescription_id)
        .bind(unit_id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(MedicationError::NotFound)?;

        if prescription.status != PrescriptionStatus::Active.as_str() {
            return Err(MedicationError::InactivePrescription);
        }
        if expiry_state(prescription.expires_at, prescription.today) == ExpiryState::Expired {
            return Err(MedicationError::ExpiredPrescription);
        }

        let stock_quantity = stock_after_administration(prescription.stock_quantity, input.status)
            .map_err(|_| MedicationError::InsufficientStock)?;

        if input.status == AdministrationStatus::Administered {
            sqlx::query(
                "UPDATE prescriptions
                 SET stock_quantity = $3, updated_at = now()
                 WHERE id = $1 AND unit_id = $2",
            )
            .bind(prescription_id)
            .bind(unit_id)
            .bind(stock_quantity)
            .execute(&mut *tx)
            .await?;
        }

        let administration_id = sqlx::query_scalar::<_, Uuid>(
            "INSERT INTO medication_administrations (
                 unit_id, prescription_id, dose, scheduled_at, administered_at,
                 status, notes, recorded_by
             )
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
             RETURNING id",
        )
        .bind(unit_id)
        .bind(prescription_id)
        .bind(&prescription.dosage)
        .bind(input.scheduled_at)
        .bind(input.administered_at)
        .bind(input.status.as_str())
        .bind(&input.notes)
        .bind(input.recorded_by)
        .fetch_one(&mut *tx)
        .await?;

        let administration = fetch_administration(&mut tx, unit_id, administration_id).await?;
        let action = match input.status {
            AdministrationStatus::Administered => "dose_administered",
            AdministrationStatus::Refused => "dose_refused",
            AdministrationStatus::Pending => "dose_pending",
        };
        insert_audit(
            &mut tx,
            unit_id,
            input.recorded_by,
            "medication_administration",
            administration_id,
            action,
            serde_json::json!({
                "administration": administration,
                "stock_before": prescription.stock_quantity,
                "stock_quantity": stock_quantity
            }),
        )
        .await?;
        if input.status == AdministrationStatus::Administered {
            insert_audit(
                &mut tx,
                unit_id,
                input.recorded_by,
                "prescription",
                prescription_id,
                "stock_deducted",
                serde_json::json!({
                    "administration_id": administration_id,
                    "stock_before": prescription.stock_quantity,
                    "stock_after": stock_quantity
                }),
            )
            .await?;
        }
        tx.commit().await?;

        Ok(MedicationAdministrationResult {
            administration,
            stock_quantity,
            low_stock: is_low_stock(stock_quantity, prescription.low_stock_threshold),
        })
    }

    async fn sync_external_movement(
        &self,
        unit_id: Uuid,
        actor_id: Uuid,
        movement: ExternalMedicationMovement,
    ) -> Result<MedicationSyncResult, MedicationError> {
        let mut tx = self.pool.begin().await?;
        sqlx::query("SELECT pg_advisory_xact_lock(hashtext($1), hashtext($2))")
            .bind(unit_id.to_string())
            .bind(&movement.external_event_id)
            .execute(&mut *tx)
            .await?;

        if let Some(existing) = sqlx::query_as::<_, ExistingMedicationSync>(
            "SELECT id AS event_id, prescription_id, operation, quantity,
                    stock_before, stock_after
             FROM medication_sync_events
             WHERE unit_id = $1 AND external_event_id = $2",
        )
        .bind(unit_id)
        .bind(&movement.external_event_id)
        .fetch_optional(&mut *tx)
        .await?
        {
            let existing_movement = ExternalMedicationMovement {
                external_event_id: movement.external_event_id.clone(),
                prescription_id: existing.prescription_id,
                operation: match existing.operation.as_str() {
                    "in" => StockMovementOperation::In,
                    "out" => StockMovementOperation::Out,
                    _ => {
                        return Err(MedicationError::Database(sqlx::Error::Protocol(
                            "invalid operation in medication sync event".to_owned(),
                        )));
                    }
                },
                quantity: existing.quantity,
            };
            if !movement.matches_request(&existing_movement) {
                return Err(MedicationError::ExternalEventConflict);
            }
            tx.commit().await?;
            return Ok(MedicationSyncResult {
                event_id: existing.event_id,
                external_event_id: movement.external_event_id,
                prescription_id: existing.prescription_id,
                operation: movement.operation,
                quantity: existing.quantity,
                stock_before: existing.stock_before,
                stock_after: existing.stock_after,
                replayed: true,
            });
        }

        let prescription = sqlx::query_as::<_, LockedMovementPrescription>(
            "SELECT stock_quantity, status
             FROM prescriptions
             WHERE id = $1 AND unit_id = $2
             FOR UPDATE",
        )
        .bind(movement.prescription_id)
        .bind(unit_id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(MedicationError::NotFound)?;
        if prescription.status != PrescriptionStatus::Active.as_str() {
            return Err(MedicationError::InactivePrescription);
        }
        let stock_after = stock_movement_result(
            prescription.stock_quantity,
            movement.quantity,
            movement.operation,
        )?;

        let event_id = sqlx::query_scalar::<_, Uuid>(
            "INSERT INTO medication_sync_events (
                 unit_id, external_event_id, prescription_id, operation, quantity,
                 stock_before, stock_after
             )
             VALUES ($1, $2, $3, $4, $5, $6, $7)
             RETURNING id",
        )
        .bind(unit_id)
        .bind(&movement.external_event_id)
        .bind(movement.prescription_id)
        .bind(movement.operation.as_str())
        .bind(movement.quantity)
        .bind(prescription.stock_quantity)
        .bind(stock_after)
        .fetch_one(&mut *tx)
        .await?;

        sqlx::query(
            "UPDATE prescriptions
             SET stock_quantity = $3, updated_at = now()
             WHERE id = $1 AND unit_id = $2",
        )
        .bind(movement.prescription_id)
        .bind(unit_id)
        .bind(stock_after)
        .execute(&mut *tx)
        .await?;
        let action = match movement.operation {
            crate::domain::medications::StockMovementOperation::In => "external_stock_in",
            crate::domain::medications::StockMovementOperation::Out => "external_stock_out",
        };
        insert_audit(
            &mut tx,
            unit_id,
            Some(actor_id),
            "medication_sync_event",
            event_id,
            action,
            serde_json::json!({
                "external_event_id": movement.external_event_id,
                "prescription_id": movement.prescription_id,
                "operation": movement.operation.as_str(),
                "quantity": movement.quantity,
                "stock_before": prescription.stock_quantity,
                "stock_after": stock_after,
            }),
        )
        .await?;
        tx.commit().await?;

        Ok(MedicationSyncResult {
            event_id,
            external_event_id: movement.external_event_id,
            prescription_id: movement.prescription_id,
            operation: movement.operation,
            quantity: movement.quantity,
            stock_before: prescription.stock_quantity,
            stock_after,
            replayed: false,
        })
    }
}

async fn ensure_resident(
    tx: &mut Transaction<'_, Postgres>,
    unit_id: Uuid,
    resident_id: Uuid,
) -> Result<(), MedicationError> {
    let exists: bool = sqlx::query_scalar(
        "SELECT EXISTS(
             SELECT 1 FROM residents
             WHERE id = $1 AND unit_id = $2 AND active = TRUE
         )",
    )
    .bind(resident_id)
    .bind(unit_id)
    .fetch_one(&mut **tx)
    .await?;
    if !exists {
        return Err(MedicationError::NotFound);
    }
    Ok(())
}

async fn fetch_prescription(
    tx: &mut Transaction<'_, Postgres>,
    unit_id: Uuid,
    prescription_id: Uuid,
) -> Result<MedicationPrescription, MedicationError> {
    let value = sqlx::query_scalar::<_, Value>(
        "SELECT to_jsonb(p) || jsonb_build_object('resident_name', r.full_name)
         FROM prescriptions p
         JOIN residents r
           ON r.id = p.resident_id AND r.unit_id = p.unit_id
         WHERE p.id = $1 AND p.unit_id = $2",
    )
    .bind(prescription_id)
    .bind(unit_id)
    .fetch_optional(&mut **tx)
    .await?
    .ok_or(MedicationError::NotFound)?;
    decode_json(value)
}

async fn fetch_administration(
    tx: &mut Transaction<'_, Postgres>,
    unit_id: Uuid,
    administration_id: Uuid,
) -> Result<MedicationAdministration, MedicationError> {
    let value = sqlx::query_scalar::<_, Value>(
        "SELECT to_jsonb(a)
         FROM medication_administrations a
         WHERE a.id = $1 AND a.unit_id = $2",
    )
    .bind(administration_id)
    .bind(unit_id)
    .fetch_optional(&mut **tx)
    .await?
    .ok_or(MedicationError::NotFound)?;
    decode_json(value)
}

fn decode_json<T: DeserializeOwned>(value: Value) -> Result<T, MedicationError> {
    serde_json::from_value(value)
        .map_err(|error| MedicationError::Database(sqlx::Error::Decode(Box::new(error))))
}

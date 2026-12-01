use async_trait::async_trait;
use sqlx::PgPool;
use uuid::Uuid;

use crate::{
    application::ShiftRepository,
    domain::{Evolution, Handover, Shift, ShiftType},
};

use super::audit::insert_audit;

pub struct PgShiftRepository {
    pool: PgPool,
}

impl PgShiftRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl ShiftRepository for PgShiftRepository {
    async fn list_shifts(
        &self,
        unit_id: Uuid,
        date: chrono::NaiveDate,
    ) -> Result<Vec<Shift>, sqlx::Error> {
        sqlx::query_as(
            "SELECT id, unit_id, shift_date, shift_type
             FROM shifts
             WHERE unit_id = $1 AND shift_date = $2
             ORDER BY shift_type",
        )
        .bind(unit_id)
        .bind(date)
        .fetch_all(&self.pool)
        .await
    }

    async fn create_shift(
        &self,
        unit_id: Uuid,
        actor_id: Uuid,
        date: chrono::NaiveDate,
        shift_type: ShiftType,
    ) -> Result<(Shift, bool), sqlx::Error> {
        let mut tx = self.pool.begin().await?;
        let inserted = sqlx::query_as::<_, Shift>(
            "INSERT INTO shifts (unit_id, shift_date, shift_type)
             VALUES ($1, $2, $3)
             ON CONFLICT (unit_id, shift_date, shift_type) DO NOTHING
             RETURNING id, unit_id, shift_date, shift_type",
        )
        .bind(unit_id)
        .bind(date)
        .bind(shift_type.as_str())
        .fetch_optional(&mut *tx)
        .await?;
        let (shift, created) = match inserted {
            Some(shift) => (shift, true),
            None => {
                let shift = sqlx::query_as::<_, Shift>(
                    "SELECT id, unit_id, shift_date, shift_type
                     FROM shifts
                     WHERE unit_id = $1 AND shift_date = $2 AND shift_type = $3",
                )
                .bind(unit_id)
                .bind(date)
                .bind(shift_type.as_str())
                .fetch_one(&mut *tx)
                .await?;
                (shift, false)
            }
        };

        if created {
            insert_audit(
                &mut tx,
                unit_id,
                Some(actor_id),
                "shift",
                shift.id,
                "created",
                serde_json::json!({
                    "shift_date": date,
                    "shift_type": shift_type.as_str(),
                }),
            )
            .await?;
        }

        tx.commit().await?;
        Ok((shift, created))
    }

    async fn list_handovers(
        &self,
        unit_id: Uuid,
        shift_id: Uuid,
    ) -> Result<Vec<Handover>, sqlx::Error> {
        sqlx::query_as(
            "SELECT id, unit_id, shift_id, content, author_id, created_at
             FROM shift_handovers
             WHERE unit_id = $1 AND shift_id = $2
             ORDER BY created_at DESC
             LIMIT 100",
        )
        .bind(unit_id)
        .bind(shift_id)
        .fetch_all(&self.pool)
        .await
    }

    async fn list_evolutions(
        &self,
        unit_id: Uuid,
        shift_id: Uuid,
    ) -> Result<Vec<Evolution>, sqlx::Error> {
        sqlx::query_as(
            "SELECT id, unit_id, shift_id, resident_id, content, author_id, occurred_at
             FROM evolutions
             WHERE unit_id = $1 AND shift_id = $2
             ORDER BY occurred_at DESC
             LIMIT 100",
        )
        .bind(unit_id)
        .bind(shift_id)
        .fetch_all(&self.pool)
        .await
    }

    async fn create_handover(
        &self,
        unit_id: Uuid,
        shift_id: Uuid,
        author_id: Option<Uuid>,
        content: &str,
    ) -> Result<Handover, sqlx::Error> {
        let mut tx = self.pool.begin().await?;
        let exists: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM shifts WHERE id = $1 AND unit_id = $2)",
        )
        .bind(shift_id)
        .bind(unit_id)
        .fetch_one(&mut *tx)
        .await?;
        if !exists {
            return Err(sqlx::Error::RowNotFound);
        }

        let handover = sqlx::query_as::<_, Handover>(
            "INSERT INTO shift_handovers (unit_id, shift_id, author_id, content)
             VALUES ($1, $2, $3, $4)
             RETURNING id, unit_id, shift_id, content, author_id, created_at",
        )
        .bind(unit_id)
        .bind(shift_id)
        .bind(author_id)
        .bind(content)
        .fetch_one(&mut *tx)
        .await?;

        insert_audit(
            &mut tx,
            unit_id,
            author_id,
            "shift_handover",
            handover.id,
            "created",
            serde_json::json!({ "shift_id": shift_id }),
        )
        .await?;
        tx.commit().await?;
        Ok(handover)
    }

    async fn create_evolution(
        &self,
        unit_id: Uuid,
        shift_id: Uuid,
        resident_id: Uuid,
        author_id: Option<Uuid>,
        content: &str,
    ) -> Result<Evolution, sqlx::Error> {
        let mut tx = self.pool.begin().await?;
        let valid_context: bool = sqlx::query_scalar(
            "SELECT EXISTS(
                 SELECT 1 FROM shifts s
                 JOIN residents r ON r.unit_id = s.unit_id
                 WHERE s.id = $1 AND s.unit_id = $2
                   AND r.id = $3 AND r.active = TRUE
             )",
        )
        .bind(shift_id)
        .bind(unit_id)
        .bind(resident_id)
        .fetch_one(&mut *tx)
        .await?;
        if !valid_context {
            return Err(sqlx::Error::RowNotFound);
        }

        let evolution = sqlx::query_as::<_, Evolution>(
            "INSERT INTO evolutions
                 (unit_id, shift_id, resident_id, author_id, content)
             VALUES ($1, $2, $3, $4, $5)
             RETURNING id, unit_id, shift_id, resident_id, content, author_id, occurred_at",
        )
        .bind(unit_id)
        .bind(shift_id)
        .bind(resident_id)
        .bind(author_id)
        .bind(content)
        .fetch_one(&mut *tx)
        .await?;

        insert_audit(
            &mut tx,
            unit_id,
            author_id,
            "evolution",
            evolution.id,
            "created",
            serde_json::json!({ "shift_id": shift_id, "resident_id": resident_id }),
        )
        .await?;
        tx.commit().await?;
        Ok(evolution)
    }
}

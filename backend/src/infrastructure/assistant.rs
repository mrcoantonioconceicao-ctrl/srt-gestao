use std::collections::BTreeMap;

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

use crate::{
    application::assistant::{
        complete_response, AssistantDraftResponse, AssistantError, AssistantRepository,
    },
    domain::assistant::{
        build_draft, AssistantTemplate, GroundedAttendance, GroundedFacts, GroundedMedication,
        GroundedPendency, GroundedPendencyKind,
    },
};

use super::audit::insert_audit;

pub struct PgAssistantRepository {
    pool: PgPool,
}

impl PgAssistantRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[derive(FromRow)]
struct ResidentContext {
    admitted_at: Option<NaiveDate>,
    as_of: NaiveDate,
}

#[derive(FromRow)]
struct AttendanceRow {
    attended_at: DateTime<Utc>,
    professional_role: String,
}

#[derive(FromRow)]
struct PendingPasRow {
    plan_type: String,
    status: String,
    due_date: NaiveDate,
}

#[async_trait]
impl AssistantRepository for PgAssistantRepository {
    async fn generate_draft(
        &self,
        unit_id: Uuid,
        actor_id: Uuid,
        resident_id: Uuid,
        template: AssistantTemplate,
        answers: BTreeMap<String, String>,
    ) -> Result<AssistantDraftResponse, AssistantError> {
        let mut tx = self.pool.begin().await?;
        let resident = sqlx::query_as::<_, ResidentContext>(
            "SELECT admitted_at, timezone('UTC', now())::date AS as_of
             FROM residents
             WHERE id = $1 AND unit_id = $2",
        )
        .bind(resident_id)
        .bind(unit_id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(AssistantError::NotFound)?;

        let active_medications = sqlx::query_as::<_, GroundedMedication>(
            "SELECT medication_name, dosage, posology, expires_at, status
             FROM prescriptions
             WHERE unit_id = $1 AND resident_id = $2 AND status = 'active'
             ORDER BY medication_name, expires_at, id",
        )
        .bind(unit_id)
        .bind(resident_id)
        .fetch_all(&mut *tx)
        .await?;
        let last_attendance = sqlx::query_as::<_, AttendanceRow>(
            "SELECT attended_at, professional_role
             FROM technical_attendances
             WHERE unit_id = $1 AND resident_id = $2
             ORDER BY attended_at DESC
             LIMIT 1",
        )
        .bind(unit_id)
        .bind(resident_id)
        .fetch_optional(&mut *tx)
        .await?
        .map(|row| GroundedAttendance {
            attended_at: row.attended_at,
            professional_role: row.professional_role,
        });
        let pending_pas = sqlx::query_as::<_, PendingPasRow>(
            "SELECT plan_type, status, due_date
             FROM pas_plans
             WHERE unit_id = $1 AND resident_id = $2 AND status IN ('incomplete', 'pending')
             ORDER BY due_date, plan_type",
        )
        .bind(unit_id)
        .bind(resident_id)
        .fetch_all(&mut *tx)
        .await?
        .into_iter()
        .map(|row| GroundedPendency {
            kind: GroundedPendencyKind::Pas,
            plan_type: Some(row.plan_type),
            status: Some(row.status),
            due_date: Some(row.due_date),
            days_without_attendance: None,
        })
        .collect();

        let content = build_draft(
            template,
            &answers,
            GroundedFacts {
                as_of: resident.as_of,
                admitted_at: resident.admitted_at,
                active_medications,
                last_technical_attendance: last_attendance,
                pending_items: pending_pas,
            },
        );
        let audit_id = insert_audit(
            &mut tx,
            unit_id,
            Some(actor_id),
            "assistant_draft",
            resident_id,
            "generated",
            serde_json::json!({
                "template": template.as_str(),
                "answers": answers,
                "draft_text": content.draft_text,
                "missing_fields": content.missing_fields,
                "grounded_facts": content.grounded_facts,
            }),
        )
        .await?;
        tx.commit().await?;
        Ok(complete_response(content, audit_id))
    }
}

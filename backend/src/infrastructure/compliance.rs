use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use serde::de::DeserializeOwned;
use serde_json::Value;
use sqlx::{FromRow, PgPool, Postgres, Transaction};
use uuid::Uuid;

use crate::{
    application::compliance::{
        CompletePasInput, ComplianceError, ComplianceRepository, CreateAttendanceInput,
        CreatePasInput,
    },
    domain::compliance::{
        days_overdue, days_without_technical_attendance, is_no_attendance_30d, is_pas_due_soon,
        is_periodic_critical, is_technical_attendance_overdue, ComplianceDashboard,
        CriticalPendency, CriticalPendencyKind, CriticalPendencyQueue, PasPlan, PasStatus,
        TechnicalAttendance,
    },
};

use super::audit::insert_audit;

pub struct PgComplianceRepository {
    pool: PgPool,
}

impl PgComplianceRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[derive(FromRow)]
struct CriticalPendencyCandidate {
    resident_id: Uuid,
    resident_name: String,
    admitted_at: Option<NaiveDate>,
    due_date: Option<NaiveDate>,
    last_attended_at: Option<DateTime<Utc>>,
    as_of: NaiveDate,
}

#[async_trait]
impl ComplianceRepository for PgComplianceRepository {
    async fn dashboard(&self, unit_id: Uuid) -> Result<ComplianceDashboard, ComplianceError> {
        let value = sqlx::query_scalar::<_, Value>(
            "WITH calendar AS (
                 SELECT timezone('UTC', now())::date AS as_of
             ),
             initial_pas AS (
                 SELECT DISTINCT ON (unit_id, resident_id)
                        id, unit_id, resident_id, status
                 FROM pas_plans
                 WHERE unit_id = $1 AND plan_type = 'initial'
                 ORDER BY unit_id, resident_id,
                          (status = 'completed') DESC, created_at DESC
             ),
             periodic_overdue AS (
                 SELECT DISTINCT ON (unit_id, resident_id)
                        id, unit_id, resident_id, status, due_date
                 FROM pas_plans
                 WHERE unit_id = $1
                   AND plan_type = 'periodic'
                   AND status IN ('incomplete', 'pending')
                 ORDER BY unit_id, resident_id, due_date ASC, created_at DESC
             ),
             attendance_summary AS (
                 SELECT unit_id, resident_id, max(attended_at) AS last_attended_at
                 FROM technical_attendances
                 WHERE unit_id = $1
                 GROUP BY unit_id, resident_id
             ),
             resident_rows AS (
                 SELECT r.id AS resident_id, r.full_name AS resident_name,
                        r.admitted_at, r.current_phase,
                        i.id AS initial_pas_id,
                        coalesce(i.status, 'missing') AS initial_pas_status,
                        p.id AS periodic_pas_id, p.status AS periodic_pas_status,
                        p.due_date AS periodic_due_date,
                        CASE WHEN p.id IS NULL THEN NULL
                             ELSE c.as_of - p.due_date END AS days_overdue,
                        a.last_attended_at,
                        coalesce(timezone('UTC', a.last_attended_at)::date, r.admitted_at)
                            AS attendance_reference_date,
                        CASE
                            WHEN coalesce(timezone('UTC', a.last_attended_at)::date, r.admitted_at) IS NULL
                                THEN NULL
                            ELSE c.as_of -
                                 coalesce(timezone('UTC', a.last_attended_at)::date, r.admitted_at)
                        END AS days_without_attendance
                 FROM residents r
                 LEFT JOIN initial_pas i
                   ON i.unit_id = r.unit_id AND i.resident_id = r.id
                 LEFT JOIN periodic_overdue p
                   ON p.unit_id = r.unit_id AND p.resident_id = r.id
                 LEFT JOIN attendance_summary a
                   ON a.unit_id = r.unit_id AND a.resident_id = r.id
                 CROSS JOIN calendar c
                 WHERE r.unit_id = $1 AND r.active = TRUE
             ),
             summary AS (
                 SELECT
                     count(*) FILTER (
                         WHERE initial_pas_status <> 'completed'
                     ) AS pas_initial_incomplete,
                     count(*) FILTER (WHERE periodic_pas_id IS NOT NULL)
                         AS pas_periodic_pending,
                     count(*) FILTER (WHERE days_overdue >= 5)
                         AS pas_periodic_critical,
                     count(*) FILTER (WHERE days_without_attendance > 30)
                         AS no_technical_attendance_over_30_days
                 FROM resident_rows
             ),
             detailed AS (
                 SELECT *, greatest(
                     coalesce(days_without_attendance, 0),
                     coalesce(days_overdue, 0)
                 ) AS sort_rank
                 FROM resident_rows
                 WHERE initial_pas_status <> 'completed'
                    OR periodic_pas_id IS NOT NULL
                    OR days_without_attendance > 30
                    OR attendance_reference_date IS NULL
             ),
             resident_list AS (
                 SELECT coalesce(
                     jsonb_agg(
                         to_jsonb(d) - 'sort_rank' - 'attendance_reference_date'
                         ORDER BY d.sort_rank DESC, d.resident_name
                     ),
                     '[]'::jsonb
                 ) AS items
                 FROM detailed d
             )
             SELECT jsonb_build_object(
                 'as_of', calendar.as_of,
                 'summary', to_jsonb(summary),
                 'residents', resident_list.items
             )
             FROM summary CROSS JOIN resident_list CROSS JOIN calendar",
        )
        .bind(unit_id)
        .fetch_one(&self.pool)
        .await?;

        let mut dashboard: ComplianceDashboard = decode_json(value)?;
        for resident in &mut dashboard.residents {
            resident.days_overdue = resident
                .periodic_due_date
                .map(|due_date| days_overdue(due_date, dashboard.as_of));
            resident.periodic_critical = resident.days_overdue.is_some_and(is_periodic_critical);
            resident.days_without_attendance = days_without_technical_attendance(
                resident.last_attended_at.map(|value| value.date_naive()),
                resident.admitted_at,
                dashboard.as_of,
            );
            resident.technical_attendance_overdue = resident
                .days_without_attendance
                .is_some_and(is_technical_attendance_overdue);
            resident.attendance_reference_missing = resident.days_without_attendance.is_none();
        }
        Ok(dashboard)
    }

    async fn critical_pendencies(
        &self,
        unit_id: Uuid,
        actor_id: Uuid,
        kind: Option<CriticalPendencyKind>,
    ) -> Result<CriticalPendencyQueue, ComplianceError> {
        let mut tx = self.pool.begin().await?;
        let candidates = sqlx::query_as::<_, CriticalPendencyCandidate>(
            "WITH calendar AS (
                 SELECT timezone('UTC', now())::date AS as_of
             )
             SELECT r.id AS resident_id, r.full_name AS resident_name, r.admitted_at,
                    p.due_date, a.last_attended_at, c.as_of
             FROM residents r
             CROSS JOIN calendar c
             LEFT JOIN LATERAL (
                 SELECT due_date
                 FROM pas_plans
                 WHERE unit_id = r.unit_id AND resident_id = r.id
                   AND plan_type = 'periodic'
                   AND status IN ('incomplete', 'pending')
                 ORDER BY due_date ASC, created_at DESC
                 LIMIT 1
             ) p ON TRUE
             LEFT JOIN LATERAL (
                 SELECT max(attended_at) AS last_attended_at
                 FROM technical_attendances
                 WHERE unit_id = r.unit_id AND resident_id = r.id
             ) a ON TRUE
             WHERE r.unit_id = $1 AND r.active = TRUE
             ORDER BY r.full_name",
        )
        .bind(unit_id)
        .fetch_all(&mut *tx)
        .await?;

        let as_of = candidates
            .first()
            .map(|candidate| candidate.as_of)
            .unwrap_or_else(|| Utc::now().date_naive());
        let mut items = Vec::new();
        for candidate in candidates {
            if let Some(due_date) = candidate
                .due_date
                .filter(|due_date| is_pas_due_soon(*due_date, as_of))
                .filter(|_| kind.map_or(true, |filter| filter == CriticalPendencyKind::PasDueSoon))
            {
                items.push(CriticalPendency {
                    resident_id: candidate.resident_id,
                    resident_name: candidate.resident_name.clone(),
                    kind: CriticalPendencyKind::PasDueSoon,
                    due_date: Some(due_date),
                    days_until_due: Some(due_date.signed_duration_since(as_of).num_days() as i32),
                    admitted_at: candidate.admitted_at,
                    last_attended_at: candidate.last_attended_at.clone(),
                    days_without_attendance: None,
                });
            }

            let days_without_attendance = days_without_technical_attendance(
                candidate
                    .last_attended_at
                    .as_ref()
                    .map(|value| value.date_naive()),
                candidate.admitted_at,
                as_of,
            );
            if days_without_attendance.is_some_and(is_no_attendance_30d)
                && kind.map_or(true, |filter| {
                    filter == CriticalPendencyKind::NoAttendance30d
                })
            {
                items.push(CriticalPendency {
                    resident_id: candidate.resident_id,
                    resident_name: candidate.resident_name,
                    kind: CriticalPendencyKind::NoAttendance30d,
                    due_date: None,
                    days_until_due: None,
                    admitted_at: candidate.admitted_at,
                    last_attended_at: candidate.last_attended_at,
                    days_without_attendance,
                });
            }
        }

        insert_audit(
            &mut tx,
            unit_id,
            Some(actor_id),
            "pendency_queue",
            unit_id,
            "viewed",
            serde_json::json!({
                "kind": kind.map(CriticalPendencyKind::as_str),
                "count": items.len(),
            }),
        )
        .await?;
        tx.commit().await?;
        Ok(CriticalPendencyQueue { as_of, items })
    }

    async fn create_pas(
        &self,
        unit_id: Uuid,
        input: CreatePasInput,
        status: PasStatus,
    ) -> Result<PasPlan, ComplianceError> {
        let mut tx = self.pool.begin().await?;
        ensure_resident(&mut tx, unit_id, input.resident_id).await?;

        let id = sqlx::query_scalar::<_, Uuid>(
            "INSERT INTO pas_plans (
                 unit_id, resident_id, plan_type, status, due_date, summary, responsible_name
             )
             VALUES ($1, $2, $3, $4, $5, $6, $7)
             RETURNING id",
        )
        .bind(unit_id)
        .bind(input.resident_id)
        .bind(input.plan_type.as_str())
        .bind(status.as_str())
        .bind(input.due_date)
        .bind(&input.summary)
        .bind(&input.responsible_name)
        .fetch_one(&mut *tx)
        .await?;

        let plan = fetch_pas(&mut tx, unit_id, id).await?;
        insert_audit(
            &mut tx,
            unit_id,
            input.recorded_by,
            "pas_plan",
            id,
            "created",
            serde_json::json!({ "after": &plan }),
        )
        .await?;
        tx.commit().await?;
        Ok(plan)
    }

    async fn complete_pas(
        &self,
        unit_id: Uuid,
        pas_id: Uuid,
        input: CompletePasInput,
    ) -> Result<PasPlan, ComplianceError> {
        let mut tx = self.pool.begin().await?;
        let before = fetch_pas_for_update(&mut tx, unit_id, pas_id).await?;
        if before.status == PasStatus::Completed {
            return Err(ComplianceError::AlreadyCompleted);
        }

        sqlx::query(
            "UPDATE pas_plans
             SET status = 'completed', completed_at = now(),
                 summary = coalesce($3, summary), updated_at = now()
             WHERE id = $1 AND unit_id = $2",
        )
        .bind(pas_id)
        .bind(unit_id)
        .bind(&input.summary)
        .execute(&mut *tx)
        .await?;

        let after = fetch_pas(&mut tx, unit_id, pas_id).await?;
        insert_audit(
            &mut tx,
            unit_id,
            input.recorded_by,
            "pas_plan",
            pas_id,
            "completed",
            serde_json::json!({ "before": before, "after": &after }),
        )
        .await?;
        tx.commit().await?;
        Ok(after)
    }

    async fn create_attendance(
        &self,
        unit_id: Uuid,
        input: CreateAttendanceInput,
    ) -> Result<TechnicalAttendance, ComplianceError> {
        let mut tx = self.pool.begin().await?;
        ensure_resident(&mut tx, unit_id, input.resident_id).await?;
        let id = sqlx::query_scalar::<_, Uuid>(
            "INSERT INTO technical_attendances (
                 unit_id, resident_id, attended_at, professional_role, notes
             )
             VALUES ($1, $2, $3, $4, $5)
             RETURNING id",
        )
        .bind(unit_id)
        .bind(input.resident_id)
        .bind(input.attended_at)
        .bind(&input.professional_role)
        .bind(&input.notes)
        .fetch_one(&mut *tx)
        .await?;

        let attendance = fetch_attendance(&mut tx, unit_id, id).await?;
        insert_audit(
            &mut tx,
            unit_id,
            input.recorded_by,
            "technical_attendance",
            id,
            "created",
            serde_json::json!({ "after": &attendance }),
        )
        .await?;
        tx.commit().await?;
        Ok(attendance)
    }
}

async fn ensure_resident(
    tx: &mut Transaction<'_, Postgres>,
    unit_id: Uuid,
    resident_id: Uuid,
) -> Result<(), ComplianceError> {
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
        return Err(ComplianceError::NotFound);
    }
    Ok(())
}

async fn fetch_pas(
    tx: &mut Transaction<'_, Postgres>,
    unit_id: Uuid,
    pas_id: Uuid,
) -> Result<PasPlan, ComplianceError> {
    let value = sqlx::query_scalar::<_, Value>(
        "SELECT to_jsonb(p)
         FROM pas_plans p
         WHERE p.id = $1 AND p.unit_id = $2",
    )
    .bind(pas_id)
    .bind(unit_id)
    .fetch_optional(&mut **tx)
    .await?
    .ok_or(ComplianceError::NotFound)?;
    decode_json(value)
}

async fn fetch_pas_for_update(
    tx: &mut Transaction<'_, Postgres>,
    unit_id: Uuid,
    pas_id: Uuid,
) -> Result<PasPlan, ComplianceError> {
    let value = sqlx::query_scalar::<_, Value>(
        "SELECT to_jsonb(p)
         FROM pas_plans p
         WHERE p.id = $1 AND p.unit_id = $2
         FOR UPDATE",
    )
    .bind(pas_id)
    .bind(unit_id)
    .fetch_optional(&mut **tx)
    .await?
    .ok_or(ComplianceError::NotFound)?;
    decode_json(value)
}

async fn fetch_attendance(
    tx: &mut Transaction<'_, Postgres>,
    unit_id: Uuid,
    attendance_id: Uuid,
) -> Result<TechnicalAttendance, ComplianceError> {
    let value = sqlx::query_scalar::<_, Value>(
        "SELECT to_jsonb(a)
         FROM technical_attendances a
         WHERE a.id = $1 AND a.unit_id = $2",
    )
    .bind(attendance_id)
    .bind(unit_id)
    .fetch_optional(&mut **tx)
    .await?
    .ok_or(ComplianceError::NotFound)?;
    decode_json(value)
}

fn decode_json<T: DeserializeOwned>(value: Value) -> Result<T, ComplianceError> {
    serde_json::from_value(value)
        .map_err(|error| ComplianceError::Database(sqlx::Error::Decode(Box::new(error))))
}

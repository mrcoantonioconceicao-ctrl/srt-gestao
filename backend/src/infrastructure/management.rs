use async_trait::async_trait;
use chrono::NaiveDate;
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

use crate::{
    application::management::{
        ManagementError, ManagementRepository, OperationalReportEntry, ResidentRecord, UserRecord,
    },
    domain::auth::Role,
};

use super::audit::insert_audit;

pub struct PgManagementRepository {
    pool: PgPool,
}

impl PgManagementRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[derive(FromRow)]
struct ReportRow {
    section: String,
    date: String,
    shift: String,
    resident: String,
    detail: String,
    status: String,
}

#[async_trait]
impl ManagementRepository for PgManagementRepository {
    async fn list_residents(&self, unit_id: Uuid) -> Result<Vec<ResidentRecord>, ManagementError> {
        Ok(sqlx::query_as(
            "SELECT id, full_name AS name, admitted_at, current_phase, active
             FROM residents
             WHERE unit_id = $1
             ORDER BY active DESC, full_name",
        )
        .bind(unit_id)
        .fetch_all(&self.pool)
        .await?)
    }

    async fn create_resident(
        &self,
        unit_id: Uuid,
        actor_id: Uuid,
        name: &str,
        admitted_at: NaiveDate,
        current_phase: &str,
    ) -> Result<ResidentRecord, ManagementError> {
        let mut tx = self.pool.begin().await?;
        let resident = sqlx::query_as::<_, ResidentRecord>(
            "INSERT INTO residents (unit_id, full_name, admitted_at, current_phase)
             VALUES ($1, $2, $3, $4)
             RETURNING id, full_name AS name, admitted_at, current_phase, active",
        )
        .bind(unit_id)
        .bind(name)
        .bind(admitted_at)
        .bind(current_phase)
        .fetch_one(&mut *tx)
        .await?;
        insert_audit(
            &mut tx,
            unit_id,
            Some(actor_id),
            "resident",
            resident.id,
            "created",
            serde_json::json!({ "after": {
                "name": resident.name,
                "admitted_at": resident.admitted_at,
                "current_phase": resident.current_phase,
                "active": resident.active
            } }),
        )
        .await?;
        tx.commit().await?;
        Ok(resident)
    }

    async fn update_resident(
        &self,
        unit_id: Uuid,
        actor_id: Uuid,
        resident_id: Uuid,
        current_phase: Option<&str>,
        active: Option<bool>,
    ) -> Result<ResidentRecord, ManagementError> {
        let mut tx = self.pool.begin().await?;
        let before = sqlx::query_as::<_, ResidentRecord>(
            "SELECT id, full_name AS name, admitted_at, current_phase, active
             FROM residents
             WHERE id = $1 AND unit_id = $2
             FOR UPDATE",
        )
        .bind(resident_id)
        .bind(unit_id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(ManagementError::NotFound)?;
        let after = sqlx::query_as::<_, ResidentRecord>(
            "UPDATE residents
             SET current_phase = coalesce($3, current_phase),
                 active = coalesce($4, active),
                 updated_at = now()
             WHERE id = $1 AND unit_id = $2
             RETURNING id, full_name AS name, admitted_at, current_phase, active",
        )
        .bind(resident_id)
        .bind(unit_id)
        .bind(current_phase)
        .bind(active)
        .fetch_one(&mut *tx)
        .await?;
        insert_audit(
            &mut tx,
            unit_id,
            Some(actor_id),
            "resident",
            resident_id,
            "updated",
            serde_json::json!({ "before": before, "after": after }),
        )
        .await?;
        tx.commit().await?;
        Ok(after)
    }

    async fn list_users(&self, unit_id: Uuid) -> Result<Vec<UserRecord>, ManagementError> {
        let rows = sqlx::query_as::<_, (Uuid, String, String, String, bool)>(
            "SELECT id, name, email, role, active
             FROM users
             WHERE unit_id = $1
             ORDER BY active DESC, name",
        )
        .bind(unit_id)
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter()
            .map(|(id, name, email, role, active)| {
                Ok(UserRecord {
                    id,
                    name,
                    email,
                    role: parse_role(&role)?,
                    active,
                })
            })
            .collect()
    }

    async fn create_user(
        &self,
        unit_id: Uuid,
        actor_id: Uuid,
        name: &str,
        email: &str,
        password_hash: &str,
        role: Role,
    ) -> Result<UserRecord, ManagementError> {
        let mut tx = self.pool.begin().await?;
        set_audit_actor(&mut tx, actor_id).await?;
        let row = sqlx::query_as::<_, (Uuid, String, String, String, bool)>(
            "INSERT INTO users (unit_id, name, email, password_hash, role)
             VALUES ($1, $2, $3, $4, $5)
             RETURNING id, name, email, role, active",
        )
        .bind(unit_id)
        .bind(name)
        .bind(email)
        .bind(password_hash)
        .bind(role_to_string(role))
        .fetch_one(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(UserRecord {
            id: row.0,
            name: row.1,
            email: row.2,
            role: parse_role(&row.3)?,
            active: row.4,
        })
    }

    async fn update_user_status(
        &self,
        unit_id: Uuid,
        actor_id: Uuid,
        user_id: Uuid,
        active: bool,
    ) -> Result<UserRecord, ManagementError> {
        let mut tx = self.pool.begin().await?;
        set_audit_actor(&mut tx, actor_id).await?;
        let row = sqlx::query_as::<_, (Uuid, String, String, String, bool)>(
            "UPDATE users
             SET active = $3
             WHERE id = $1 AND unit_id = $2
             RETURNING id, name, email, role, active",
        )
        .bind(user_id)
        .bind(unit_id)
        .bind(active)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(ManagementError::NotFound)?;
        tx.commit().await?;
        Ok(UserRecord {
            id: row.0,
            name: row.1,
            email: row.2,
            role: parse_role(&row.3)?,
            active: row.4,
        })
    }

    async fn operational_report(
        &self,
        unit_id: Uuid,
        date: NaiveDate,
    ) -> Result<Vec<OperationalReportEntry>, ManagementError> {
        let records = sqlx::query_as::<_, ReportRow>(
            "SELECT '1 - Passagens e evoluções' AS section, to_char($2, 'YYYY-MM-DD') AS date,
                    s.shift_type AS shift, ''::text AS resident, h.content AS detail,
                    'Passagem de turno'::text AS status
             FROM shift_handovers h
             JOIN shifts s ON s.id = h.shift_id AND s.unit_id = h.unit_id
             WHERE h.unit_id = $1 AND (h.created_at AT TIME ZONE 'UTC')::date = $2
             UNION ALL
             SELECT '1 - Passagens e evoluções', to_char($2, 'YYYY-MM-DD'), s.shift_type, r.full_name,
                    e.content, 'Evolução'
             FROM evolutions e
             JOIN shifts s ON s.id = e.shift_id AND s.unit_id = e.unit_id
             JOIN residents r ON r.id = e.resident_id AND r.unit_id = e.unit_id
             WHERE e.unit_id = $1 AND (e.occurred_at AT TIME ZONE 'UTC')::date = $2
             ORDER BY section, shift, resident",
        )
        .bind(unit_id)
        .bind(date)
        .fetch_all(&self.pool)
        .await?;

        let mut entries = records.into_iter().map(report_entry).collect::<Vec<_>>();
        let medication_rows = sqlx::query_as::<_, ReportRow>(
            "SELECT '2 - Medicações' AS section, to_char($2, 'YYYY-MM-DD') AS date, ''::text AS shift,
                    r.full_name AS resident, p.medication_name AS detail,
                    'Vencida em ' || p.expires_at::text AS status
             FROM prescriptions p
             JOIN residents r ON r.id = p.resident_id AND r.unit_id = p.unit_id
             WHERE p.unit_id = $1 AND p.status = 'active' AND p.expires_at < $2
             UNION ALL
             SELECT '2 - Medicações', to_char($2, 'YYYY-MM-DD'), '', r.full_name, p.medication_name,
                    'Vence em ' || p.expires_at::text
             FROM prescriptions p
             JOIN residents r ON r.id = p.resident_id AND r.unit_id = p.unit_id
             WHERE p.unit_id = $1 AND p.status = 'active'
               AND p.expires_at BETWEEN $2 AND $2 + 10
             UNION ALL
             SELECT '2 - Medicações', to_char($2, 'YYYY-MM-DD'), '', r.full_name, p.medication_name,
                    'Estoque zerado'
             FROM prescriptions p
             JOIN residents r ON r.id = p.resident_id AND r.unit_id = p.unit_id
             WHERE p.unit_id = $1 AND p.status = 'active' AND p.stock_quantity = 0
             UNION ALL
             SELECT '2 - Medicações', to_char($2, 'YYYY-MM-DD'), '', r.full_name, p.medication_name,
                    'Estoque baixo: ' || p.stock_quantity::text
             FROM prescriptions p
             JOIN residents r ON r.id = p.resident_id AND r.unit_id = p.unit_id
             WHERE p.unit_id = $1 AND p.status = 'active'
               AND p.stock_quantity > 0
               AND p.stock_quantity <= p.low_stock_threshold
             ORDER BY resident, detail, status",
        )
        .bind(unit_id)
        .bind(date)
        .fetch_all(&self.pool)
        .await?;
        entries.extend(medication_rows.into_iter().map(report_entry));

        let compliance_rows = sqlx::query_as::<_, ReportRow>(
            "WITH residents_active AS (
                 SELECT r.id, r.full_name, r.admitted_at
                 FROM residents r
                 WHERE r.unit_id = $1 AND r.active = TRUE
             ),
             initial_status AS (
                 SELECT resident_id, bool_or(status = 'completed') AS completed
                 FROM pas_plans
                 WHERE unit_id = $1 AND plan_type = 'initial'
                 GROUP BY resident_id
             ),
             latest_periodic AS (
                 SELECT DISTINCT ON (resident_id) resident_id, due_date, status
                 FROM pas_plans
                 WHERE unit_id = $1 AND plan_type = 'periodic'
                   AND status IN ('incomplete', 'pending') AND due_date <= $2 - 5
                 ORDER BY resident_id, due_date ASC, created_at DESC
             ),
             latest_attendance AS (
                 SELECT resident_id, max((attended_at AT TIME ZONE 'UTC')::date) AS last_date
                 FROM technical_attendances
                 WHERE unit_id = $1
                 GROUP BY resident_id
             )
             SELECT '3 - Pendências críticas' AS section, to_char($2, 'YYYY-MM-DD') AS date,
                    ''::text AS shift, r.full_name AS resident,
                    'Plano inicial'::text AS detail,
                    coalesce(i.status, 'ausente') AS status
             FROM residents_active r
             LEFT JOIN initial_status s ON s.resident_id = r.id
             LEFT JOIN LATERAL (
                 SELECT status FROM pas_plans p
                 WHERE p.unit_id = $1 AND p.resident_id = r.id AND p.plan_type = 'initial'
                 ORDER BY (p.status = 'completed') DESC, p.created_at DESC
                 LIMIT 1
             ) i ON TRUE
             WHERE coalesce(s.completed, FALSE) = FALSE
             UNION ALL
             SELECT '3 - Pendências críticas', to_char($2, 'YYYY-MM-DD'), '', r.full_name,
                    'Plano periódico vencido em ' || p.due_date::text,
                    ( $2 - p.due_date )::text || ' dias de atraso'
             FROM residents_active r
             JOIN latest_periodic p ON p.resident_id = r.id
             UNION ALL
             SELECT '3 - Pendências críticas', to_char($2, 'YYYY-MM-DD'), '', r.full_name,
                    'Sem atendimento técnico há mais de 30 dias',
                    ($2 - coalesce(a.last_date, r.admitted_at))::text || ' dias'
             FROM residents_active r
             LEFT JOIN latest_attendance a ON a.resident_id = r.id
             WHERE coalesce(a.last_date, r.admitted_at) < $2 - 30
             ORDER BY resident, detail",
        )
        .bind(unit_id)
        .bind(date)
        .fetch_all(&self.pool)
        .await?;
        entries.extend(compliance_rows.into_iter().map(report_entry));
        Ok(entries)
    }

    async fn record_report_export(
        &self,
        unit_id: Uuid,
        actor_id: Uuid,
        date: NaiveDate,
    ) -> Result<(), ManagementError> {
        let mut tx = self.pool.begin().await?;
        insert_audit(
            &mut tx,
            unit_id,
            Some(actor_id),
            "operational_report",
            Uuid::new_v4(),
            "exported",
            serde_json::json!({ "date": date }),
        )
        .await?;
        tx.commit().await?;
        Ok(())
    }
}

fn report_entry(row: ReportRow) -> OperationalReportEntry {
    OperationalReportEntry {
        section: row.section,
        date: row.date,
        shift: row.shift,
        resident: row.resident,
        detail: row.detail,
        status: row.status,
    }
}

async fn set_audit_actor(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    actor_id: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query("SELECT set_config('app.actor_id', $1, true)")
        .bind(actor_id.to_string())
        .execute(&mut **tx)
        .await?;
    Ok(())
}

fn role_to_string(role: Role) -> &'static str {
    match role {
        Role::Coordinator => "coordinator",
        Role::TechnicalStaff => "technical_staff",
        Role::Caregiver => "caregiver",
    }
}

fn parse_role(value: &str) -> Result<Role, ManagementError> {
    match value {
        "coordinator" => Ok(Role::Coordinator),
        "technical_staff" => Ok(Role::TechnicalStaff),
        "caregiver" => Ok(Role::Caregiver),
        _ => Err(ManagementError::Database(sqlx::Error::Protocol(
            "invalid role in database".to_owned(),
        ))),
    }
}

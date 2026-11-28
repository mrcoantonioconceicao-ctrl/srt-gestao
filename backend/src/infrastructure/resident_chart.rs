use async_trait::async_trait;
use chrono::{DateTime, Utc};
use sqlx::PgPool;
use uuid::Uuid;

use crate::{
    application::resident_chart::{ResidentChartError, ResidentChartRepository},
    domain::resident_chart::{
        sort_and_filter_events, ChartEvent, ChartEventType, ChartResident, ResidentChart,
    },
};

use super::audit::insert_audit;

pub struct PgResidentChartRepository {
    pool: PgPool,
}

impl PgResidentChartRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[derive(sqlx::FromRow)]
struct EventRow {
    id: Uuid,
    event_type: String,
    occurred_at: DateTime<Utc>,
    title: String,
    detail: String,
    status: Option<String>,
}

fn parse_event_type(value: &str) -> ChartEventType {
    match value {
        "medication" => ChartEventType::Medication,
        "pas" => ChartEventType::Pas,
        "technical_attendance" => ChartEventType::TechnicalAttendance,
        _ => ChartEventType::Evolution,
    }
}

#[async_trait]
impl ResidentChartRepository for PgResidentChartRepository {
    async fn chart(
        &self,
        unit_id: Uuid,
        actor_id: Uuid,
        resident_id: Uuid,
        event_type: Option<ChartEventType>,
    ) -> Result<ResidentChart, ResidentChartError> {
        let mut tx = self.pool.begin().await?;
        let resident = sqlx::query_as::<_, ChartResident>(
            "SELECT id, full_name AS name, admitted_at, current_phase, active
             FROM residents WHERE id = $1 AND unit_id = $2",
        )
        .bind(resident_id)
        .bind(unit_id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(ResidentChartError::NotFound)?;

        let rows = sqlx::query_as::<_, EventRow>(
            "SELECT e.id, 'evolution' AS event_type, e.occurred_at,
                    'Evolução' AS title, e.content AS detail, NULL::text AS status
             FROM evolutions e
             WHERE e.unit_id = $1 AND e.resident_id = $2
             UNION ALL
             SELECT h.id, 'evolution', h.created_at,
                    'Passagem de turno', h.content, NULL::text
             FROM shift_handovers h
             WHERE h.unit_id = $1
               AND EXISTS (
                   SELECT 1 FROM evolutions e
                   WHERE e.unit_id = h.unit_id AND e.shift_id = h.shift_id
                     AND e.resident_id = $2
               )
             UNION ALL
             SELECT ma.id, 'medication', coalesce(ma.administered_at, ma.scheduled_at),
                    CASE ma.status WHEN 'refused' THEN 'Recusa de medicação' ELSE 'Dose de medicação' END,
                    coalesce(ma.notes, p.medication_name || ' · ' || ma.dose), ma.status
             FROM medication_administrations ma
             JOIN prescriptions p ON p.id = ma.prescription_id AND p.unit_id = ma.unit_id
             WHERE ma.unit_id = $1 AND p.resident_id = $2
             UNION ALL
             SELECT pp.id, 'pas', coalesce(pp.completed_at, pp.created_at),
                    'PAS ' || pp.plan_type, coalesce(pp.summary, 'Plano ' || pp.status), pp.status
             FROM pas_plans pp
             WHERE pp.unit_id = $1 AND pp.resident_id = $2
             UNION ALL
             SELECT ta.id, 'technical_attendance', ta.attended_at,
                    'Atendimento técnico', coalesce(ta.notes, ta.professional_role), ta.professional_role
             FROM technical_attendances ta
             WHERE ta.unit_id = $1 AND ta.resident_id = $2",
        )
        .bind(unit_id)
        .bind(resident_id)
        .fetch_all(&mut *tx)
        .await?;

        let events = sort_and_filter_events(
            rows.into_iter()
                .map(|row| ChartEvent {
                    id: row.id,
                    event_type: parse_event_type(&row.event_type),
                    occurred_at: row.occurred_at,
                    title: row.title,
                    detail: row.detail,
                    status: row.status,
                })
                .collect(),
            event_type,
        );

        insert_audit(
            &mut tx,
            unit_id,
            Some(actor_id),
            "resident_chart",
            resident_id,
            "viewed",
            serde_json::json!({ "event_type": event_type.map(ChartEventType::as_str) }),
        )
        .await?;
        tx.commit().await?;
        Ok(ResidentChart { resident, events })
    }
}

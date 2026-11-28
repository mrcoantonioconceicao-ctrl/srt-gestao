use sqlx::{Postgres, Transaction};
use uuid::Uuid;

pub async fn insert_audit(
    tx: &mut Transaction<'_, Postgres>,
    unit_id: Uuid,
    actor_id: Option<Uuid>,
    entity_type: &str,
    entity_id: Uuid,
    action: &str,
    details: serde_json::Value,
) -> Result<Uuid, sqlx::Error> {
    sqlx::query_scalar(
        "INSERT INTO audit_logs (unit_id, actor_id, entity_type, entity_id, action, details)
         VALUES ($1, $2, $3, $4, $5, $6)
         RETURNING id",
    )
    .bind(unit_id)
    .bind(actor_id)
    .bind(entity_type)
    .bind(entity_id)
    .bind(action)
    .bind(details)
    .fetch_one(&mut **tx)
    .await
}

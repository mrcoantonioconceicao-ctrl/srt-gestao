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
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO audit_logs (unit_id, actor_id, entity_type, entity_id, action, details)
         VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(unit_id)
    .bind(actor_id)
    .bind(entity_type)
    .bind(entity_id)
    .bind(action)
    .bind(details)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

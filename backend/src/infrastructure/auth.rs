use async_trait::async_trait;
use sqlx::PgPool;
use uuid::Uuid;

use crate::application::auth::{AuthError, AuthRepository, AuthUserRecord, LoginAttempt};

pub struct PgAuthRepository {
    pool: PgPool,
}

impl PgAuthRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl AuthRepository for PgAuthRepository {
    async fn find_user_by_email(
        &self,
        normalized_email: &str,
    ) -> Result<Option<AuthUserRecord>, AuthError> {
        let row = sqlx::query_as::<_, (Uuid, Uuid, String, String, String, String, String, bool)>(
            "SELECT u.id, u.unit_id, un.name, u.name, u.email, u.password_hash,
                    u.role, u.active AND un.active
             FROM users u
             JOIN units un ON un.id = u.unit_id
             WHERE u.email = $1",
        )
        .bind(normalized_email)
        .fetch_optional(&self.pool)
        .await?;

        Ok(row.map(
            |(id, unit_id, unit_name, name, email, password_hash, role, active)| AuthUserRecord {
                id,
                unit_id,
                unit_name,
                name,
                email,
                password_hash,
                role,
                active,
            },
        ))
    }

    async fn record_login(&self, attempt: LoginAttempt) -> Result<(), AuthError> {
        let user_id = attempt.user_id;
        sqlx::query(
            "INSERT INTO audit_logs (
                 unit_id, actor_id, entity_type, entity_id, action, details
             )
             VALUES ($1, $2, 'auth_login', $3, $4, $5)",
        )
        // The zero UUID marks system-level attempts for unknown emails.
        .bind(attempt.unit_id.unwrap_or(Uuid::nil()))
        .bind(if attempt.succeeded { user_id } else { None })
        .bind(user_id.unwrap_or_else(Uuid::new_v4))
        .bind(if attempt.succeeded {
            "login_succeeded"
        } else {
            "login_failed"
        })
        .bind(serde_json::json!({
            "email": attempt.email,
            "succeeded": attempt.succeeded
        }))
        .execute(&self.pool)
        .await?;
        Ok(())
    }
}

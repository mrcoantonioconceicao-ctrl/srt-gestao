use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use argon2::{
    password_hash::{rand_core::OsRng, PasswordHash, PasswordHasher, PasswordVerifier, SaltString},
    Argon2,
};
use async_trait::async_trait;
use jsonwebtoken::{decode, encode, Algorithm, DecodingKey, EncodingKey, Header, Validation};
use serde::{Deserialize, Serialize};
use thiserror::Error;
use uuid::Uuid;

use crate::domain::auth::{AuthContext, Role};

#[derive(Debug, Error)]
pub enum AuthError {
    #[error("credenciais inválidas")]
    Unauthorized,
    #[error("token inválido ou expirado")]
    InvalidToken,
    #[error("acesso negado")]
    Forbidden,
    #[error("senha atual inválida")]
    CurrentPasswordMismatch,
    #[error("{0}")]
    InvalidPassword(&'static str),
    #[error("unit_id inválido")]
    InvalidUnit,
    #[error("muitas tentativas de login; tente novamente em instantes")]
    TooManyAttempts,
    #[error("payload excede o limite permitido")]
    PayloadTooLarge,
    #[error("configuração de autenticação inválida")]
    InvalidConfiguration,
    #[error("falha ao processar hash de senha: {0}")]
    PasswordHash(String),
    #[error(transparent)]
    Database(sqlx::Error),
    #[error(transparent)]
    Jwt(#[from] jsonwebtoken::errors::Error),
}

impl From<sqlx::Error> for AuthError {
    fn from(error: sqlx::Error) -> Self {
        Self::Database(error)
    }
}

#[derive(Debug, Clone)]
pub struct AuthUserRecord {
    pub id: Uuid,
    pub unit_id: Uuid,
    pub unit_name: String,
    pub name: String,
    pub email: String,
    pub password_hash: String,
    pub role: String,
    pub active: bool,
}

pub struct LoginAttempt {
    pub user_id: Option<Uuid>,
    pub unit_id: Option<Uuid>,
    pub email: String,
    pub succeeded: bool,
}

#[async_trait]
pub trait AuthRepository: Send + Sync {
    async fn find_user_by_email(
        &self,
        normalized_email: &str,
    ) -> Result<Option<AuthUserRecord>, AuthError>;
    async fn find_user_by_id(
        &self,
        user_id: Uuid,
        unit_id: Uuid,
    ) -> Result<Option<AuthUserRecord>, AuthError>;
    async fn update_password(
        &self,
        user_id: Uuid,
        unit_id: Uuid,
        current_hash: &str,
        new_hash: &str,
    ) -> Result<bool, AuthError>;
    async fn record_login(&self, attempt: LoginAttempt) -> Result<(), AuthError>;
}

const LOGIN_FAILURE_WINDOW: Duration = Duration::from_secs(60);
const MAX_LOGIN_FAILURES_PER_WINDOW: usize = 5;
const MAX_TRACKED_LOGIN_KEYS: usize = 4_096;

struct LoginRateLimiter {
    failures: Mutex<HashMap<String, Vec<Instant>>>,
}

impl LoginRateLimiter {
    fn new() -> Self {
        Self {
            failures: Mutex::new(HashMap::new()),
        }
    }

    fn check(&self, key: &str, now: Instant) -> Result<(), AuthError> {
        let mut failures = self
            .failures
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(timestamps) = failures.get_mut(key) {
            timestamps.retain(|timestamp| now.duration_since(*timestamp) < LOGIN_FAILURE_WINDOW);
            if timestamps.len() >= MAX_LOGIN_FAILURES_PER_WINDOW {
                return Err(AuthError::TooManyAttempts);
            }
            if timestamps.is_empty() {
                failures.remove(key);
            }
        }
        Ok(())
    }

    fn record_failure(&self, key: &str, now: Instant) {
        let mut failures = self
            .failures
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if !failures.contains_key(key) && failures.len() >= MAX_TRACKED_LOGIN_KEYS {
            failures.retain(|_, timestamps| {
                timestamps
                    .retain(|timestamp| now.duration_since(*timestamp) < LOGIN_FAILURE_WINDOW);
                !timestamps.is_empty()
            });
            if failures.len() >= MAX_TRACKED_LOGIN_KEYS {
                return;
            }
        }
        let timestamps = failures.entry(key.to_owned()).or_default();
        timestamps.retain(|timestamp| now.duration_since(*timestamp) < LOGIN_FAILURE_WINDOW);
        timestamps.push(now);
    }

    fn clear(&self, key: &str) {
        let mut failures = self
            .failures
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        failures.remove(key);
    }
}

pub struct AuthService {
    repository: Arc<dyn AuthRepository>,
    secret: Vec<u8>,
    token_ttl: Duration,
    dummy_password_hash: String,
    login_limiter: LoginRateLimiter,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct TokenClaims {
    pub sub: Uuid,
    pub unit_id: Uuid,
    pub user_name: String,
    pub role: Role,
    pub exp: usize,
}

#[derive(Debug, Serialize)]
pub struct LoginResponse {
    pub access_token: String,
    pub token_type: &'static str,
    pub expires_in: u64,
    pub user: LoginUser,
}

#[derive(Debug, Serialize)]
pub struct LoginUser {
    pub id: Uuid,
    pub unit_id: Uuid,
    pub unit_name: String,
    pub name: String,
    pub email: String,
    pub role: Role,
}

impl AuthService {
    pub fn new(
        repository: Arc<dyn AuthRepository>,
        secret: String,
        token_ttl_seconds: u64,
    ) -> Result<Self, AuthError> {
        if secret.len() < 32 || token_ttl_seconds == 0 {
            return Err(AuthError::InvalidConfiguration);
        }
        let dummy_password_hash = Argon2::default()
            .hash_password(
                b"not-a-real-user-password",
                &SaltString::generate(&mut OsRng),
            )
            .map_err(|error| AuthError::PasswordHash(format!("{error:?}")))?
            .to_string();
        Ok(Self {
            repository,
            secret: secret.into_bytes(),
            token_ttl: Duration::from_secs(token_ttl_seconds),
            dummy_password_hash,
            login_limiter: LoginRateLimiter::new(),
        })
    }

    pub async fn login(&self, email: &str, password: &str) -> Result<LoginResponse, AuthError> {
        let normalized_email = email.trim().to_ascii_lowercase();
        let limiter_key = if normalized_email.is_empty() {
            "__empty__".to_owned()
        } else {
            normalized_email.chars().take(254).collect()
        };
        self.login_limiter.check(&limiter_key, Instant::now())?;

        if normalized_email.is_empty()
            || normalized_email.len() > 254
            || password.is_empty()
            || password.len() > 1024
        {
            self.login_limiter
                .record_failure(&limiter_key, Instant::now());
            self.repository
                .record_login(LoginAttempt {
                    user_id: None,
                    unit_id: None,
                    email: normalized_email.chars().take(254).collect(),
                    succeeded: false,
                })
                .await?;
            return Err(AuthError::Unauthorized);
        }

        let user = self
            .repository
            .find_user_by_email(&normalized_email)
            .await?;
        let hash = user
            .as_ref()
            .map(|record| record.password_hash.as_str())
            .unwrap_or(&self.dummy_password_hash);
        let password_matches = verify_password_async(password.to_owned(), hash.to_owned()).await?;

        let valid_user = user
            .as_ref()
            .is_some_and(|record| record.active && password_matches);
        if !valid_user {
            self.login_limiter
                .record_failure(&limiter_key, Instant::now());
            self.repository
                .record_login(LoginAttempt {
                    user_id: user.as_ref().map(|record| record.id),
                    unit_id: user.as_ref().map(|record| record.unit_id),
                    email: normalized_email,
                    succeeded: false,
                })
                .await?;
            return Err(AuthError::Unauthorized);
        }
        self.login_limiter.clear(&limiter_key);
        let record = user.ok_or(AuthError::InvalidConfiguration)?;
        let role = parse_role(&record.role)?;

        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|_| AuthError::InvalidConfiguration)?
            .as_secs();
        let exp = now
            .checked_add(self.token_ttl.as_secs())
            .and_then(|value| usize::try_from(value).ok())
            .ok_or(AuthError::InvalidConfiguration)?;
        let claims = TokenClaims {
            sub: record.id,
            unit_id: record.unit_id,
            user_name: record.name.clone(),
            role,
            exp,
        };
        let access_token = encode(
            &Header::new(Algorithm::HS256),
            &claims,
            &EncodingKey::from_secret(&self.secret),
        )?;

        self.repository
            .record_login(LoginAttempt {
                user_id: Some(record.id),
                unit_id: Some(record.unit_id),
                email: normalized_email,
                succeeded: true,
            })
            .await?;

        Ok(LoginResponse {
            access_token,
            token_type: "Bearer",
            expires_in: self.token_ttl.as_secs(),
            user: LoginUser {
                id: record.id,
                unit_id: record.unit_id,
                unit_name: record.unit_name,
                name: record.name,
                email: record.email,
                role,
            },
        })
    }

    pub async fn change_password(
        &self,
        context: &AuthContext,
        current_password: &str,
        new_password: &str,
    ) -> Result<(), AuthError> {
        if new_password.chars().count() < 10 || new_password.len() > 1024 {
            return Err(AuthError::InvalidPassword(
                "a nova senha deve ter no mínimo 10 caracteres e no máximo 1024 bytes",
            ));
        }
        if current_password.is_empty() || current_password.len() > 1024 {
            return Err(AuthError::InvalidPassword("senha atual inválida"));
        }
        let record = self
            .repository
            .find_user_by_id(context.user_id(), context.unit_id)
            .await?
            .filter(|record| record.active)
            .ok_or(AuthError::Unauthorized)?;
        let password_matches =
            verify_password_async(current_password.to_owned(), record.password_hash.clone())
                .await?;
        if !password_matches {
            return Err(AuthError::CurrentPasswordMismatch);
        }
        let new_hash = hash_password_async(new_password.to_owned()).await?;
        let updated = self
            .repository
            .update_password(record.id, record.unit_id, &record.password_hash, &new_hash)
            .await?;
        if !updated {
            return Err(AuthError::CurrentPasswordMismatch);
        }
        Ok(())
    }

    pub fn decode_token(&self, token: &str) -> Result<AuthContext, AuthError> {
        let mut validation = Validation::new(Algorithm::HS256);
        validation.algorithms = vec![Algorithm::HS256];
        validation.leeway = 0;
        let claims =
            decode::<TokenClaims>(token, &DecodingKey::from_secret(&self.secret), &validation)
                .map_err(|_| AuthError::InvalidToken)?
                .claims;
        Ok(AuthContext {
            sub: claims.sub,
            unit_id: claims.unit_id,
            user_name: claims.user_name,
            role: claims.role,
            exp: claims.exp,
        })
    }

    pub async fn verify_active_session(
        &self,
        context: AuthContext,
    ) -> Result<AuthContext, AuthError> {
        let record = self
            .repository
            .find_user_by_id(context.sub, context.unit_id)
            .await?
            .filter(|record| record.active)
            .ok_or(AuthError::InvalidToken)?;
        let role = parse_role(&record.role)?;
        Ok(AuthContext {
            sub: record.id,
            unit_id: record.unit_id,
            user_name: record.name,
            role,
            exp: context.exp,
        })
    }
}

pub fn hash_password(password: &str) -> Result<String, AuthError> {
    Argon2::default()
        .hash_password(password.as_bytes(), &SaltString::generate(&mut OsRng))
        .map(|hash| hash.to_string())
        .map_err(|error| AuthError::PasswordHash(format!("{error:?}")))
}

pub async fn hash_password_async(password: String) -> Result<String, AuthError> {
    tokio::task::spawn_blocking(move || hash_password(&password))
        .await
        .map_err(|error| AuthError::PasswordHash(format!("task join failed: {error}")))?
}

async fn verify_password_async(password: String, hash: String) -> Result<bool, AuthError> {
    tokio::task::spawn_blocking(move || -> Result<bool, AuthError> {
        let parsed_hash = PasswordHash::new(&hash)
            .map_err(|error| AuthError::PasswordHash(format!("{error:?}")))?;
        Ok(Argon2::default()
            .verify_password(password.as_bytes(), &parsed_hash)
            .is_ok())
    })
    .await
    .map_err(|error| AuthError::PasswordHash(format!("task join failed: {error}")))?
}

fn parse_role(value: &str) -> Result<Role, AuthError> {
    match value {
        "coordinator" => Ok(Role::Coordinator),
        "technical_staff" => Ok(Role::TechnicalStaff),
        "caregiver" => Ok(Role::Caregiver),
        _ => Err(AuthError::InvalidConfiguration),
    }
}

#[cfg(test)]
mod tests {
    use std::{sync::Arc, time::Duration};

    use async_trait::async_trait;
    use uuid::Uuid;

    use super::{AuthError, AuthRepository, AuthService, LoginAttempt};
    use crate::domain::auth::{AuthContext, Role};

    struct DemoRepository;

    #[async_trait]
    impl AuthRepository for DemoRepository {
        async fn find_user_by_email(
            &self,
            email: &str,
        ) -> Result<Option<super::AuthUserRecord>, AuthError> {
            if email != "coord@srt.local" {
                return Ok(None);
            }
            Ok(Some(super::AuthUserRecord {
                id: Uuid::from_u128(101),
                unit_id: Uuid::from_u128(201),
                unit_name: "Unidade de Teste".to_owned(),
                name: "Coordenador Demo".to_owned(),
                email: email.to_owned(),
                password_hash: "$argon2id$v=19$m=19456,t=2,p=1$9h3HG/i4SVUytoMeu4T+rw$DdYLwnWegxh8OsK5i3OXtqpSKY1aNuUpo2KWgofGyBM".to_owned(),
                role: "coordinator".to_owned(),
                active: true,
            }))
        }

        async fn find_user_by_id(
            &self,
            _: Uuid,
            _: Uuid,
        ) -> Result<Option<super::AuthUserRecord>, AuthError> {
            unreachable!("login test does not access users by id")
        }

        async fn update_password(
            &self,
            _: Uuid,
            _: Uuid,
            _: &str,
            _: &str,
        ) -> Result<bool, AuthError> {
            unreachable!("login test does not change passwords")
        }

        async fn record_login(&self, _: LoginAttempt) -> Result<(), AuthError> {
            Ok(())
        }
    }

    struct UnusedRepository;

    #[async_trait]
    impl AuthRepository for UnusedRepository {
        async fn find_user_by_email(
            &self,
            _: &str,
        ) -> Result<Option<super::AuthUserRecord>, AuthError> {
            unreachable!("token tests do not access the repository")
        }

        async fn find_user_by_id(
            &self,
            _: Uuid,
            _: Uuid,
        ) -> Result<Option<super::AuthUserRecord>, AuthError> {
            unreachable!("token tests do not access the repository")
        }

        async fn update_password(
            &self,
            _: Uuid,
            _: Uuid,
            _: &str,
            _: &str,
        ) -> Result<bool, AuthError> {
            unreachable!("token tests do not change passwords")
        }

        async fn record_login(&self, _: LoginAttempt) -> Result<(), AuthError> {
            unreachable!("token tests do not access the repository")
        }
    }

    #[test]
    fn jwt_round_trip_and_expiration_validation() {
        let service = AuthService::new(
            Arc::new(UnusedRepository),
            "a-secret-that-is-long-enough-for-hmac-256!".to_owned(),
            60,
        )
        .expect("valid auth config");
        let claims = super::TokenClaims {
            sub: Uuid::from_u128(101),
            unit_id: Uuid::from_u128(201),
            user_name: "Equipe de Teste".to_owned(),
            role: Role::TechnicalStaff,
            exp: (std::time::SystemTime::now() + Duration::from_secs(60))
                .duration_since(std::time::UNIX_EPOCH)
                .expect("future time")
                .as_secs() as usize,
        };
        let token = jsonwebtoken::encode(
            &jsonwebtoken::Header::new(jsonwebtoken::Algorithm::HS256),
            &claims,
            &jsonwebtoken::EncodingKey::from_secret(b"a-secret-that-is-long-enough-for-hmac-256!"),
        )
        .expect("JWT creation");
        let decoded = service.decode_token(&token).expect("JWT validation");
        assert_eq!(decoded.sub, claims.sub);
        assert_eq!(decoded.unit_id, claims.unit_id);
        assert_eq!(decoded.role, Role::TechnicalStaff);

        let expired_claims = AuthContext {
            sub: Uuid::from_u128(101),
            unit_id: Uuid::from_u128(201),
            user_name: "Equipe de Teste".to_owned(),
            role: Role::TechnicalStaff,
            exp: 1,
        };
        let expired = jsonwebtoken::encode(
            &jsonwebtoken::Header::new(jsonwebtoken::Algorithm::HS256),
            &expired_claims,
            &jsonwebtoken::EncodingKey::from_secret(b"a-secret-that-is-long-enough-for-hmac-256!"),
        )
        .expect("expired JWT creation");
        assert!(matches!(
            service.decode_token(&expired),
            Err(AuthError::InvalidToken)
        ));
    }

    #[tokio::test]
    async fn login_generates_a_valid_jwt_for_a_valid_argon2id_password() {
        let service = AuthService::new(
            Arc::new(DemoRepository),
            "a-secret-that-is-long-enough-for-hmac-256!".to_owned(),
            60,
        )
        .expect("valid auth config");
        let response = service
            .login("coord@srt.local", "SenhaForte123!")
            .await
            .expect("valid credentials");
        let claims = service
            .decode_token(&response.access_token)
            .expect("service-issued JWT validates");
        assert_eq!(claims.sub, response.user.id);
        assert_eq!(claims.unit_id, response.user.unit_id);
        assert_eq!(claims.role, Role::Coordinator);
    }

    struct InactiveUserRepository;

    #[async_trait]
    impl AuthRepository for InactiveUserRepository {
        async fn find_user_by_email(
            &self,
            _: &str,
        ) -> Result<Option<super::AuthUserRecord>, AuthError> {
            Ok(None)
        }

        async fn find_user_by_id(
            &self,
            user_id: Uuid,
            unit_id: Uuid,
        ) -> Result<Option<super::AuthUserRecord>, AuthError> {
            Ok(Some(super::AuthUserRecord {
                id: user_id,
                unit_id,
                unit_name: "Unidade de Teste".to_owned(),
                name: "Usuário Inativo".to_owned(),
                email: "inativo@srt.local".to_owned(),
                password_hash: "unused".to_owned(),
                role: "caregiver".to_owned(),
                active: false,
            }))
        }

        async fn update_password(
            &self,
            _: Uuid,
            _: Uuid,
            _: &str,
            _: &str,
        ) -> Result<bool, AuthError> {
            unreachable!()
        }

        async fn record_login(&self, _: LoginAttempt) -> Result<(), AuthError> {
            Ok(())
        }
    }

    #[tokio::test]
    async fn verify_active_session_rejects_deactivated_users() {
        let service = AuthService::new(
            Arc::new(InactiveUserRepository),
            "a-secret-that-is-long-enough-for-hmac-256!".to_owned(),
            60,
        )
        .expect("valid auth config");
        let context = AuthContext {
            sub: Uuid::from_u128(101),
            unit_id: Uuid::from_u128(201),
            user_name: "Usuário Inativo".to_owned(),
            role: Role::Coordinator,
            exp: usize::MAX,
        };
        assert!(matches!(
            service.verify_active_session(context).await,
            Err(AuthError::InvalidToken)
        ));
    }

    #[tokio::test]
    async fn login_throttles_after_five_consecutive_failures() {
        let service = AuthService::new(
            Arc::new(DemoRepository),
            "a-secret-that-is-long-enough-for-hmac-256!".to_owned(),
            60,
        )
        .expect("valid auth config");
        for _ in 0..5 {
            assert!(matches!(
                service.login("coord@srt.local", "wrong-password").await,
                Err(AuthError::Unauthorized)
            ));
        }
        assert!(matches!(
            service.login("coord@srt.local", "SenhaForte123!").await,
            Err(AuthError::TooManyAttempts)
        ));
    }
}

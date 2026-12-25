//! Passwords, sessions, the extractors that guard routes, and the
//! `/api/auth` and `/api/me` handlers.

use std::net::SocketAddr;

use anyhow::Context;
use argon2::Argon2;
use argon2::password_hash::phc::PasswordHash;
use argon2::password_hash::{PasswordHasher, PasswordVerifier};
use axum::Json;
use axum::extract::{ConnectInfo, FromRequestParts, State};
use axum::http::header::AUTHORIZATION;
use axum::http::request::Parts;
use axum::http::{HeaderMap, StatusCode};
use chrono::{DateTime, Duration, Utc};
use neowar_shared::protocol::{ChangePasswordRequest, LoginRequest, LoginResponse, Role, UserInfo};
use sha2::{Digest, Sha256};
use sqlx::PgPool;

use crate::AppState;
use crate::error::{ApiError, ApiResult};
use crate::rate_limit::client_address;

const SESSION_DAYS: i64 = 7;
const MIN_PASSWORD_CHARS: usize = 8;

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct User {
    pub id: i64,
    pub username: String,
    pub password_hash: String,
    pub role: String,
    pub must_change_password: bool,
    pub disabled: bool,
    pub created_at: DateTime<Utc>,
}

impl User {
    pub fn role(&self) -> Role {
        self.role
            .parse()
            .expect("the users.role check constraint allows only known roles")
    }

    pub fn info(&self) -> UserInfo {
        UserInfo {
            id: self.id,
            username: self.username.clone(),
            role: self.role(),
            must_change_password: self.must_change_password,
            disabled: self.disabled,
            created_at: self.created_at,
        }
    }
}

// --- Passwords -------------------------------------------------------------

/// Argon2id with a random salt. Runs on a blocking thread: hashing is slow by design.
pub async fn hash_password(password: String) -> ApiResult<String> {
    let hash = tokio::task::spawn_blocking(move || {
        Argon2::default()
            .hash_password(password.as_bytes())
            .map(|hash| hash.to_string())
    })
    .await?;
    hash.map_err(|error| {
        tracing::error!("password hashing failed: {error}");
        ApiError::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            "internal",
            "Something went wrong on the server.",
        )
    })
}

async fn verify_password(password: String, hash: String) -> ApiResult<bool> {
    Ok(tokio::task::spawn_blocking(move || {
        PasswordHash::new(&hash).is_ok_and(|parsed| {
            Argon2::default()
                .verify_password(password.as_bytes(), &parsed)
                .is_ok()
        })
    })
    .await?)
}

/// Usernames are stored trimmed and lower-case: 3–32 of `a-z`, `0-9`, `_`.
pub fn normalize_username(username: &str) -> ApiResult<String> {
    let username = username.trim().to_lowercase();
    let valid = (3..=32).contains(&username.len())
        && username
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_');
    if valid {
        Ok(username)
    } else {
        Err(ApiError::invalid(
            "invalid_username",
            "Usernames are 3–32 letters, digits or underscores.",
        ))
    }
}

pub fn check_password_strength(password: &str) -> ApiResult<()> {
    if password.chars().count() >= MIN_PASSWORD_CHARS {
        Ok(())
    } else {
        Err(ApiError::invalid(
            "weak_password",
            format!("Passwords need at least {MIN_PASSWORD_CHARS} characters."),
        ))
    }
}

// --- Sessions --------------------------------------------------------------

/// Only this hash is stored, so a database leak does not leak usable tokens.
pub(crate) fn hash_token(token: &str) -> Vec<u8> {
    Sha256::digest(token.as_bytes()).to_vec()
}

pub(crate) fn new_token() -> String {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).expect("the operating system provides randomness");
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// A signed-in, enabled user. The account may still need a password change;
/// use [`Active`] or [`Admin`] for routes that should refuse it until then.
pub struct Session {
    pub user: User,
    token_hash: Vec<u8>,
}

impl FromRequestParts<AppState> for Session {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> ApiResult<Self> {
        let token = parts
            .headers
            .get(AUTHORIZATION)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.strip_prefix("Bearer "))
            .ok_or_else(ApiError::unauthorized)?;
        let user = user_for_token(state, token).await?;
        let user = user.ok_or_else(ApiError::unauthorized)?;
        Ok(Self {
            user,
            token_hash: hash_token(token),
        })
    }
}

/// The enabled user whose live session `token` belongs to.
pub async fn user_for_token(state: &AppState, token: &str) -> ApiResult<Option<User>> {
    let user = sqlx::query_as(
        "SELECT u.id, u.username, u.password_hash, u.role, u.must_change_password, u.disabled, u.created_at
         FROM sessions s JOIN users u ON u.id = s.user_id
         WHERE s.token_hash = $1 AND s.expires_at > $2 AND NOT u.disabled",
    )
    .bind(hash_token(token))
    .bind(state.clock.now())
    .fetch_optional(&state.db)
    .await?;
    Ok(user)
}

/// A signed-in user who has no pending password change.
pub struct Active(pub User);

impl FromRequestParts<AppState> for Active {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> ApiResult<Self> {
        let session = Session::from_request_parts(parts, state).await?;
        if session.user.must_change_password {
            return Err(ApiError::new(
                StatusCode::FORBIDDEN,
                "password_change_required",
                "Change your password to continue.",
            ));
        }
        Ok(Self(session.user))
    }
}

/// An [`Active`] user with the admin role.
pub struct Admin(pub User);

impl FromRequestParts<AppState> for Admin {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> ApiResult<Self> {
        let Active(user) = Active::from_request_parts(parts, state).await?;
        if user.role() != Role::Admin {
            return Err(ApiError::forbidden());
        }
        Ok(Self(user))
    }
}

// --- Bootstrap -------------------------------------------------------------

/// Creates the first admin when there are no users at all. That account must
/// change its password at first login.
pub async fn bootstrap_admin(
    db: &PgPool,
    now: DateTime<Utc>,
    username: &str,
    password: &str,
) -> anyhow::Result<()> {
    let users: i64 = sqlx::query_scalar("SELECT count(*) FROM users")
        .fetch_one(db)
        .await?;
    if users > 0 {
        return Ok(());
    }
    let username = normalize_username(username)
        .ok()
        .context("NEOWAR_ADMIN_USERNAME is missing or not a valid username")?;
    let hash = hash_password(password.to_owned())
        .await
        .ok()
        .context("could not hash the bootstrap admin password")?;
    sqlx::query(
        "INSERT INTO users (username, password_hash, role, must_change_password, created_at)
         VALUES ($1, $2, 'admin', TRUE, $3)",
    )
    .bind(&username)
    .bind(hash)
    .bind(now)
    .execute(db)
    .await?;
    tracing::info!("created bootstrap admin account {username}");
    Ok(())
}

// --- Handlers --------------------------------------------------------------

pub async fn login(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(request): Json<LoginRequest>,
) -> ApiResult<Json<LoginResponse>> {
    let username = request.username.trim().to_lowercase();
    let now = state.clock.now();
    let forwarded = headers
        .get("x-forwarded-for")
        .and_then(|value| value.to_str().ok());
    let address = client_address(peer.ip(), forwarded, state.trusted_proxy);
    if !state.login_limiter.allows(&username, address, now) {
        return Err(ApiError::new(
            StatusCode::TOO_MANY_REQUESTS,
            "rate_limited",
            "Too many failed sign-in attempts. Try again later.",
        ));
    }

    let user: Option<User> =
        sqlx::query_as("SELECT id, username, password_hash, role, must_change_password, disabled, created_at FROM users WHERE username = $1")
            .bind(&username)
            .fetch_optional(&state.db)
            .await?;
    let user = match user {
        Some(user) if verify_password(request.password, user.password_hash.clone()).await? => user,
        _ => {
            state.login_limiter.record_failure(&username, address, now);
            return Err(ApiError::new(
                StatusCode::UNAUTHORIZED,
                "invalid_credentials",
                "Wrong username or password.",
            ));
        }
    };
    if user.disabled {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "account_disabled",
            "This account is disabled.",
        ));
    }
    state.login_limiter.record_success(&username);

    // One session per account: this sign-in replaces the previous one, which
    // signs that client out.
    let token = new_token();
    sqlx::query(
        "INSERT INTO sessions (token_hash, user_id, created_at, expires_at) VALUES ($1, $2, $3, $4)
         ON CONFLICT (user_id) DO UPDATE SET token_hash = EXCLUDED.token_hash,
             created_at = EXCLUDED.created_at, expires_at = EXCLUDED.expires_at",
    )
    .bind(hash_token(&token))
    .bind(user.id)
    .bind(now)
    .bind(now + Duration::days(SESSION_DAYS))
    .execute(&state.db)
    .await?;
    // The client that was signed out loses its push connection too.
    state.hub.close(user.id);
    Ok(Json(LoginResponse {
        token,
        user: user.info(),
        guest_seconds: None,
    }))
}

pub async fn logout(State(state): State<AppState>, session: Session) -> ApiResult<StatusCode> {
    sqlx::query("DELETE FROM sessions WHERE token_hash = $1")
        .bind(&session.token_hash)
        .execute(&state.db)
        .await?;
    state.hub.close(session.user.id);
    Ok(StatusCode::NO_CONTENT)
}

/// Changes the caller's own password. Their session stays signed in.
pub async fn change_password(
    State(state): State<AppState>,
    session: Session,
    Json(request): Json<ChangePasswordRequest>,
) -> ApiResult<StatusCode> {
    if !verify_password(
        request.current_password.clone(),
        session.user.password_hash.clone(),
    )
    .await?
    {
        return Err(ApiError::new(
            StatusCode::UNAUTHORIZED,
            "invalid_credentials",
            "The current password is wrong.",
        ));
    }
    check_password_strength(&request.new_password)?;
    if request.new_password == request.current_password {
        return Err(ApiError::invalid(
            "password_unchanged",
            "The new password must differ from the current one.",
        ));
    }
    let hash = hash_password(request.new_password).await?;

    sqlx::query("UPDATE users SET password_hash = $1, must_change_password = FALSE WHERE id = $2")
        .bind(hash)
        .bind(session.user.id)
        .execute(&state.db)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn me(Active(user): Active) -> Json<UserInfo> {
    Json(user.info())
}

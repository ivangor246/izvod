use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::extract::{DefaultBodyLimit, Request, State};
use axum::http::header::{COOKIE, SET_COOKIE};
use axum::http::{HeaderMap, HeaderName, StatusCode};
use axum::middleware::{Next, map_response};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use izvod_adapters::postgres::Postgres;
use izvod_application::owner_sessions::{OwnerSessions, SESSION_LIFETIME_SECONDS};
use serde::Deserialize;
use tokio::sync::Mutex;

use super::no_store;

const SESSION_COOKIE: &str = "__Host-izvod_session";
const LOGIN_INTERVAL: Duration = Duration::from_secs(1);

#[derive(Clone)]
struct AuthState {
    sessions: OwnerSessions<Postgres>,
    next_attempt: Arc<Mutex<Instant>>,
}

#[derive(Deserialize)]
struct LoginRequest {
    password: String,
}

pub(super) fn router(database: Postgres) -> Router {
    Router::new()
        .route(
            "/api/v1/auth/session",
            get(check_session).post(sign_in).delete(sign_out),
        )
        .layer(DefaultBodyLimit::max(2048))
        .layer(map_response(no_store))
        .with_state(AuthState {
            sessions: OwnerSessions::new(database),
            next_attempt: Arc::new(Mutex::new(Instant::now())),
        })
}

async fn sign_in(
    State(state): State<AuthState>,
    Json(request): Json<LoginRequest>,
) -> Result<impl IntoResponse, StatusCode> {
    let mut next_attempt = state
        .next_attempt
        .try_lock()
        .map_err(|_| StatusCode::TOO_MANY_REQUESTS)?;
    let now = Instant::now();
    if now < *next_attempt {
        return Err(StatusCode::TOO_MANY_REQUESTS);
    }
    *next_attempt = now + LOGIN_INTERVAL;

    let token = state
        .sessions
        .sign_in(request.password)
        .await
        .map_err(internal_error)?
        .ok_or(StatusCode::UNAUTHORIZED)?;
    Ok((StatusCode::NO_CONTENT, session_cookie(&token, SESSION_LIFETIME_SECONDS)))
}

async fn check_session(State(state): State<AuthState>, headers: HeaderMap) -> Result<StatusCode, StatusCode> {
    authorize(&state.sessions, &headers).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub(super) async fn require_owner(
    State(sessions): State<OwnerSessions<Postgres>>,
    request: Request,
    next: Next,
) -> Result<Response, StatusCode> {
    authorize(&sessions, request.headers()).await?;
    Ok(next.run(request).await)
}

async fn authorize(sessions: &OwnerSessions<Postgres>, headers: &HeaderMap) -> Result<(), StatusCode> {
    if let Some(token) = cookie_token(headers)
        && sessions.is_active(token).await.map_err(internal_error)?
    {
        return Ok(());
    }
    Err(StatusCode::UNAUTHORIZED)
}

async fn sign_out(State(state): State<AuthState>, headers: HeaderMap) -> Result<impl IntoResponse, StatusCode> {
    if let Some(token) = cookie_token(&headers) {
        state.sessions.sign_out(token).await.map_err(internal_error)?;
    }
    Ok((StatusCode::NO_CONTENT, session_cookie("", 0)))
}

fn cookie_token(headers: &HeaderMap) -> Option<&str> {
    headers
        .get_all(COOKIE)
        .iter()
        .filter_map(|header| header.to_str().ok())
        .flat_map(|header| header.split(';'))
        .filter_map(|cookie| cookie.trim().split_once('='))
        .find_map(|(name, token)| (name == SESSION_COOKIE).then_some(token))
}

fn session_cookie(token: &str, max_age: i32) -> [(HeaderName, String); 1] {
    [(
        SET_COOKIE,
        format!("{SESSION_COOKIE}={token}; Path=/; Max-Age={max_age}; Secure; HttpOnly; SameSite=Strict"),
    )]
}

fn internal_error(error: anyhow::Error) -> StatusCode {
    tracing::error!(error = %format_args!("{error:#}"), "Owner session request failed");
    StatusCode::INTERNAL_SERVER_ERROR
}

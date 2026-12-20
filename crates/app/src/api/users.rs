use crate::api::ApiResult;
use crate::api::{session_cookie_header, session_token, ApiError, AppState};
use app_core::domain::users::{
    AppUser, CreateUserInput, CurrentUser, LoginResult, PublicUser, ROLE_ADMIN,
};
use app_core::AppError;
use axum::extract::{ConnectInfo, Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::routing::{get, post};
use axum::{Extension, Json, Router};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Deserialize, Serialize)]
pub struct LoginInput {
    pub username: String,
    pub credential: String,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct AuthStatus {
    pub needs_setup: bool,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct ChangeCredentialInput {
    pub current: String,
    pub new_credential: String,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct ResetCredentialInput {
    pub credential: String,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct ActiveInput {
    pub active: bool,
}

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/v1/auth/status", get(status))
        .route("/api/v1/auth/users", get(public_users))
        .route("/api/v1/auth/login", post(login))
        .route("/api/v1/auth/bootstrap-admin", post(bootstrap_admin))
        .route("/api/v1/auth/me", get(me))
        .route("/api/v1/auth/logout", post(logout))
        .route("/api/v1/auth/change-credential", post(change_credential))
        .route("/api/v1/users", get(list_users).post(create_user))
        .route("/api/v1/users/{id}/credential", post(reset_credential))
        .route("/api/v1/users/{id}/active", post(set_active))
}

async fn status(State(state): State<AppState>) -> ApiResult<Json<AuthStatus>> {
    Ok(Json(AuthStatus {
        needs_setup: crate::api::blocking(state.clinic.clone(), move |c| c.users.needs_setup()).await?,
    }))
}

async fn public_users(State(state): State<AppState>) -> ApiResult<Json<Vec<PublicUser>>> {
    Ok(Json(crate::api::blocking(state.clinic.clone(), move |c| c.users.list_public_users()).await?))
}

async fn login(
    State(state): State<AppState>,
    Json(input): Json<LoginInput>,
) -> ApiResult<(HeaderMap, Json<LoginResult>)> {
    let result = crate::api::blocking(state.clinic.clone(), move |c| c.users.login(&input.username, &input.credential)).await?;
    let mut headers = HeaderMap::new();
    headers.insert(
        axum::http::header::SET_COOKIE,
        session_cookie_header(&result.token, 24 * 60 * 60),
    );
    Ok((headers, Json(result)))
}

async fn bootstrap_admin(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<std::net::SocketAddr>,
    Json(input): Json<CreateUserInput>,
) -> ApiResult<(StatusCode, Json<AppUser>)> {
    // No device-pairing layer here: first-admin setup is loopback-only.
    if !peer.ip().is_loopback() {
        return Err(ApiError(AppError::forbidden(
            "initial setup is only allowed from this machine",
        )));
    }
    let mut input = input;
    if input.role.trim().is_empty() {
        input.role = ROLE_ADMIN.to_string();
    }
    let user = crate::api::blocking(state.clinic.clone(), move |c| c.users.bootstrap_admin(input)).await?;
    Ok((StatusCode::CREATED, Json(user)))
}

async fn me(Extension(user): Extension<CurrentUser>) -> ApiResult<Json<CurrentUser>> {
    Ok(Json(user))
}

async fn logout(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> ApiResult<(HeaderMap, Json<serde_json::Value>)> {
    let token = session_token(&headers)?;
    crate::api::blocking(state.clinic.clone(), move |c| c.users.logout(&token)).await?;
    let mut out = HeaderMap::new();
    out.insert(axum::http::header::SET_COOKIE, session_cookie_header("", 0));
    Ok((out, Json(serde_json::json!({}))))
}

async fn change_credential(
    State(state): State<AppState>,
    headers: HeaderMap,
    Extension(_user): Extension<CurrentUser>,
    Json(input): Json<ChangeCredentialInput>,
) -> ApiResult<Json<CurrentUser>> {
    let token = session_token(&headers)?;
    let updated = crate::api::blocking(state.clinic.clone(), move |c| c.users.change_own_credential(
        &token,
        &input.current,
        &input.new_credential,
    )).await?;
    Ok(Json(updated))
}

async fn list_users(State(state): State<AppState>) -> ApiResult<Json<Vec<AppUser>>> {
    Ok(Json(crate::api::blocking(state.clinic.clone(), move |c| c.users.list_users()).await?))
}

async fn create_user(
    State(state): State<AppState>,
    Extension(user): Extension<CurrentUser>,
    Json(input): Json<CreateUserInput>,
) -> ApiResult<(StatusCode, Json<AppUser>)> {
    let created = crate::api::blocking(state.clinic.clone(), move |c| c.users.create_user(&user.user_id.to_string().to_string(), input)).await?;
    Ok((StatusCode::CREATED, Json(created)))
}

async fn reset_credential(
    State(state): State<AppState>,
    Extension(user): Extension<CurrentUser>,
    Path(id): Path<Uuid>,
    Json(input): Json<ResetCredentialInput>,
) -> ApiResult<Json<AppUser>> {
    let updated = crate::api::blocking(state.clinic.clone(), move |c| c.users.reset_credential(
        &user.user_id.to_string().to_string(),
        id,
        &input.credential,
    )).await?;
    Ok(Json(updated))
}

async fn set_active(
    State(state): State<AppState>,
    Extension(user): Extension<CurrentUser>,
    Path(id): Path<Uuid>,
    Json(input): Json<ActiveInput>,
) -> ApiResult<Json<AppUser>> {
    let updated =
        crate::api::blocking(state.clinic.clone(), move |c| c.users.set_active(&user.user_id.to_string().to_string(), id, input.active)).await?;
    Ok(Json(updated))
}

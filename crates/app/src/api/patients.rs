use crate::api::ApiResult;
use crate::api::{idempotency_key, AppState};
use app_core::domain::patients::{Patient, PatientInput};
use app_core::domain::users::CurrentUser;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::routing::get;
use axum::Extension;
use axum::{Json, Router};
use serde::Deserialize;
use uuid::Uuid;

#[derive(Debug, Deserialize)]
pub struct ListQuery {
    pub q: Option<String>,
}

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/v1/patients", get(list).post(create))
        .route("/api/v1/patients/{id}", get(get_one).put(update))
}

async fn list(
    State(state): State<AppState>,
    Extension(_user): Extension<CurrentUser>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Json<Vec<Patient>>> {
    Ok(Json(crate::api::blocking(state.clinic.clone(), move |c| c.patients.list(query.q.as_deref())).await?))
}

async fn create(
    State(state): State<AppState>,
    Extension(user): Extension<CurrentUser>,
    headers: HeaderMap,
    Json(input): Json<PatientInput>,
) -> ApiResult<(StatusCode, Json<Patient>)> {
    let key = idempotency_key(&headers);
    let patient = state
        .clinic
        .patients
        .create(input, &user.user_id.to_string(), key.as_deref())?;
    Ok((StatusCode::CREATED, Json(patient)))
}

async fn get_one(
    State(state): State<AppState>,
    Extension(_user): Extension<CurrentUser>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Patient>> {
    Ok(Json(crate::api::blocking(state.clinic.clone(), move |c| c.patients.get(id)).await?))
}

async fn update(
    State(state): State<AppState>,
    Extension(user): Extension<CurrentUser>,
    Path(id): Path<Uuid>,
    Json(input): Json<PatientInput>,
) -> ApiResult<Json<Patient>> {
    Ok(Json(crate::api::blocking(state.clinic.clone(), move |c| c.patients.update(
        id,
        input,
        &user.user_id.to_string(),
    )).await?))
}

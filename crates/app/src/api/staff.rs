use crate::api::ApiResult;
use crate::api::{idempotency_key, AppState};
use app_core::domain::staff::{StaffInput, StaffMember};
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
        .route("/api/v1/staff", get(list).post(create))
        .route("/api/v1/staff/{id}", get(get_one).put(update))
}

async fn list(
    State(state): State<AppState>,
    Extension(_user): Extension<CurrentUser>,
    Query(query): Query<ListQuery>,
) -> ApiResult<Json<Vec<StaffMember>>> {
    Ok(Json(crate::api::blocking(state.clinic.clone(), move |c| c.staff.list(query.q.as_deref())).await?))
}

async fn create(
    State(state): State<AppState>,
    Extension(user): Extension<CurrentUser>,
    headers: HeaderMap,
    Json(input): Json<StaffInput>,
) -> ApiResult<(StatusCode, Json<StaffMember>)> {
    let key = idempotency_key(&headers);
    let member = crate::api::blocking(state.clinic.clone(), move |c| c.staff.create(input, &user.user_id.to_string(), key.as_deref())).await?;
    Ok((StatusCode::CREATED, Json(member)))
}

async fn get_one(
    State(state): State<AppState>,
    Extension(_user): Extension<CurrentUser>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<StaffMember>> {
    Ok(Json(crate::api::blocking(state.clinic.clone(), move |c| c.staff.get(id)).await?))
}

async fn update(
    State(state): State<AppState>,
    Extension(user): Extension<CurrentUser>,
    Path(id): Path<Uuid>,
    Json(input): Json<StaffInput>,
) -> ApiResult<Json<StaffMember>> {
    Ok(Json(crate::api::blocking(state.clinic.clone(), move |c| c.staff.update(
        id,
        input,
        &user.user_id.to_string(),
    )).await?))
}

use crate::api::ApiResult;
use crate::api::AppState;
use app_core::domain::payroll::{PayrollPreview, PayrollRun, PayrollRunDetail};
use app_core::domain::users::CurrentUser;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::get;
use axum::Extension;
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Deserialize)]
pub struct PreviewQuery {
    pub period: String,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct RunInput {
    pub period: String,
}

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/v1/payroll/preview", get(preview))
        .route("/api/v1/payroll/runs", get(list_runs).post(finalize))
        .route("/api/v1/payroll/runs/{id}", get(get_run))
}

async fn preview(
    State(state): State<AppState>,
    Extension(_user): Extension<CurrentUser>,
    Query(query): Query<PreviewQuery>,
) -> ApiResult<Json<PayrollPreview>> {
    Ok(Json(crate::api::blocking(state.clinic.clone(), move |c| c.payroll.preview(&query.period)).await?))
}

async fn finalize(
    State(state): State<AppState>,
    Extension(user): Extension<CurrentUser>,
    Json(input): Json<RunInput>,
) -> ApiResult<(StatusCode, Json<PayrollRunDetail>)> {
    let detail = crate::api::blocking(state.clinic.clone(), move |c| c.payroll.finalize(&input.period, &user.user_id.to_string())).await?;
    Ok((StatusCode::CREATED, Json(detail)))
}

async fn list_runs(
    State(state): State<AppState>,
    Extension(_user): Extension<CurrentUser>,
) -> ApiResult<Json<Vec<PayrollRun>>> {
    Ok(Json(crate::api::blocking(state.clinic.clone(), move |c| c.payroll.list_runs()).await?))
}

async fn get_run(
    State(state): State<AppState>,
    Extension(_user): Extension<CurrentUser>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<PayrollRunDetail>> {
    Ok(Json(crate::api::blocking(state.clinic.clone(), move |c| c.payroll.get_run(id)).await?))
}

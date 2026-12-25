use crate::api::ApiResult;
use crate::api::{idempotency_key, AppState};
use app_core::domain::billing::PriceInput;
use app_core::domain::laboratory::*;
use app_core::domain::users::CurrentUser;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::routing::get;
use axum::Extension;
use axum::{Json, Router};
use serde::Deserialize;
use uuid::Uuid;

#[derive(Debug, Deserialize)]
pub struct LabTestsQuery {
    pub q: Option<String>,
    pub category: Option<String>,
    pub active: Option<String>,
    pub limit: Option<usize>,
    /// `priced=true` offers only tests with a price
    /// (clinician-facing search; catalogue screens omit it).
    pub priced: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct LabOrdersQuery {
    pub status: Option<String>,
    pub patient_id: Option<Uuid>,
}

#[derive(Debug, Deserialize)]
pub struct PatientResultsQuery {
    pub verified_only: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct TrendQuery {
    pub test_id: Uuid,
}

pub fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/api/v1/lab-tests",
            get(list_lab_tests).post(create_lab_test),
        )
        .route(
            "/api/v1/lab-tests/{id}",
            get(get_lab_test).put(update_lab_test),
        )
        .route(
            "/api/v1/lab-tests/{id}/price",
            axum::routing::put(set_lab_test_price),
        )
        .route(
            "/api/v1/lab-tests/{id}/archive",
            axum::routing::post(archive_lab_test),
        )
        .route(
            "/api/v1/lab-tests/{id}/restore",
            axum::routing::post(restore_lab_test),
        )
        .route(
            "/api/v1/lab-orders",
            get(list_lab_orders).post(create_lab_order),
        )
        .route("/api/v1/lab-orders/{id}", get(get_lab_order))
        .route(
            "/api/v1/lab-orders/{id}/cancel",
            axum::routing::post(cancel_lab_order),
        )
        .route(
            "/api/v1/lab-orders/{id}/samples",
            axum::routing::post(record_sample),
        )
        .route(
            "/api/v1/lab-orders/{id}/results",
            axum::routing::post(enter_result),
        )
        .route(
            "/api/v1/lab-orders/{id}/verify",
            axum::routing::post(verify_order),
        )
        .route(
            "/api/v1/lab-results/{id}/amend",
            axum::routing::post(amend_result),
        )
        .route(
            "/api/v1/patients/{id}/lab-results",
            get(patient_lab_results),
        )
        .route(
            "/api/v1/patients/{id}/lab-results/trend",
            get(patient_lab_trend),
        )
}

async fn create_lab_test(
    State(state): State<AppState>,
    Extension(user): Extension<CurrentUser>,
    Json(input): Json<LabTestInput>,
) -> ApiResult<(StatusCode, Json<LabTestDetail>)> {
    let actor = user.user_id.to_string();
    Ok((
        StatusCode::CREATED,
        Json(
            crate::api::blocking(state.clinic.clone(), move |c| {
                c.laboratory.create_test(input, &actor)
            })
            .await?,
        ),
    ))
}

async fn list_lab_tests(
    State(state): State<AppState>,
    Extension(_user): Extension<CurrentUser>,
    Query(q): Query<LabTestsQuery>,
) -> ApiResult<Json<Vec<LabTest>>> {
    let active_only = q.active.as_deref() != Some("false");
    let priced_only = q.priced.as_deref() == Some("true");
    Ok(Json(
        crate::api::blocking(state.clinic.clone(), move |c| {
            c.laboratory.list_tests(
                active_only,
                q.category.as_deref(),
                q.q.as_deref(),
                q.limit,
                priced_only,
            )
        })
        .await?,
    ))
}

async fn update_lab_test(
    State(state): State<AppState>,
    Extension(user): Extension<CurrentUser>,
    Path(id): Path<Uuid>,
    Json(input): Json<LabTestInput>,
) -> ApiResult<Json<LabTestDetail>> {
    Ok(Json(
        crate::api::blocking(state.clinic.clone(), move |c| {
            c.laboratory
                .update_test(id, input, &user.user_id.to_string())
        })
        .await?,
    ))
}

async fn set_lab_test_price(
    State(state): State<AppState>,
    Extension(user): Extension<CurrentUser>,
    Path(id): Path<Uuid>,
    Json(input): Json<PriceInput>,
) -> ApiResult<Json<LabTestDetail>> {
    Ok(Json(
        crate::api::blocking(state.clinic.clone(), move |c| {
            c.laboratory
                .set_test_price(id, input.price_ugx, &user.user_id.to_string())
        })
        .await?,
    ))
}

async fn archive_lab_test(
    State(state): State<AppState>,
    Extension(user): Extension<CurrentUser>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<LabTestDetail>> {
    Ok(Json(
        crate::api::blocking(state.clinic.clone(), move |c| {
            c.laboratory.archive_test(id, &user.user_id.to_string())
        })
        .await?,
    ))
}

async fn restore_lab_test(
    State(state): State<AppState>,
    Extension(user): Extension<CurrentUser>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<LabTestDetail>> {
    Ok(Json(
        crate::api::blocking(state.clinic.clone(), move |c| {
            c.laboratory.restore_test(id, &user.user_id.to_string())
        })
        .await?,
    ))
}

async fn get_lab_test(
    State(state): State<AppState>,
    Extension(_user): Extension<CurrentUser>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<LabTestDetail>> {
    Ok(Json(
        crate::api::blocking(state.clinic.clone(), move |c| c.laboratory.get_test(id)).await?,
    ))
}

async fn create_lab_order(
    State(state): State<AppState>,
    Extension(user): Extension<CurrentUser>,
    headers: HeaderMap,
    Json(input): Json<CreateLabOrderInput>,
) -> ApiResult<(StatusCode, Json<LabOrder>)> {
    let key = idempotency_key(&headers);
    Ok((
        StatusCode::CREATED,
        Json(
            crate::api::blocking(state.clinic.clone(), move |c| {
                c.laboratory
                    .create_order(input, &user.user_id.to_string(), key.as_deref())
            })
            .await?,
        ),
    ))
}

async fn list_lab_orders(
    State(state): State<AppState>,
    Extension(_user): Extension<CurrentUser>,
    Query(q): Query<LabOrdersQuery>,
) -> ApiResult<Json<Vec<LabOrderSummary>>> {
    Ok(Json(
        crate::api::blocking(state.clinic.clone(), move |c| {
            c.laboratory.list_orders(q.status.as_deref(), q.patient_id)
        })
        .await?,
    ))
}

async fn get_lab_order(
    State(state): State<AppState>,
    Extension(_user): Extension<CurrentUser>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<LabOrderView>> {
    Ok(Json(
        crate::api::blocking(state.clinic.clone(), move |c| c.laboratory.get_view(id)).await?,
    ))
}

async fn record_sample(
    State(state): State<AppState>,
    Extension(user): Extension<CurrentUser>,
    Path(id): Path<Uuid>,
    Json(input): Json<SampleInput>,
) -> ApiResult<(StatusCode, Json<LabSample>)> {
    let actor = user.user_id.to_string();
    Ok((
        StatusCode::CREATED,
        Json(
            crate::api::blocking(state.clinic.clone(), move |c| {
                c.laboratory.record_sample(id, input, &actor)
            })
            .await?,
        ),
    ))
}

async fn enter_result(
    State(state): State<AppState>,
    Extension(user): Extension<CurrentUser>,
    Path(id): Path<Uuid>,
    Json(input): Json<ResultInput>,
) -> ApiResult<(StatusCode, Json<LabResult>)> {
    let actor = user.user_id.to_string();
    Ok((
        StatusCode::CREATED,
        Json(
            crate::api::blocking(state.clinic.clone(), move |c| {
                c.laboratory.enter_result(id, input, &actor)
            })
            .await?,
        ),
    ))
}

async fn verify_order(
    State(state): State<AppState>,
    Extension(user): Extension<CurrentUser>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Json(input): Json<VerifyLabOrderInput>,
) -> ApiResult<Json<LabOrderView>> {
    let key = idempotency_key(&headers);
    Ok(Json(
        crate::api::blocking(state.clinic.clone(), move |c| {
            c.laboratory
                .verify_order(id, input, &user.user_id.to_string(), key.as_deref())
        })
        .await?,
    ))
}

#[derive(serde::Deserialize)]
struct CancelLabOrderInput {
    reason: String,
}

async fn cancel_lab_order(
    State(state): State<AppState>,
    Extension(user): Extension<CurrentUser>,
    Path(id): Path<Uuid>,
    Json(input): Json<CancelLabOrderInput>,
) -> ApiResult<Json<serde_json::Value>> {
    let order = crate::api::blocking(state.clinic.clone(), move |c| {
        c.laboratory
            .cancel_order(id, &input.reason, &user.user_id.to_string())
    })
    .await?;
    Ok(Json(serde_json::json!({ "id": order.id, "status": order.status })))
}

async fn amend_result(
    State(state): State<AppState>,
    Extension(user): Extension<CurrentUser>,
    Path(id): Path<Uuid>,
    Json(input): Json<AmendResultInput>,
) -> ApiResult<Json<LabResult>> {
    Ok(Json(
        crate::api::blocking(state.clinic.clone(), move |c| {
            c.laboratory
                .amend_result(id, input, &user.user_id.to_string())
        })
        .await?,
    ))
}

async fn patient_lab_results(
    State(state): State<AppState>,
    Extension(_user): Extension<CurrentUser>,
    Path(id): Path<Uuid>,
    Query(q): Query<PatientResultsQuery>,
) -> ApiResult<Json<Vec<LabResult>>> {
    let verified_only = q.verified_only.as_deref() != Some("false");
    Ok(Json(
        crate::api::blocking(state.clinic.clone(), move |c| {
            c.laboratory.patient_results(id, verified_only)
        })
        .await?,
    ))
}

async fn patient_lab_trend(
    State(state): State<AppState>,
    Extension(_user): Extension<CurrentUser>,
    Path(id): Path<Uuid>,
    Query(q): Query<TrendQuery>,
) -> ApiResult<Json<Vec<LabResult>>> {
    Ok(Json(
        crate::api::blocking(state.clinic.clone(), move |c| {
            c.laboratory.trend(id, q.test_id)
        })
        .await?,
    ))
}

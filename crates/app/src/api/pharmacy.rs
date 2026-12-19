use crate::api::ApiResult;
use crate::api::{idempotency_key, AppState};
use app_core::domain::billing::PriceInput;
use app_core::domain::pharmacy::*;
use app_core::domain::users::CurrentUser;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::routing::get;
use axum::Extension;
use axum::{Json, Router};
use serde::Deserialize;
use uuid::Uuid;

#[derive(Debug, Deserialize)]
pub struct MedicinesQuery {
    pub active: Option<String>,
    pub q: Option<String>,
    pub limit: Option<usize>,
}

pub fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/api/v1/medicines",
            get(list_medicines).post(create_medicine),
        )
        .route(
            "/api/v1/medicines/{id}/price",
            axum::routing::put(set_medicine_price),
        )
        .route("/api/v1/stock-batches", axum::routing::post(receive_stock))
        .route(
            "/api/v1/encounters/{id}/prescriptions",
            axum::routing::post(create_prescription),
        )
        .route("/api/v1/prescriptions", get(list_pending))
        .route("/api/v1/prescriptions/{id}", get(get_prescription))
        .route(
            "/api/v1/prescriptions/{id}/dispense",
            axum::routing::post(dispense),
        )
}

async fn create_medicine(
    State(state): State<AppState>,
    Extension(user): Extension<CurrentUser>,
    Json(input): Json<MedicineInput>,
) -> ApiResult<(StatusCode, Json<Medicine>)> {
    Ok((
        StatusCode::CREATED,
        Json(
            state
                .clinic
                .pharmacy
                .create_medicine(input, &user.user_id.to_string())?,
        ),
    ))
}

async fn set_medicine_price(
    State(state): State<AppState>,
    Extension(user): Extension<CurrentUser>,
    Path(id): Path<Uuid>,
    Json(input): Json<PriceInput>,
) -> ApiResult<Json<Medicine>> {
    Ok(Json(crate::api::blocking(state.clinic.clone(), move |c| {
        c.pharmacy.set_medicine_price(id, input.price_ugx, &user.user_id.to_string())
    })
    .await?))
}

async fn list_medicines(
    State(state): State<AppState>,
    Extension(_user): Extension<CurrentUser>,
    Query(q): Query<MedicinesQuery>,
) -> ApiResult<Json<Vec<MedicineStock>>> {
    let active_only = q.active.as_deref() != Some("false");
    Ok(Json(crate::api::blocking(state.clinic.clone(), move |c| {
        c.pharmacy.list_medicines(active_only, q.q.as_deref(), q.limit)
    }).await?))
}

async fn receive_stock(
    State(state): State<AppState>,
    Extension(user): Extension<CurrentUser>,
    Json(input): Json<ReceiveStockInput>,
) -> ApiResult<(StatusCode, Json<StockBatch>)> {
    Ok((
        StatusCode::CREATED,
        Json(
            state
                .clinic
                .pharmacy
                .receive_stock(input, &user.user_id.to_string())?,
        ),
    ))
}

async fn create_prescription(
    State(state): State<AppState>,
    Extension(user): Extension<CurrentUser>,
    Path(id): Path<Uuid>,
    Json(input): Json<CreatePrescriptionInput>,
) -> ApiResult<(StatusCode, Json<Prescription>)> {
    Ok((
        StatusCode::CREATED,
        Json(
            state
                .clinic
                .pharmacy
                .create_prescription(id, input, &user.user_id.to_string())?,
        ),
    ))
}

async fn list_pending(
    State(state): State<AppState>,
    Extension(_user): Extension<CurrentUser>,
) -> ApiResult<Json<Vec<PrescriptionView>>> {
    Ok(Json(crate::api::blocking(state.clinic.clone(), move |c| c.pharmacy.list_pending()).await?))
}

async fn get_prescription(
    State(state): State<AppState>,
    Extension(_user): Extension<CurrentUser>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<PrescriptionView>> {
    Ok(Json(crate::api::blocking(state.clinic.clone(), move |c| c.pharmacy.get_view(id)).await?))
}

async fn dispense(
    State(state): State<AppState>,
    Extension(user): Extension<CurrentUser>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Json(input): Json<DispenseInput>,
) -> ApiResult<Json<DispenseResult>> {
    let key = idempotency_key(&headers);
    let input = if input.items.is_empty() {
        None
    } else {
        Some(input)
    };
    Ok(Json(crate::api::blocking(state.clinic.clone(), move |c| c.pharmacy.dispense(
        id,
        input,
        &user.user_id.to_string(),
        key.as_deref(),
    )).await?))
}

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
    /// `priced=true` offers only medicines with a selling price
    /// (clinician-facing search; catalogue screens omit it).
    pub priced: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct ReferenceQuery {
    pub q: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct SuggestQuery {
    pub medicine_id: Uuid,
    pub weight_kg: Option<f64>,
    pub age_months: Option<i64>,
    /// Comma-separated ICD-10 codes from the encounter diagnoses.
    pub icd10: Option<String>,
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
        .route(
            "/api/v1/medicines/{id}",
            axum::routing::put(update_medicine),
        )
        .route(
            "/api/v1/medicines/{id}/archive",
            axum::routing::post(archive_medicine),
        )
        .route(
            "/api/v1/medicines/{id}/restore",
            axum::routing::post(restore_medicine),
        )
        .route("/api/v1/drugs/suggest", get(suggest_dose))
        .route("/api/v1/drugs/reference", get(search_drug_reference))
        .route("/api/v1/stock-batches", axum::routing::post(receive_stock))
        .route("/api/v1/stock-batches/next-number", get(next_batch_number))
        .route(
            "/api/v1/stock-receipts",
            axum::routing::post(receive_stock_bulk),
        )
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
            crate::api::blocking(state.clinic.clone(), move |c| {
                c.pharmacy.create_medicine(input, &user.user_id.to_string())
            })
            .await?,
        ),
    ))
}

async fn set_medicine_price(
    State(state): State<AppState>,
    Extension(user): Extension<CurrentUser>,
    Path(id): Path<Uuid>,
    Json(input): Json<PriceInput>,
) -> ApiResult<Json<Medicine>> {
    Ok(Json(
        crate::api::blocking(state.clinic.clone(), move |c| {
            c.pharmacy
                .set_medicine_price(id, input.price_ugx, &user.user_id.to_string())
        })
        .await?,
    ))
}

async fn update_medicine(
    State(state): State<AppState>,
    Extension(user): Extension<CurrentUser>,
    Path(id): Path<Uuid>,
    Json(input): Json<MedicineInput>,
) -> ApiResult<Json<Medicine>> {
    Ok(Json(
        crate::api::blocking(state.clinic.clone(), move |c| {
            c.pharmacy.update_medicine(id, input, &user.user_id.to_string())
        })
        .await?,
    ))
}

async fn archive_medicine(
    State(state): State<AppState>,
    Extension(user): Extension<CurrentUser>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Medicine>> {
    Ok(Json(
        crate::api::blocking(state.clinic.clone(), move |c| {
            c.pharmacy.archive_medicine(id, &user.user_id.to_string())
        })
        .await?,
    ))
}

async fn restore_medicine(
    State(state): State<AppState>,
    Extension(user): Extension<CurrentUser>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Medicine>> {
    Ok(Json(
        crate::api::blocking(state.clinic.clone(), move |c| {
            c.pharmacy.restore_medicine(id, &user.user_id.to_string())
        })
        .await?,
    ))
}

async fn list_medicines(
    State(state): State<AppState>,
    Extension(_user): Extension<CurrentUser>,
    Query(q): Query<MedicinesQuery>,
) -> ApiResult<Json<Vec<MedicineStock>>> {
    let active_only = q.active.as_deref() != Some("false");
    let priced_only = q.priced.as_deref() == Some("true");
    Ok(Json(
        crate::api::blocking(state.clinic.clone(), move |c| {
            c.pharmacy
                .list_medicines(active_only, q.q.as_deref(), q.limit, priced_only)
        })
        .await?,
    ))
}

async fn search_drug_reference(
    State(state): State<AppState>,
    Extension(_user): Extension<CurrentUser>,
    Query(q): Query<ReferenceQuery>,
) -> ApiResult<Json<Vec<DrugReferenceHit>>> {
    let query = q.q.unwrap_or_default();
    Ok(Json(
        crate::api::blocking(state.clinic.clone(), move |c| {
            c.pharmacy.search_drug_reference(&query)
        })
        .await?,
    ))
}

async fn suggest_dose(
    State(state): State<AppState>,
    Extension(_user): Extension<CurrentUser>,
    Query(q): Query<SuggestQuery>,
) -> ApiResult<Json<Option<app_core::domain::drugs::DoseSuggestion>>> {
    let codes: Vec<String> = q
        .icd10
        .as_deref()
        .unwrap_or("")
        .split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    Ok(Json(
        crate::api::blocking(state.clinic.clone(), move |c| {
            c.pharmacy
                .suggest_dose(q.medicine_id, q.weight_kg, q.age_months, &codes)
        })
        .await?,
    ))
}

#[derive(serde::Serialize)]
struct NextBatchNumber {
    batch_number: String,
}

async fn next_batch_number(
    State(state): State<AppState>,
    Extension(_user): Extension<CurrentUser>,
) -> ApiResult<Json<NextBatchNumber>> {
    Ok(Json(NextBatchNumber {
        batch_number: crate::api::blocking(state.clinic.clone(), move |c| {
            c.pharmacy.next_batch_number()
        })
        .await?,
    }))
}

async fn receive_stock(
    State(state): State<AppState>,
    Extension(user): Extension<CurrentUser>,
    Json(input): Json<ReceiveStockInput>,
) -> ApiResult<(StatusCode, Json<StockBatch>)> {
    Ok((
        StatusCode::CREATED,
        Json(
            crate::api::blocking(state.clinic.clone(), move |c| {
                c.pharmacy.receive_stock(input, &user.user_id.to_string())
            })
            .await?,
        ),
    ))
}

async fn receive_stock_bulk(
    State(state): State<AppState>,
    Extension(user): Extension<CurrentUser>,
    headers: HeaderMap,
    Json(input): Json<ReceiveStockBulkInput>,
) -> ApiResult<(StatusCode, Json<StockReceiptView>)> {
    let key = idempotency_key(&headers);
    Ok((
        StatusCode::CREATED,
        Json(
            crate::api::blocking(state.clinic.clone(), move |c| {
                c.pharmacy
                    .receive_stock_bulk(input, &user.user_id.to_string(), key.as_deref())
            })
            .await?,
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
            crate::api::blocking(state.clinic.clone(), move |c| {
                c.pharmacy
                    .create_prescription(id, input, &user.user_id.to_string())
            })
            .await?,
        ),
    ))
}

async fn list_pending(
    State(state): State<AppState>,
    Extension(_user): Extension<CurrentUser>,
) -> ApiResult<Json<Vec<PrescriptionView>>> {
    Ok(Json(
        crate::api::blocking(state.clinic.clone(), move |c| c.pharmacy.list_pending()).await?,
    ))
}

async fn get_prescription(
    State(state): State<AppState>,
    Extension(_user): Extension<CurrentUser>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<PrescriptionView>> {
    Ok(Json(
        crate::api::blocking(state.clinic.clone(), move |c| c.pharmacy.get_view(id)).await?,
    ))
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
    Ok(Json(
        crate::api::blocking(state.clinic.clone(), move |c| {
            c.pharmacy
                .dispense(id, input, &user.user_id.to_string(), key.as_deref())
        })
        .await?,
    ))
}

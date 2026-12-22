use super::require_admin;
use crate::api::ApiResult;
use crate::api::{idempotency_key, AppState};
use app_core::domain::billing::*;
use app_core::domain::users::CurrentUser;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::routing::get;
use axum::Extension;
use axum::{Json, Router};
use serde::Deserialize;
use uuid::Uuid;

#[derive(Debug, Deserialize)]
pub struct InvoicesQuery {
    pub status: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct PaymentsQuery {
    pub from: Option<String>,
    pub to: Option<String>,
    pub q: Option<String>,
    pub method: Option<String>,
}

pub fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/api/v1/encounters/{id}/invoice",
            axum::routing::post(ensure_invoice),
        )
        .route("/api/v1/invoices", get(list_invoices))
        .route("/api/v1/payments", get(list_payments))
        .route("/api/v1/invoices/{id}", get(get_invoice))
        .route(
            "/api/v1/invoices/{id}/payments",
            axum::routing::post(record_payment),
        )
        .route(
            "/api/v1/invoices/{id}/payments/{payment_id}/void",
            axum::routing::post(void_payment),
        )
        .route("/api/v1/uncharged-charges", get(list_uncharged))
        .route(
            "/api/v1/uncharged-charges/{kind}/{ref_id}/post",
            axum::routing::post(post_uncharged),
        )
        .route(
            "/api/v1/invoices/{id}/discount",
            axum::routing::post(apply_discount),
        )
        .route(
            "/api/v1/invoices/{id}/account",
            axum::routing::post(assign_account),
        )
        .route(
            "/api/v1/invoices/{id}/due-date",
            axum::routing::post(set_due_date),
        )
        .route("/api/v1/encounters/{id}/bill", get(encounter_bill))
        .route(
            "/api/v1/lab-orders/{id}/cancel-pending-charge",
            axum::routing::post(cancel_pending_lab_charge),
        )
        .route(
            "/api/v1/settings/billing-mode",
            get(get_billing_mode).put(set_billing_mode),
        )
        .route(
            "/api/v1/settings/consultation-fee",
            get(get_consultation_fee).put(set_consultation_fee),
        )
        .route(
            "/api/v1/settings/facility",
            get(get_facility).put(set_facility),
        )
}

#[derive(serde::Deserialize)]
struct VoidInput {
    reason: String,
}

async fn void_payment(
    State(state): State<AppState>,
    Extension(user): Extension<CurrentUser>,
    Path((invoice_id, payment_id)): Path<(Uuid, Uuid)>,
    Json(input): Json<VoidInput>,
) -> ApiResult<Json<Payment>> {
    let actor = user.user_id.to_string();
    Ok(Json(
        crate::api::blocking(state.clinic.clone(), move |c| {
            c.billing.void_payment(invoice_id, payment_id, &input.reason, &actor)
        })
        .await?,
    ))
}

async fn list_uncharged(
    State(state): State<AppState>,
    Extension(_user): Extension<CurrentUser>,
) -> ApiResult<Json<Vec<UnchargedCharge>>> {
    Ok(Json(
        crate::api::blocking(state.clinic.clone(), move |c| c.billing.list_uncharged()).await?,
    ))
}

async fn post_uncharged(
    State(state): State<AppState>,
    Extension(user): Extension<CurrentUser>,
    Path((kind, ref_id)): Path<(String, Uuid)>,
) -> ApiResult<Json<InvoiceDetail>> {
    let actor = user.user_id.to_string();
    Ok(Json(
        crate::api::blocking(state.clinic.clone(), move |c| {
            c.billing.post_uncharged(&kind, ref_id, &actor)
        })
        .await?,
    ))
}

/// Read-only bill for an encounter, for the "visit bill" pill on
/// clinical screens. Returns null until the first charge lands.
async fn encounter_bill(
    State(state): State<AppState>,
    Extension(_user): Extension<CurrentUser>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Option<InvoiceDetail>>> {
    Ok(Json(
        crate::api::blocking(state.clinic.clone(), move |c| c.billing.bill_for_encounter(id)).await?,
    ))
}

/// Cancel a lab charge taken at order time, before sampling.
/// Cashier-side only (billing area; see `areas_for_path`).
async fn cancel_pending_lab_charge(
    State(state): State<AppState>,
    Extension(user): Extension<CurrentUser>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<InvoiceDetail>> {
    let actor = user.user_id.to_string();
    Ok(Json(
        crate::api::blocking(state.clinic.clone(), move |c| {
            c.billing.cancel_pending_lab_charge(id, &actor)
        })
        .await?,
    ))
}

#[derive(serde::Deserialize)]
struct BillingModeInput {
    billing_mode: String,
}

/// Readable by any signed-in role (screens adapt their prompts);
/// changes are admin-only, like the consultation fee.
async fn get_billing_mode(
    State(state): State<AppState>,
    Extension(_user): Extension<CurrentUser>,
) -> ApiResult<Json<serde_json::Value>> {
    let mode = crate::api::blocking(state.clinic.clone(), move |c| c.billing.billing_mode()).await?;
    Ok(Json(serde_json::json!({ "billing_mode": mode })))
}

async fn set_billing_mode(
    State(state): State<AppState>,
    Extension(user): Extension<CurrentUser>,
    Json(input): Json<BillingModeInput>,
) -> ApiResult<Json<serde_json::Value>> {
    require_admin(&user)?;
    let actor = user.user_id.to_string();
    let mode = crate::api::blocking(state.clinic.clone(), move |c| {
        c.billing.set_billing_mode(&input.billing_mode, &actor)
    })
    .await?;
    Ok(Json(serde_json::json!({ "billing_mode": mode })))
}

async fn get_consultation_fee(
    State(state): State<AppState>,
    Extension(user): Extension<CurrentUser>,
) -> ApiResult<Json<serde_json::Value>> {
    require_admin(&user)?;
    let fee = crate::api::blocking(state.clinic.clone(), move |c| c.billing.consultation_fee()).await?;
    Ok(Json(serde_json::json!({ "consultation_fee_ugx": fee })))
}

async fn set_consultation_fee(
    State(state): State<AppState>,
    Extension(user): Extension<CurrentUser>,
    Json(input): Json<PriceInput>,
) -> ApiResult<Json<serde_json::Value>> {
    require_admin(&user)?;
    let actor = user.user_id.to_string();
    let fee = crate::api::blocking(state.clinic.clone(), move |c| {
        c.billing.set_consultation_fee(input.price_ugx, &actor)
    })
    .await?;
    Ok(Json(serde_json::json!({ "consultation_fee_ugx": fee })))
}

/// Facility identity for printed documents. Readable by any signed-in
/// role (Billing/Lab print it); writes are admin-only.
async fn get_facility(
    State(state): State<AppState>,
    Extension(_user): Extension<CurrentUser>,
) -> ApiResult<Json<FacilityProfile>> {
    Ok(Json(
        crate::api::blocking(state.clinic.clone(), move |c| c.billing.facility_profile()).await?,
    ))
}

async fn set_facility(
    State(state): State<AppState>,
    Extension(user): Extension<CurrentUser>,
    Json(input): Json<FacilityProfile>,
) -> ApiResult<Json<FacilityProfile>> {
    require_admin(&user)?;
    let actor = user.user_id.to_string();
    Ok(Json(
        crate::api::blocking(state.clinic.clone(), move |c| {
            c.billing.set_facility_profile(&input, &actor)
        })
        .await?,
    ))
}

async fn ensure_invoice(
    State(state): State<AppState>,
    Extension(user): Extension<CurrentUser>,
    Path(id): Path<Uuid>,
) -> ApiResult<(StatusCode, Json<InvoiceDetail>)> {
    Ok((
        StatusCode::CREATED,
        Json(
            crate::api::blocking(state.clinic.clone(), move |c| c.billing.ensure_invoice(id, &user.user_id.to_string())).await?,
        ),
    ))
}

async fn list_invoices(
    State(state): State<AppState>,
    Extension(_user): Extension<CurrentUser>,
    Query(q): Query<InvoicesQuery>,
) -> ApiResult<Json<Vec<InvoiceView>>> {
    Ok(Json(
        crate::api::blocking(state.clinic.clone(), move |c| c.billing.list_invoice_views(q.status.as_deref())).await?,
    ))
}

async fn list_payments(
    State(state): State<AppState>,
    Extension(_user): Extension<CurrentUser>,
    Query(q): Query<PaymentsQuery>,
) -> ApiResult<Json<Vec<PaymentView>>> {
    Ok(Json(
        crate::api::blocking(state.clinic.clone(), move |c| {
            c.billing.list_payments(q.from.as_deref(), q.to.as_deref(), q.method.as_deref(), q.q.as_deref())
        })
        .await?,
    ))
}

async fn get_invoice(
    State(state): State<AppState>,
    Extension(_user): Extension<CurrentUser>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<InvoiceDetail>> {
    Ok(Json(crate::api::blocking(state.clinic.clone(), move |c| c.billing.get_invoice(id)).await?))
}

async fn apply_discount(
    State(state): State<AppState>,
    Extension(user): Extension<CurrentUser>,
    Path(id): Path<Uuid>,
    Json(input): Json<DiscountInput>,
) -> ApiResult<Json<InvoiceDetail>> {
    Ok(Json(crate::api::blocking(state.clinic.clone(), move |c| c.billing.apply_discount(
        id,
        input,
        &user.user_id.to_string(),
    )).await?))
}

async fn assign_account(
    State(state): State<AppState>,
    Extension(user): Extension<CurrentUser>,
    Path(id): Path<Uuid>,
    Json(input): Json<AssignAccountInput>,
) -> ApiResult<Json<InvoiceDetail>> {
    Ok(Json(crate::api::blocking(state.clinic.clone(), move |c| c.billing.assign_invoice_account(
        id,
        input.billing_account_id,
        &user.user_id.to_string(),
    )).await?))
}

async fn set_due_date(
    State(state): State<AppState>,
    Extension(user): Extension<CurrentUser>,
    Path(id): Path<Uuid>,
    Json(input): Json<DueDateInput>,
) -> ApiResult<Json<InvoiceDetail>> {
    Ok(Json(crate::api::blocking(state.clinic.clone(), move |c| c.billing.set_due_date(
        id,
        input.due_date,
        &user.user_id.to_string(),
    )).await?))
}

async fn record_payment(
    State(state): State<AppState>,
    Extension(user): Extension<CurrentUser>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Json(input): Json<PaymentInput>,
) -> ApiResult<(StatusCode, Json<Payment>)> {
    let key = idempotency_key(&headers);
    Ok((
        StatusCode::CREATED,
        Json(crate::api::blocking(state.clinic.clone(), move |c| c.billing.record_payment(
            id,
            input,
            &user.user_id.to_string(),
            key.as_deref(),
        )).await?),
    ))
}

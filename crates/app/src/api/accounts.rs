use crate::api::ApiResult;
use crate::api::{idempotency_key, AppState};
use app_core::domain::accounts::*;
use app_core::domain::billing::InvoiceDetail;
use app_core::domain::users::CurrentUser;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::routing::get;
use axum::Extension;
use axum::{Json, Router};
use serde::Deserialize;
use uuid::Uuid;

#[derive(Debug, Deserialize)]
pub struct StatementQuery {
    pub from: Option<String>,
    pub to: Option<String>,
}

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/v1/accounts", get(list_accounts).post(create_account))
        .route(
            "/api/v1/accounts/{id}/payments/{payment_id}/void",
            axum::routing::post(void_account_payment),
        )
        .route(
            "/api/v1/accounts/{id}",
            get(get_account).put(update_account),
        )
        .route("/api/v1/accounts/{id}/summary", get(get_summary))
        .route("/api/v1/accounts/{id}/invoices", get(list_invoices))
        .route(
            "/api/v1/accounts/{id}/payments",
            axum::routing::post(record_payment),
        )
}

async fn list_accounts(
    State(state): State<AppState>,
    Extension(_user): Extension<CurrentUser>,
) -> ApiResult<Json<Vec<AccountSummary>>> {
    Ok(Json(crate::api::blocking(state.clinic.clone(), move |c| c.accounts.list_accounts()).await?))
}

async fn create_account(
    State(state): State<AppState>,
    Extension(user): Extension<CurrentUser>,
    headers: HeaderMap,
    Json(input): Json<BillingAccountInput>,
) -> ApiResult<(StatusCode, Json<BillingAccount>)> {
    let key = idempotency_key(&headers);
    Ok((
        StatusCode::CREATED,
        Json(crate::api::blocking(state.clinic.clone(), move |c| c.accounts.create_account(
            input,
            &user.user_id.to_string(),
            key.as_deref(),
        )).await?),
    ))
}

async fn get_account(
    State(state): State<AppState>,
    Extension(_user): Extension<CurrentUser>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<BillingAccount>> {
    Ok(Json(crate::api::blocking(state.clinic.clone(), move |c| c.accounts.get_account(id)).await?))
}

async fn update_account(
    State(state): State<AppState>,
    Extension(user): Extension<CurrentUser>,
    Path(id): Path<Uuid>,
    Json(input): Json<BillingAccountInput>,
) -> ApiResult<Json<BillingAccount>> {
    Ok(Json(crate::api::blocking(state.clinic.clone(), move |c| c.accounts.update_account(
        id,
        input,
        &user.user_id.to_string(),
    )).await?))
}

async fn get_summary(
    State(state): State<AppState>,
    Extension(_user): Extension<CurrentUser>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<AccountSummary>> {
    Ok(Json(crate::api::blocking(state.clinic.clone(), move |c| c.accounts.get_summary(id)).await?))
}

async fn list_invoices(
    State(state): State<AppState>,
    Extension(_user): Extension<CurrentUser>,
    Path(id): Path<Uuid>,
    Query(q): Query<StatementQuery>,
) -> ApiResult<Json<Vec<InvoiceDetail>>> {
    Ok(Json(crate::api::blocking(state.clinic.clone(), move |c| c.accounts.list_account_invoices(
        id,
        q.from.as_deref(),
        q.to.as_deref(),
    )).await?))
}

#[derive(serde::Deserialize)]
struct VoidInput {
    reason: String,
}

async fn void_account_payment(
    State(state): State<AppState>,
    Extension(user): Extension<CurrentUser>,
    Path((account_id, payment_id)): Path<(Uuid, Uuid)>,
    Json(input): Json<VoidInput>,
) -> ApiResult<Json<serde_json::Value>> {
    let actor = user.user_id.to_string();
    crate::api::blocking(state.clinic.clone(), move |c| {
        c.accounts.void_account_payment(account_id, payment_id, &input.reason, &actor)
    })
    .await?;
    Ok(Json(serde_json::json!({ "voided": true })))
}

async fn record_payment(
    State(state): State<AppState>,
    Extension(user): Extension<CurrentUser>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Json(input): Json<AccountPaymentInput>,
) -> ApiResult<(StatusCode, Json<AccountPaymentResult>)> {
    let key = idempotency_key(&headers);
    Ok((
        StatusCode::CREATED,
        Json(crate::api::blocking(state.clinic.clone(), move |c| c.accounts.record_account_payment(
            id,
            input,
            &user.user_id.to_string(),
            key.as_deref(),
        )).await?),
    ))
}

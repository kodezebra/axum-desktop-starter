//! Reference library API: dataset status/import, facility configuration
//! of standard entries, and change history.
//!
//! Reads are open to any signed-in user (the reference pickers depend on
//! them). Writes are role-scoped: administrators can manage every
//! category, the laboratory desk its laboratory vocabulary, pharmacy its
//! medicine vocabulary, and clinicians diagnoses and dose templates.

use crate::api::{join_err, ApiError, ApiResult, AppState};
use app_core::domain::reference::FacilityReferenceInput;
use app_core::domain::users::CurrentUser;
use app_core::references::{
    DatasetInfo, ImportHistory, REFERENCE_SCHEMA_VERSION, SUPPORTED_DATASET_FORMAT_VERSION,
};
use app_core::AppError;
use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Path, Query, State};
use axum::routing::{get, post, put};
use axum::{Extension, Json, Router};
use serde::Deserialize;

#[derive(Debug, Deserialize)]
pub struct FacilityQuery {
    pub kind: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct HistoryQuery {
    pub kind: Option<String>,
    pub id: Option<String>,
}

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/v1/references/datasets", get(list_datasets))
        .route(
            "/api/v1/references/import",
            post(import_dataset).layer(DefaultBodyLimit::max(128 * 1024 * 1024)),
        )
        .route("/api/v1/references/facility", get(list_facility))
        .route(
            "/api/v1/references/facility/{kind}/{id}",
            put(set_facility).delete(restore_facility),
        )
        .route("/api/v1/references/history", get(history))
}

async fn list_datasets(
    State(state): State<AppState>,
) -> ApiResult<impl axum::response::IntoResponse> {
    let references = state.services.references.clone();
    let (datasets, imports) = tokio::task::spawn_blocking(
        move || -> Result<(Vec<DatasetInfo>, Vec<ImportHistory>), AppError> {
            Ok((references.datasets()?, references.import_history(20)?))
        },
    )
    .await
    .map_err(join_err)??;
    Ok(Json(serde_json::json!({
        "schemaVersion": REFERENCE_SCHEMA_VERSION,
        "datasetFormatVersion": SUPPORTED_DATASET_FORMAT_VERSION,
        "datasets": datasets,
        "imports": imports,
    })))
}

async fn import_dataset(
    State(state): State<AppState>,
    Extension(user): Extension<CurrentUser>,
    body: Bytes,
) -> ApiResult<impl axum::response::IntoResponse> {
    super::require_admin(&user)?;
    if body.is_empty() {
        return Err(ApiError(AppError::validation("empty dataset file")));
    }
    let references = state.services.references.clone();
    let outcome = tokio::task::spawn_blocking(move || references.import_dataset_json(&body))
        .await
        .map_err(join_err)??;
    Ok(Json(outcome))
}

async fn list_facility(
    State(state): State<AppState>,
    Query(query): Query<FacilityQuery>,
) -> ApiResult<impl axum::response::IntoResponse> {
    let references = state.services.references.clone();
    let entries = tokio::task::spawn_blocking(move || {
        references.list_facility_entries(query.kind.as_deref())
    })
    .await
    .map_err(join_err)??;
    Ok(Json(entries))
}

async fn set_facility(
    State(state): State<AppState>,
    Extension(user): Extension<CurrentUser>,
    Path((kind, id)): Path<(String, String)>,
    Json(input): Json<FacilityReferenceInput>,
) -> ApiResult<impl axum::response::IntoResponse> {
    require_reference_write(&user, &kind)?;
    let references = state.services.references.clone();
    let actor = user.user_id.to_string();
    let entry = tokio::task::spawn_blocking(move || {
        references.set_facility_entry(&kind, &id, input, &actor)
    })
    .await
    .map_err(join_err)??;
    Ok(Json(entry))
}

async fn restore_facility(
    State(state): State<AppState>,
    Extension(user): Extension<CurrentUser>,
    Path((kind, id)): Path<(String, String)>,
) -> ApiResult<impl axum::response::IntoResponse> {
    require_reference_write(&user, &kind)?;
    let references = state.services.references.clone();
    let actor = user.user_id.to_string();
    let restored = tokio::task::spawn_blocking(move || {
        references.restore_facility_entry(&kind, &id, &actor)
    })
    .await
    .map_err(join_err)??;
    Ok(Json(serde_json::json!({ "restored": restored })))
}

async fn history(
    State(state): State<AppState>,
    Query(query): Query<HistoryQuery>,
) -> ApiResult<impl axum::response::IntoResponse> {
    let references = state.services.references.clone();
    let rows = tokio::task::spawn_blocking(move || {
        references.reference_history(query.kind.as_deref(), query.id.as_deref())
    })
    .await
    .map_err(join_err)??;
    Ok(Json(rows))
}

/// Category-scoped write permission (see the module comment).
fn require_reference_write(user: &CurrentUser, kind: &str) -> ApiResult<()> {
    let allowed = match user.role.as_str() {
        "ADMIN" => true,
        "LABORATORY" => matches!(kind, "lab_test" | "unit" | "term"),
        "PHARMACY" => matches!(kind, "medicine" | "unit" | "term"),
        "CLINICIAN" => matches!(kind, "diagnosis" | "dose_template"),
        _ => false,
    };
    if !allowed {
        return Err(ApiError(AppError::forbidden(format!(
            "your role cannot change {kind} references"
        ))));
    }
    Ok(())
}

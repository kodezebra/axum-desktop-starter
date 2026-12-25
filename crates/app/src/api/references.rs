//! Reference library API: dataset status/import, facility configuration
//! of standard entries, and change history.
//!
//! Reads are open to any signed-in user (the reference pickers depend on
//! them). Writes are role-scoped: administrators can manage every
//! category, the laboratory desk its laboratory vocabulary, pharmacy its
//! medicine vocabulary, and clinicians diagnoses and dose templates.

use crate::api::{join_err, ApiError, ApiResult, AppState};
use app_core::domain::reference::{
    FacilityReferenceInput, LabReferenceInterval, LabReferenceIntervalInput, ReferenceHit,
};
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
use uuid::Uuid;

#[derive(Debug, Deserialize)]
pub struct FacilityQuery {
    pub kind: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct HistoryQuery {
    pub kind: Option<String>,
    pub id: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct SearchQuery {
    pub q: Option<String>,
    pub kind: Option<String>,
    pub limit: Option<usize>,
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
        .route("/api/v1/references/search", get(search))
        .route("/api/v1/references/diagnoses", get(diagnoses))
        .route("/api/v1/references/labs", get(labs))
        .route("/api/v1/references/medicines", get(medicines))
        .route("/api/v1/references/units", get(units))
        .route(
            "/api/v1/references/labs/{id}/intervals",
            get(list_intervals).post(add_interval),
        )
        .route(
            "/api/v1/references/labs/{id}/intervals/{interval_id}",
            axum::routing::delete(remove_interval),
        )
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

// ---- unified search -------------------------------------------------

async fn search(
    State(state): State<AppState>,
    Query(query): Query<SearchQuery>,
) -> ApiResult<Json<Vec<ReferenceHit>>> {
    run_search(state, query.q, query.kind, query.limit).await
}

async fn diagnoses(
    State(state): State<AppState>,
    Query(query): Query<SearchQuery>,
) -> ApiResult<Json<Vec<ReferenceHit>>> {
    run_search(state, query.q, Some("diagnosis".into()), query.limit).await
}

async fn labs(
    State(state): State<AppState>,
    Query(query): Query<SearchQuery>,
) -> ApiResult<Json<Vec<ReferenceHit>>> {
    run_search(state, query.q, Some("lab_test".into()), query.limit).await
}

async fn medicines(
    State(state): State<AppState>,
    Query(query): Query<SearchQuery>,
) -> ApiResult<Json<Vec<ReferenceHit>>> {
    run_search(state, query.q, Some("medicine".into()), query.limit).await
}

async fn units(
    State(state): State<AppState>,
    Query(query): Query<SearchQuery>,
) -> ApiResult<Json<Vec<ReferenceHit>>> {
    run_search(state, query.q, Some("unit".into()), query.limit).await
}

async fn run_search(
    state: AppState,
    q: Option<String>,
    kind: Option<String>,
    limit: Option<usize>,
) -> ApiResult<Json<Vec<ReferenceHit>>> {
    let references = state.services.references.clone();
    let hits = tokio::task::spawn_blocking(move || {
        references.search(
            q.as_deref().unwrap_or(""),
            kind.as_deref(),
            limit.unwrap_or(30),
        )
    })
    .await
    .map_err(join_err)??;
    Ok(Json(hits))
}

// ---- facility laboratory intervals ----------------------------------

async fn list_intervals(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Vec<LabReferenceInterval>>> {
    let references = state.services.references.clone();
    let rows = tokio::task::spawn_blocking(move || references.list_lab_intervals(id))
        .await
        .map_err(join_err)??;
    Ok(Json(rows))
}

async fn add_interval(
    State(state): State<AppState>,
    Extension(user): Extension<CurrentUser>,
    Path(id): Path<Uuid>,
    Json(input): Json<LabReferenceIntervalInput>,
) -> ApiResult<Json<LabReferenceInterval>> {
    require_reference_write(&user, "lab_test")?;
    let references = state.services.references.clone();
    let actor = user.user_id.to_string();
    let interval =
        tokio::task::spawn_blocking(move || references.set_lab_interval(id, input, &actor))
            .await
            .map_err(join_err)??;
    Ok(Json(interval))
}

async fn remove_interval(
    State(state): State<AppState>,
    Extension(user): Extension<CurrentUser>,
    Path((_id, interval_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<serde_json::Value>> {
    require_reference_write(&user, "lab_test")?;
    let references = state.services.references.clone();
    let actor = user.user_id.to_string();
    let removed =
        tokio::task::spawn_blocking(move || references.deactivate_lab_interval(interval_id, &actor))
            .await
            .map_err(join_err)??;
    Ok(Json(serde_json::json!({ "removed": removed })))
}

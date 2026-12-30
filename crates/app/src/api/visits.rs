use crate::api::ApiError;
use crate::api::ApiResult;
use crate::api::AppState;
use app_core::domain::clinical::*;
use app_core::domain::diagnosis_catalog::{DiagnosisCatalogueEntry, DiagnosisCatalogueInput};
use app_core::domain::users::CurrentUser;
use app_core::AppError;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::get;
use axum::Extension;
use axum::{Json, Router};
use serde::Deserialize;
use uuid::Uuid;

#[derive(Debug, Deserialize)]
pub struct AppointmentsQuery {
    pub date: Option<String>,
    pub patient_id: Option<Uuid>,
}

#[derive(Debug, Deserialize)]
pub struct QueueQuery {
    pub date: Option<String>,
}

pub fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/api/v1/appointments",
            get(list_appointments).post(create_appointment),
        )
        .route(
            "/api/v1/appointments/{id}/cancel",
            axum::routing::post(cancel_appointment),
        )
        .route(
            "/api/v1/appointments/{id}/check-in",
            axum::routing::post(check_in),
        )
        .route("/api/v1/queue", get(list_queue).post(create_queue))
        .route(
            "/api/v1/queue/{id}/triage-vitals",
            get(get_triage_vitals).post(record_triage_vitals),
        )
        .route("/api/v1/queue/{id}", axum::routing::patch(update_queue))
        .route("/api/v1/queue/{id}/call", axum::routing::post(call_queue))
        .route("/api/v1/queue/{id}/start", axum::routing::post(start_queue))
        .route(
            "/api/v1/queue/{id}/cancel",
            axum::routing::post(cancel_queue),
        )
        .route(
            "/api/v1/queue/{id}/no-show",
            axum::routing::post(no_show_queue),
        )
        .route(
            "/api/v1/patients/{id}/encounters",
            get(list_patient_encounters),
        )
        .route("/api/v1/encounters/{id}", get(get_encounter))
        .route("/api/v1/encounters/{id}/detail", get(get_detail))
        .route(
            "/api/v1/encounters/{id}/vitals",
            axum::routing::post(add_vitals),
        )
        .route(
            "/api/v1/encounters/{id}/notes",
            axum::routing::post(create_note),
        )
        .route(
            "/api/v1/encounters/{id}/diagnoses",
            axum::routing::post(add_diagnosis),
        )
        .route(
            "/api/v1/encounters/{id}/diagnoses/{diagnosis_id}",
            axum::routing::delete(remove_diagnosis),
        )
        .route(
            "/api/v1/diagnoses/catalogue",
            get(list_diagnosis_catalogue).post(create_diagnosis_catalogue),
        )
        .route(
            "/api/v1/encounters/{id}/close",
            axum::routing::post(close_encounter),
        )
        .route(
            "/api/v1/clinical-notes/{id}",
            axum::routing::put(update_note),
        )
        .route(
            "/api/v1/clinical-notes/{id}/sign",
            axum::routing::post(sign_note),
        )
        .route(
            "/api/v1/note-phrases",
            get(list_note_phrases).post(create_note_phrase),
        )
        .route("/api/v1/note-phrases/{id}", axum::routing::delete(delete_note_phrase))
        .route(
            "/api/v1/settings/vitals-defaults",
            get(get_vitals_defaults).put(set_vitals_defaults),
        )
        .route("/api/v1/dashboard", get(dashboard))
}

async fn create_appointment(
    State(state): State<AppState>,
    Extension(user): Extension<CurrentUser>,
    Json(input): Json<AppointmentInput>,
) -> ApiResult<(StatusCode, Json<Appointment>)> {
    Ok((
        StatusCode::CREATED,
        Json(
            crate::api::blocking(state.clinic.clone(), move |c| c.visits.create_appointment(input, &user.user_id.to_string())).await?,
        ),
    ))
}

async fn list_appointments(
    State(state): State<AppState>,
    Extension(_user): Extension<CurrentUser>,
    Query(q): Query<AppointmentsQuery>,
) -> ApiResult<Json<Vec<AppointmentView>>> {
    Ok(Json(
        crate::api::blocking(state.clinic.clone(), move |c| c.visits.list_appointments(q.date.as_deref(), q.patient_id)).await?,
    ))
}

async fn cancel_appointment(
    State(state): State<AppState>,
    Extension(user): Extension<CurrentUser>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Appointment>> {
    Ok(Json(
        crate::api::blocking(state.clinic.clone(), move |c| c.visits.cancel_appointment(id, &user.user_id.to_string())).await?,
    ))
}

async fn check_in(
    State(state): State<AppState>,
    Extension(user): Extension<CurrentUser>,
    Path(id): Path<Uuid>,
) -> ApiResult<(StatusCode, Json<QueueEntry>)> {
    Ok((
        StatusCode::CREATED,
        Json(
            crate::api::blocking(state.clinic.clone(), move |c| c.visits.check_in_appointment(id, &user.user_id.to_string())).await?,
        ),
    ))
}

async fn create_queue(
    State(state): State<AppState>,
    Extension(user): Extension<CurrentUser>,
    Json(input): Json<QueueInput>,
) -> ApiResult<(StatusCode, Json<QueueEntry>)> {
    Ok((
        StatusCode::CREATED,
        Json(
            crate::api::blocking(state.clinic.clone(), move |c| c.visits.create_queue_entry(input, &user.user_id.to_string())).await?,
        ),
    ))
}

async fn list_queue(
    State(state): State<AppState>,
    Extension(_user): Extension<CurrentUser>,
    Query(q): Query<QueueQuery>,
) -> ApiResult<Json<Vec<QueueEntryView>>> {
    Ok(Json(crate::api::blocking(state.clinic.clone(), move |c| c.visits.list_queue(q.date.as_deref())).await?))
}

/// Latest triage vitals recorded for the queue entry (read-only).
async fn get_triage_vitals(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Option<TriageVitals>>> {
    Ok(Json(
        crate::api::blocking(state.clinic.clone(), move |c| c.visits.latest_triage_vitals(id)).await?,
    ))
}

/// Triage vitals against the queue entry (reception/nurse station).
/// Gated by the queue area, so Reception and Nurse can record them;
/// the clinician adopts them when starting the encounter, and saves
/// after Start append to the open encounter until it is closed.
async fn record_triage_vitals(
    State(state): State<AppState>,
    Extension(user): Extension<CurrentUser>,
    Path(id): Path<Uuid>,
    Json(input): Json<TriageVitalsInput>,
) -> ApiResult<(StatusCode, Json<TriageVitals>)> {
    Ok((
        StatusCode::CREATED,
        Json(
            crate::api::blocking(state.clinic.clone(), move |c| c.visits.record_triage_vitals(id, input, &user.user_id.to_string())).await?,
        ),
    ))
}

#[derive(serde::Deserialize)]
struct UpdateQueueInput {
    #[serde(default)]
    priority: Option<String>,
    #[serde(default)]
    department: Option<String>,
}

async fn update_queue(
    State(state): State<AppState>,
    Extension(user): Extension<CurrentUser>,
    Path(id): Path<Uuid>,
    Json(input): Json<UpdateQueueInput>,
) -> ApiResult<Json<QueueEntry>> {
    Ok(Json(
        crate::api::blocking(state.clinic.clone(), move |c| {
            c.visits.update_queue_entry(
                id,
                input.priority,
                input.department,
                &user.user_id.to_string(),
            )
        })
        .await?,
    ))
}

async fn call_queue(
    State(state): State<AppState>,
    Extension(user): Extension<CurrentUser>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<QueueEntry>> {
    Ok(Json(
        crate::api::blocking(state.clinic.clone(), move |c| c.visits.call_queue(id, &user.user_id.to_string())).await?,
    ))
}

async fn start_queue(
    State(state): State<AppState>,
    Extension(user): Extension<CurrentUser>,
    Path(id): Path<Uuid>,
) -> ApiResult<(StatusCode, Json<Encounter>)> {
    Ok((
        StatusCode::CREATED,
        Json(
            crate::api::blocking(state.clinic.clone(), move |c| c.visits.start_queue(id, &user.user_id.to_string())).await?,
        ),
    ))
}

async fn cancel_queue(
    State(state): State<AppState>,
    Extension(user): Extension<CurrentUser>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<QueueEntry>> {
    Ok(Json(crate::api::blocking(state.clinic.clone(), move |c| c.visits.end_queue(
        id,
        QUEUE_CANCELLED,
        &user.user_id.to_string(),
    )).await?))
}

async fn no_show_queue(
    State(state): State<AppState>,
    Extension(user): Extension<CurrentUser>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<QueueEntry>> {
    Ok(Json(crate::api::blocking(state.clinic.clone(), move |c| c.visits.end_queue(
        id,
        QUEUE_NO_SHOW,
        &user.user_id.to_string(),
    )).await?))
}

async fn list_patient_encounters(
    State(state): State<AppState>,
    Extension(_user): Extension<CurrentUser>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Vec<Encounter>>> {
    Ok(Json(crate::api::blocking(state.clinic.clone(), move |c| c.clinical.list_encounters(id)).await?))
}

async fn get_encounter(
    State(state): State<AppState>,
    Extension(_user): Extension<CurrentUser>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Encounter>> {
    Ok(Json(crate::api::blocking(state.clinic.clone(), move |c| c.clinical.get_encounter(id)).await?))
}

async fn get_detail(
    State(state): State<AppState>,
    Extension(_user): Extension<CurrentUser>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<EncounterDetail>> {
    Ok(Json(crate::api::blocking(state.clinic.clone(), move |c| c.clinical.detail(id)).await?))
}

async fn add_vitals(
    State(state): State<AppState>,
    Extension(user): Extension<CurrentUser>,
    Path(id): Path<Uuid>,
    Json(input): Json<VitalsInput>,
) -> ApiResult<(StatusCode, Json<Vitals>)> {
    Ok((
        StatusCode::CREATED,
        Json(
            crate::api::blocking(state.clinic.clone(), move |c| c.clinical.add_vitals(id, input, &user.user_id.to_string())).await?,
        ),
    ))
}

async fn create_note(
    State(state): State<AppState>,
    Extension(user): Extension<CurrentUser>,
    Path(id): Path<Uuid>,
    Json(input): Json<ClinicalNoteInput>,
) -> ApiResult<(StatusCode, Json<ClinicalNote>)> {
    Ok((
        StatusCode::CREATED,
        Json(
            crate::api::blocking(state.clinic.clone(), move |c| c.clinical.create_note(id, input, &user.user_id.to_string())).await?,
        ),
    ))
}

async fn update_note(
    State(state): State<AppState>,
    Extension(user): Extension<CurrentUser>,
    Path(id): Path<Uuid>,
    Json(input): Json<ClinicalNoteInput>,
) -> ApiResult<Json<ClinicalNote>> {
    Ok(Json(crate::api::blocking(state.clinic.clone(), move |c| c.clinical.update_note(
        id,
        input,
        &user.user_id.to_string(),
    )).await?))
}

async fn list_note_phrases(
    State(state): State<AppState>,
    Extension(user): Extension<CurrentUser>,
) -> ApiResult<Json<Vec<NotePhrase>>> {
    let uid = user.user_id.to_string();
    Ok(Json(
        crate::api::blocking(state.clinic.clone(), move |c| c.clinical.list_note_phrases(&uid)).await?,
    ))
}

async fn create_note_phrase(
    State(state): State<AppState>,
    Extension(user): Extension<CurrentUser>,
    Json(input): Json<NotePhraseInput>,
) -> ApiResult<(StatusCode, Json<NotePhrase>)> {
    let uid = user.user_id.to_string();
    Ok((
        StatusCode::CREATED,
        Json(
            crate::api::blocking(state.clinic.clone(), move |c| {
                c.clinical.save_note_phrase(&uid, input)
            })
            .await?,
        ),
    ))
}

async fn delete_note_phrase(
    State(state): State<AppState>,
    Extension(user): Extension<CurrentUser>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<serde_json::Value>> {
    let uid = user.user_id.to_string();
    crate::api::blocking(state.clinic.clone(), move |c| c.clinical.delete_note_phrase(&uid, id)).await?;
    Ok(Json(serde_json::json!({ "deleted": true })))
}

async fn remove_diagnosis(
    State(state): State<AppState>,
    Extension(user): Extension<CurrentUser>,
    Path((id, diagnosis_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<serde_json::Value>> {
    let uid = user.user_id.to_string();
    crate::api::blocking(state.clinic.clone(), move |c| {
        c.clinical.remove_diagnosis(id, diagnosis_id, &uid)
    })
    .await?;
    Ok(Json(serde_json::json!({ "deleted": true })))
}

async fn sign_note(
    State(state): State<AppState>,
    Extension(user): Extension<CurrentUser>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<ClinicalNote>> {
    Ok(Json(
        crate::api::blocking(state.clinic.clone(), move |c| c.clinical.sign_note(id, &user.user_id.to_string())).await?,
    ))
}

/// Vitals reference ranges for entry flags. Readable by any
/// signed-in role (triage/consultation use them); writes admin-only.
async fn get_vitals_defaults(
    State(state): State<AppState>,
    Extension(_user): Extension<CurrentUser>,
) -> ApiResult<Json<VitalsDefaults>> {
    Ok(Json(
        crate::api::blocking(state.clinic.clone(), move |c| c.clinical.vitals_defaults()).await?,
    ))
}

async fn set_vitals_defaults(
    State(state): State<AppState>,
    Extension(user): Extension<CurrentUser>,
    Json(input): Json<VitalsDefaults>,
) -> ApiResult<Json<VitalsDefaults>> {
    crate::api::require_admin(&user)?;
    let uid = user.user_id.to_string();
    Ok(Json(
        crate::api::blocking(state.clinic.clone(), move |c| {
            c.clinical.set_vitals_defaults(&input, &uid)
        })
        .await?,
    ))
}

async fn add_diagnosis(
    State(state): State<AppState>,
    Extension(user): Extension<CurrentUser>,
    Path(id): Path<Uuid>,
    Json(input): Json<DiagnosisInput>,
) -> ApiResult<(StatusCode, Json<Diagnosis>)> {
    if input.save_to_catalogue && !matches!(user.role.as_str(), "CLINICIAN" | "ADMIN") {
        return Err(ApiError(AppError::forbidden(
            "only clinicians and administrators can add diagnoses to the catalogue",
        )));
    }
    Ok((
        StatusCode::CREATED,
        Json(
            crate::api::blocking(state.clinic.clone(), move |c| c.clinical.add_diagnosis(id, input, &user.user_id.to_string())).await?,
        ),
    ))
}

#[derive(Debug, Deserialize)]
pub struct DiagnosisCatalogueQuery {
    pub q: Option<String>,
    pub category: Option<String>,
    pub limit: Option<usize>,
}

async fn list_diagnosis_catalogue(
    State(state): State<AppState>,
    Extension(_user): Extension<CurrentUser>,
    Query(q): Query<DiagnosisCatalogueQuery>,
) -> ApiResult<Json<Vec<DiagnosisCatalogueEntry>>> {
    Ok(Json(crate::api::blocking(state.clinic.clone(), move |c| c.clinical.search_diagnosis_catalogue(
        q.q.as_deref().unwrap_or(""),
        q.category.as_deref(),
        q.limit.unwrap_or(2000),
    )).await?))
}

async fn create_diagnosis_catalogue(
    State(state): State<AppState>,
    Extension(user): Extension<CurrentUser>,
    Json(input): Json<DiagnosisCatalogueInput>,
) -> ApiResult<(StatusCode, Json<DiagnosisCatalogueEntry>)> {
    if !matches!(user.role.as_str(), "CLINICIAN" | "ADMIN") {
        return Err(ApiError(AppError::forbidden(
            "only clinicians and administrators can add diagnoses to the catalogue",
        )));
    }
    Ok((
        StatusCode::CREATED,
        Json(
            crate::api::blocking(state.clinic.clone(), move |c| c.clinical.create_diagnosis_catalogue(input, &user.user_id.to_string())).await?,
        ),
    ))
}

async fn close_encounter(
    State(state): State<AppState>,
    Extension(user): Extension<CurrentUser>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Encounter>> {
    Ok(Json(
        crate::api::blocking(state.clinic.clone(), move |c| c.clinical.close_encounter(id, &user.user_id.to_string())).await?,
    ))
}

async fn dashboard(
    State(state): State<AppState>,
    Extension(_user): Extension<CurrentUser>,
) -> ApiResult<Json<DashboardSummary>> {
    Ok(Json(crate::api::blocking(state.clinic.clone(), move |c| c.clinical.dashboard()).await?))
}

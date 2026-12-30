use crate::db::support::parse_time;
use crate::domain::clinical::{ClinicalNote, Diagnosis, Encounter, TriageVitals, Vitals};
use crate::error::{AppError, Result};
use rusqlite::{params, Connection, OptionalExtension};
use uuid::Uuid;

const ENCOUNTER_COLUMNS: &str =
    "id, patient_id, encounter_number, encounter_type, status, clinician_id, \
     started_at, closed_at, created_at";
const VITALS_COLUMNS: &str = "id, encounter_id, recorded_by, temperature, \
    blood_pressure_systolic, blood_pressure_diastolic, pulse, respiratory_rate, spo2, \
    weight, height, blood_glucose, pain_score, recorded_at";
const TRIAGE_COLUMNS: &str = "id, queue_id, encounter_id, chief_complaint, recorded_by, \
    temperature, blood_pressure_systolic, blood_pressure_diastolic, pulse, \
    respiratory_rate, spo2, weight, height, blood_glucose, pain_score, recorded_at";
const NOTE_COLUMNS: &str = "id, encounter_id, author_id, subjective, objective, assessment, \
    plan, status, created_at, updated_at, signed_at, chief_complaint, hpi, ros, exam_general, \
    exam_local";
const DIAGNOSIS_COLUMNS: &str =
    "id, encounter_id, icd10_code, description, diagnosis_type, created_by, created_at, catalogue_id";

fn parse_uuid(text: String) -> Uuid {
    Uuid::parse_str(&text).unwrap_or_default()
}
fn row_to_encounter(row: &rusqlite::Row<'_>) -> rusqlite::Result<Encounter> {
    Ok(Encounter {
        id: parse_uuid(row.get(0)?),
        patient_id: parse_uuid(row.get(1)?),
        encounter_number: row.get(2)?,
        encounter_type: row.get(3)?,
        status: row.get(4)?,
        clinician_id: row.get(5)?,
        started_at: parse_time(row.get(6)?),
        closed_at: row.get::<_, Option<String>>(7)?.map(parse_time),
        created_at: parse_time(row.get(8)?),
    })
}

fn row_to_vitals(row: &rusqlite::Row<'_>) -> rusqlite::Result<Vitals> {
    Ok(Vitals {
        id: parse_uuid(row.get(0)?),
        encounter_id: parse_uuid(row.get(1)?),
        recorded_by: row.get(2)?,
        temperature: row.get(3)?,
        blood_pressure_systolic: row.get(4)?,
        blood_pressure_diastolic: row.get(5)?,
        pulse: row.get(6)?,
        respiratory_rate: row.get(7)?,
        spo2: row.get(8)?,
        weight: row.get(9)?,
        height: row.get(10)?,
        blood_glucose: row.get(11)?,
        pain_score: row.get(12)?,
        recorded_at: parse_time(row.get(13)?),
    })
}

fn row_to_triage_vitals(row: &rusqlite::Row<'_>) -> rusqlite::Result<TriageVitals> {
    Ok(TriageVitals {
        id: parse_uuid(row.get(0)?),
        queue_id: parse_uuid(row.get(1)?),
        encounter_id: row
            .get::<_, Option<String>>(2)?
            .and_then(|s| Uuid::parse_str(&s).ok()),
        chief_complaint: row.get(3)?,
        recorded_by: row.get(4)?,
        temperature: row.get(5)?,
        blood_pressure_systolic: row.get(6)?,
        blood_pressure_diastolic: row.get(7)?,
        pulse: row.get(8)?,
        respiratory_rate: row.get(9)?,
        spo2: row.get(10)?,
        weight: row.get(11)?,
        height: row.get(12)?,
        blood_glucose: row.get(13)?,
        pain_score: row.get(14)?,
        recorded_at: parse_time(row.get(15)?),
    })
}

fn row_to_note(row: &rusqlite::Row<'_>) -> rusqlite::Result<ClinicalNote> {
    Ok(ClinicalNote {
        id: parse_uuid(row.get(0)?),
        encounter_id: parse_uuid(row.get(1)?),
        author_id: row.get(2)?,
        subjective: row.get(3)?,
        objective: row.get(4)?,
        assessment: row.get(5)?,
        plan: row.get(6)?,
        status: row.get(7)?,
        created_at: parse_time(row.get(8)?),
        updated_at: parse_time(row.get(9)?),
        signed_at: row.get::<_, Option<String>>(10)?.map(parse_time),
        chief_complaint: row.get::<_, Option<String>>(11)?.unwrap_or_default(),
        hpi: row.get::<_, Option<String>>(12)?.unwrap_or_default(),
        ros: row.get::<_, Option<String>>(13)?.unwrap_or_default(),
        exam_general: row.get::<_, Option<String>>(14)?.unwrap_or_default(),
        exam_local: row.get::<_, Option<String>>(15)?.unwrap_or_default(),
    })
}

fn row_to_diagnosis(row: &rusqlite::Row<'_>) -> rusqlite::Result<Diagnosis> {
    Ok(Diagnosis {
        id: parse_uuid(row.get(0)?),
        encounter_id: parse_uuid(row.get(1)?),
        // Legacy NOT NULL column: '' means "no code known".
        icd10_code: {
            let code = row.get::<_, String>(2)?;
            if code.trim().is_empty() {
                None
            } else {
                Some(code)
            }
        },
        description: row.get(3)?,
        diagnosis_type: row.get(4)?,
        catalogue_id: row
            .get::<_, Option<String>>(7)?
            .and_then(|s| Uuid::parse_str(&s).ok()),
        created_by: row.get(5)?,
        created_at: parse_time(row.get(6)?),
    })
}

pub fn insert_encounter(conn: &Connection, encounter: &Encounter) -> Result<()> {
    conn.execute(
        &format!("INSERT INTO encounters ({ENCOUNTER_COLUMNS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)"),
        params![
            encounter.id.to_string(),
            encounter.patient_id.to_string(),
            encounter.encounter_number,
            encounter.encounter_type,
            encounter.status,
            encounter.clinician_id,
            encounter.started_at.to_rfc3339(),
            encounter.closed_at.map(|t| t.to_rfc3339()),
            encounter.created_at.to_rfc3339()
        ],
    )?;
    Ok(())
}

pub fn get_encounter(conn: &Connection, id: Uuid) -> Result<Option<Encounter>> {
    Ok(conn
        .query_row(
            &format!("SELECT {ENCOUNTER_COLUMNS} FROM encounters WHERE id = ?1"),
            params![id.to_string()],
            row_to_encounter,
        )
        .optional()?)
}

pub fn require_encounter(conn: &Connection, id: Uuid) -> Result<Encounter> {
    get_encounter(conn, id)?.ok_or_else(|| AppError::not_found("encounter not found"))
}

pub fn list_encounters_for_patient(conn: &Connection, patient_id: Uuid) -> Result<Vec<Encounter>> {
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT {ENCOUNTER_COLUMNS} FROM encounters WHERE patient_id = ?1 \
             ORDER BY started_at DESC"
    ))?;
    let rows = stmt.query_map(params![patient_id.to_string()], row_to_encounter)?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

pub fn close_encounter(
    conn: &Connection,
    id: Uuid,
    clinician_id: &str,
    closed_at: &str,
) -> Result<()> {
    conn.execute(
        "UPDATE encounters SET status = 'CLOSED', closed_at = ?3, \
         clinician_id = coalesce(?2, clinician_id) WHERE id = ?1",
        params![id.to_string(), clinician_id, closed_at],
    )?;
    Ok(())
}

pub fn insert_vitals(conn: &Connection, vitals: &Vitals) -> Result<()> {
    conn.execute(
        &format!("INSERT INTO vitals ({VITALS_COLUMNS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)"),
        params![
            vitals.id.to_string(),
            vitals.encounter_id.to_string(),
            vitals.recorded_by,
            vitals.temperature,
            vitals.blood_pressure_systolic,
            vitals.blood_pressure_diastolic,
            vitals.pulse,
            vitals.respiratory_rate,
            vitals.spo2,
            vitals.weight,
            vitals.height,
            vitals.blood_glucose,
            vitals.pain_score,
            vitals.recorded_at.to_rfc3339()
        ],
    )?;
    Ok(())
}

pub fn list_vitals(conn: &Connection, encounter_id: Uuid) -> Result<Vec<Vitals>> {
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT {VITALS_COLUMNS} FROM vitals WHERE encounter_id = ?1 ORDER BY recorded_at"
    ))?;
    let rows = stmt.query_map(params![encounter_id.to_string()], row_to_vitals)?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

pub fn insert_triage_vitals(conn: &Connection, v: &TriageVitals) -> Result<()> {
    conn.execute(
        &format!("INSERT INTO triage_vitals ({TRIAGE_COLUMNS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)"),
        params![
            v.id.to_string(),
            v.queue_id.to_string(),
            v.encounter_id.map(|u| u.to_string()),
            v.chief_complaint,
            v.recorded_by,
            v.temperature,
            v.blood_pressure_systolic,
            v.blood_pressure_diastolic,
            v.pulse,
            v.respiratory_rate,
            v.spo2,
            v.weight,
            v.height,
            v.blood_glucose,
            v.pain_score,
            v.recorded_at.to_rfc3339()
        ],
    )?;
    Ok(())
}

pub fn update_triage_vitals(conn: &Connection, v: &TriageVitals) -> Result<()> {
    conn.execute(
        "UPDATE triage_vitals
         SET chief_complaint = ?2,
             recorded_by = ?3,
             temperature = ?4,
             blood_pressure_systolic = ?5,
             blood_pressure_diastolic = ?6,
             pulse = ?7,
             respiratory_rate = ?8,
             spo2 = ?9,
             weight = ?10,
             height = ?11,
             blood_glucose = ?12,
             pain_score = ?13,
             recorded_at = ?14
         WHERE id = ?1 AND encounter_id IS NULL",
        params![
            v.id.to_string(),
            v.chief_complaint,
            v.recorded_by,
            v.temperature,
            v.blood_pressure_systolic,
            v.blood_pressure_diastolic,
            v.pulse,
            v.respiratory_rate,
            v.spo2,
            v.weight,
            v.height,
            v.blood_glucose,
            v.pain_score,
            v.recorded_at.to_rfc3339()
        ],
    )?;
    Ok(())
}

pub fn list_triage_vitals(conn: &Connection, queue_id: Uuid) -> Result<Vec<TriageVitals>> {
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT {TRIAGE_COLUMNS} FROM triage_vitals WHERE queue_id = ?1 ORDER BY recorded_at"
    ))?;
    let rows = stmt.query_map(params![queue_id.to_string()], row_to_triage_vitals)?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

/// Stamp triage rows as transferred to an encounter (the breadcrumb
/// that stops a row ever being copied into `vitals` twice).
pub fn mark_triage_transferred(conn: &Connection, queue_id: Uuid, encounter_id: Uuid) -> Result<()> {
    conn.execute(
        "UPDATE triage_vitals SET encounter_id = ?2 WHERE queue_id = ?1 AND encounter_id IS NULL",
        params![queue_id.to_string(), encounter_id.to_string()],
    )?;
    Ok(())
}

/// Latest non-empty triage chief complaint for the queue entry that
/// belongs to this encounter, if the visit was triaged.
pub fn latest_triage_complaint(conn: &Connection, encounter_id: Uuid) -> Result<Option<String>> {
    Ok(conn
        .query_row(
            "SELECT tv.chief_complaint FROM triage_vitals tv \
             JOIN queue_entries q ON q.id = tv.queue_id \
             WHERE q.encounter_id = ?1 AND tv.chief_complaint IS NOT NULL \
               AND trim(tv.chief_complaint) <> '' \
             ORDER BY tv.recorded_at DESC LIMIT 1",
            params![encounter_id.to_string()],
            |row| row.get::<_, String>(0),
        )
        .optional()?)
}

pub fn insert_note(conn: &Connection, note: &ClinicalNote) -> Result<()> {
    conn.execute(
        &format!("INSERT INTO clinical_notes ({NOTE_COLUMNS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)"),
        params![
            note.id.to_string(),
            note.encounter_id.to_string(),
            note.author_id,
            note.subjective,
            note.objective,
            note.assessment,
            note.plan,
            note.status,
            note.created_at.to_rfc3339(),
            note.updated_at.to_rfc3339(),
            note.signed_at.map(|t| t.to_rfc3339()),
            note.chief_complaint,
            note.hpi,
            note.ros,
            note.exam_general,
            note.exam_local
        ],
    )?;
    Ok(())
}

pub fn get_note(conn: &Connection, id: Uuid) -> Result<Option<ClinicalNote>> {
    Ok(conn
        .query_row(
            &format!("SELECT {NOTE_COLUMNS} FROM clinical_notes WHERE id = ?1"),
            params![id.to_string()],
            row_to_note,
        )
        .optional()?)
}

pub fn require_note(conn: &Connection, id: Uuid) -> Result<ClinicalNote> {
    get_note(conn, id)?.ok_or_else(|| AppError::not_found("clinical note not found"))
}

pub fn list_notes(conn: &Connection, encounter_id: Uuid) -> Result<Vec<ClinicalNote>> {
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT {NOTE_COLUMNS} FROM clinical_notes WHERE encounter_id = ?1 ORDER BY created_at"
    ))?;
    let rows = stmt.query_map(params![encounter_id.to_string()], row_to_note)?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

pub fn update_note(conn: &Connection, note: &ClinicalNote) -> Result<()> {
    conn.execute(
        "UPDATE clinical_notes SET subjective = ?2, objective = ?3, assessment = ?4, \
         plan = ?5, updated_at = ?6, chief_complaint = ?7, hpi = ?8, ros = ?9, \
         exam_general = ?10, exam_local = ?11 WHERE id = ?1 AND status = 'DRAFT'",
        params![
            note.id.to_string(),
            note.subjective,
            note.objective,
            note.assessment,
            note.plan,
            note.updated_at.to_rfc3339(),
            note.chief_complaint,
            note.hpi,
            note.ros,
            note.exam_general,
            note.exam_local
        ],
    )?;
    Ok(())
}

pub fn sign_note(conn: &Connection, id: Uuid, signed_at: &str) -> Result<()> {
    conn.execute(
        "UPDATE clinical_notes SET status = 'SIGNED', signed_at = ?2, updated_at = ?2 \
         WHERE id = ?1 AND status = 'DRAFT'",
        params![id.to_string(), signed_at],
    )?;
    Ok(())
}

pub fn has_signed_note(conn: &Connection, encounter_id: Uuid) -> Result<bool> {
    let count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM clinical_notes WHERE encounter_id = ?1 AND status = 'SIGNED'",
        params![encounter_id.to_string()],
        |row| row.get(0),
    )?;
    Ok(count > 0)
}

pub fn insert_diagnosis(conn: &Connection, diagnosis: &Diagnosis) -> Result<()> {
    conn.execute(
        &format!(
            "INSERT INTO diagnoses ({DIAGNOSIS_COLUMNS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)"
        ),
        params![
            diagnosis.id.to_string(),
            diagnosis.encounter_id.to_string(),
            diagnosis.icd10_code.as_deref().unwrap_or(""),
            diagnosis.description,
            diagnosis.diagnosis_type,
            diagnosis.created_by,
            diagnosis.created_at.to_rfc3339(),
            diagnosis.catalogue_id.map(|id| id.to_string()),
        ],
    )?;
    Ok(())
}

pub fn list_diagnoses(conn: &Connection, encounter_id: Uuid) -> Result<Vec<Diagnosis>> {
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT {DIAGNOSIS_COLUMNS} FROM diagnoses WHERE encounter_id = ?1 ORDER BY created_at"
    ))?;
    let rows = stmt.query_map(params![encounter_id.to_string()], row_to_diagnosis)?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

pub fn find_diagnosis_by_id(conn: &Connection, diagnosis_id: Uuid) -> Result<Option<Diagnosis>> {
    Ok(conn
        .query_row(
            &format!("SELECT {DIAGNOSIS_COLUMNS} FROM diagnoses WHERE id = ?1"),
            params![diagnosis_id.to_string()],
            row_to_diagnosis,
        )
        .optional()?)
}

pub fn delete_diagnosis(conn: &Connection, diagnosis_id: Uuid) -> Result<bool> {
    let n = conn.execute(
        "DELETE FROM diagnoses WHERE id = ?1",
        params![diagnosis_id.to_string()],
    )?;
    Ok(n > 0)
}

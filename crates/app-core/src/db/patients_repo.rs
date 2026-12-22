use crate::db::support::{like_pattern, parse_time};
use crate::domain::patients::Patient;
use crate::error::{AppError, Result};
use rusqlite::{params, Connection, OptionalExtension};
use uuid::Uuid;

const COLUMNS: &str = "id, patient_number, first_name, middle_name, last_name, sex, \
    date_of_birth, phone, address, next_of_kin, next_of_kin_phone, allergies, \
    blood_group, chronic_conditions, created_at, updated_at, billing_account_id, archived_at, \
    dob_estimated";

fn row_to_patient(row: &rusqlite::Row<'_>) -> rusqlite::Result<Patient> {
    Ok(Patient {
        id: Uuid::parse_str(&row.get::<_, String>(0)?).unwrap_or_default(),
        patient_number: row.get(1)?,
        first_name: row.get(2)?,
        middle_name: row.get(3)?,
        last_name: row.get(4)?,
        sex: row.get(5)?,
        date_of_birth: row.get(6)?,
        phone: row.get(7)?,
        address: row.get(8)?,
        next_of_kin: row.get(9)?,
        next_of_kin_phone: row.get(10)?,
        allergies: row.get(11)?,
        blood_group: row.get(12)?,
        chronic_conditions: row.get(13)?,
        created_at: parse_time(row.get(14)?),
        updated_at: parse_time(row.get(15)?),
        billing_account_id: row
            .get::<_, Option<String>>(16)?
            .and_then(|s| Uuid::parse_str(&s).ok()),
        archived_at: row.get::<_, Option<String>>(17)?.map(parse_time),
        dob_estimated: row.get::<_, i64>(18)? != 0,
    })
}

pub fn insert(conn: &Connection, patient: &Patient) -> Result<()> {
    conn.execute(
        &format!("INSERT INTO patients ({COLUMNS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19)"),
        params![
            patient.id.to_string(),
            patient.patient_number,
            patient.first_name,
            patient.middle_name,
            patient.last_name,
            patient.sex,
            patient.date_of_birth,
            patient.phone,
            patient.address,
            patient.next_of_kin,
            patient.next_of_kin_phone,
            patient.allergies,
            patient.blood_group,
            patient.chronic_conditions,
            patient.created_at.to_rfc3339(),
            patient.updated_at.to_rfc3339(),
            patient.billing_account_id.map(|u| u.to_string()),
            patient.archived_at.map(|t| t.to_rfc3339()),
            i64::from(patient.dob_estimated),
        ],
    )?;
    Ok(())
}

pub fn get(conn: &Connection, id: Uuid) -> Result<Option<Patient>> {
    let patient = conn
        .query_row(
            &format!("SELECT {COLUMNS} FROM patients WHERE id = ?1"),
            params![id.to_string()],
            row_to_patient,
        )
        .optional()?;
    Ok(patient)
}

pub fn require(conn: &Connection, id: Uuid) -> Result<Patient> {
    get(conn, id)?.ok_or_else(|| AppError::not_found("patient not found"))
}

/// Build an FTS5 MATCH expression from free text: every
/// alphanumeric run becomes a quoted prefix term, ANDed together
/// (so "John Smith" and "Smith John" both match, and patient
/// numbers like PT-000124 split into pt + 000124). Quoting shields
/// FTS operators typed by users. None when there is nothing
/// searchable (caller falls back to LIKE).
fn fts_query(query: &str) -> Option<String> {
    let mut terms: Vec<String> = Vec::new();
    let mut cur = String::new();
    for ch in query.chars() {
        if ch.is_alphanumeric() {
            cur.push(ch);
        } else if !cur.is_empty() {
            terms.push(format!("\"{cur}\"*"));
            cur.clear();
        }
    }
    if !cur.is_empty() {
        terms.push(format!("\"{cur}\"*"));
    }
    if terms.is_empty() {
        None
    } else {
        Some(terms.join(" AND "))
    }
}

/// Fast lookup by number, name (either order), or phone via the
/// FTS5 index (patients_fts, kept in sync by triggers). Archived
/// patients are hidden unless `include_archived` is set (admin views).
pub fn list(conn: &Connection, search: Option<&str>, include_archived: bool) -> Result<Vec<Patient>> {
    let (sql, bind): (String, Vec<String>) = match search {
        Some(query) if !query.trim().is_empty() => match fts_query(query) {
            Some(match_q) => {
                let latter = if include_archived { "" } else { " AND p.archived_at IS NULL" };
                let pcols: Vec<String> = COLUMNS
                    .split(',')
                    .map(|c| format!("p.{}", c.trim()))
                    .collect();
                let sql = format!(
                    "SELECT {} FROM patients p
                     JOIN patients_fts ON patients_fts.rowid = p.rowid
                     WHERE patients_fts MATCH ?1{latter}
                     ORDER BY p.last_name, p.first_name LIMIT 200",
                    pcols.join(", ")
                );
                (sql, vec![match_q])
            }
            None => {
                let archive_filter = if include_archived { "" } else { " AND archived_at IS NULL" };
                let sql = format!(
                    "SELECT {COLUMNS} FROM patients
                     WHERE (patient_number LIKE ?1 ESCAPE '\\'
                        OR first_name LIKE ?1 ESCAPE '\\'
                        OR last_name LIKE ?1 ESCAPE '\\'
                        OR (first_name || ' ' || last_name) LIKE ?1 ESCAPE '\\'
                        OR (last_name || ' ' || first_name) LIKE ?1 ESCAPE '\\'
                        OR phone LIKE ?1 ESCAPE '\\'){archive_filter}
                     ORDER BY last_name, first_name LIMIT 200"
                );
                (sql, vec![like_pattern(query)])
            }
        },
        _ => {
            let archive_filter = if include_archived { "" } else { " AND archived_at IS NULL" };
            (
                format!("SELECT {COLUMNS} FROM patients WHERE 1 = 1{archive_filter} ORDER BY last_name, first_name LIMIT 200"),
                Vec::new(),
            )
        }
    };
    let mut stmt = conn.prepare_cached(&sql)?;
    let rows = stmt.query_map(rusqlite::params_from_iter(bind.iter()), row_to_patient)?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

/// Stamp (or clear, with `None`) the archive marker. Records are
/// never deleted; archiving only hides the patient from lists.
pub fn set_archived_at(conn: &Connection, id: Uuid, archived_at: Option<chrono::DateTime<chrono::Utc>>) -> Result<bool> {
    let changed = conn.execute(
        "UPDATE patients SET archived_at = ?2, updated_at = ?3 WHERE id = ?1",
        params![
            id.to_string(),
            archived_at.map(|t| t.to_rfc3339()),
            chrono::Utc::now().to_rfc3339()
        ],
    )?;
    Ok(changed > 0)
}

pub fn update(conn: &Connection, patient: &Patient) -> Result<bool> {
    let changed = conn.execute(
        "UPDATE patients SET first_name = ?2, middle_name = ?3, last_name = ?4, sex = ?5, \
         date_of_birth = ?6, phone = ?7, address = ?8, next_of_kin = ?9, \
         next_of_kin_phone = ?10, allergies = ?11, blood_group = ?12, \
         chronic_conditions = ?13, updated_at = ?14, billing_account_id = ?15, \
         dob_estimated = ?16 WHERE id = ?1",
        params![
            patient.id.to_string(),
            patient.first_name,
            patient.middle_name,
            patient.last_name,
            patient.sex,
            patient.date_of_birth,
            patient.phone,
            patient.address,
            patient.next_of_kin,
            patient.next_of_kin_phone,
            patient.allergies,
            patient.blood_group,
            patient.chronic_conditions,
            patient.updated_at.to_rfc3339(),
            patient.billing_account_id.map(|u| u.to_string()),
            i64::from(patient.dob_estimated),
        ],
    )?;
    Ok(changed > 0)
}

use crate::db::support::{like_pattern, parse_time};
use crate::domain::staff::StaffMember;
use crate::error::{AppError, Result};
use rusqlite::{params, Connection, OptionalExtension};
use uuid::Uuid;

const COLUMNS: &str = "id, full_name, phone, job_title, status, start_date, \
    created_at, updated_at, monthly_gross_ugx";

fn row_to_staff(row: &rusqlite::Row<'_>) -> rusqlite::Result<StaffMember> {
    Ok(StaffMember {
        id: Uuid::parse_str(&row.get::<_, String>(0)?).unwrap_or_default(),
        full_name: row.get(1)?,
        phone: row.get(2)?,
        job_title: row.get(3)?,
        status: row.get(4)?,
        start_date: row.get(5)?,
        created_at: parse_time(row.get(6)?),
        updated_at: parse_time(row.get(7)?),
        monthly_gross_ugx: row.get(8)?,
    })
}

pub fn insert(conn: &Connection, member: &StaffMember) -> Result<()> {
    conn.execute(
        &format!("INSERT INTO staff ({COLUMNS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)"),
        params![
            member.id.to_string(),
            member.full_name,
            member.phone,
            member.job_title,
            member.status,
            member.start_date,
            member.created_at.to_rfc3339(),
            member.updated_at.to_rfc3339(),
            member.monthly_gross_ugx,
        ],
    )?;
    Ok(())
}

pub fn get(conn: &Connection, id: Uuid) -> Result<Option<StaffMember>> {
    let member = conn
        .query_row(
            &format!("SELECT {COLUMNS} FROM staff WHERE id = ?1"),
            params![id.to_string()],
            row_to_staff,
        )
        .optional()?;
    Ok(member)
}

pub fn require(conn: &Connection, id: Uuid) -> Result<StaffMember> {
    get(conn, id)?.ok_or_else(|| AppError::not_found("staff member not found"))
}

/// All staff (including inactive — the screen filters), name search
/// over the full name or phone.
pub fn list(conn: &Connection, search: Option<&str>) -> Result<Vec<StaffMember>> {
    let (sql, pattern) = match search {
        Some(query) if !query.trim().is_empty() => {
            let pattern = like_pattern(query);
            let sql = format!(
                "SELECT {COLUMNS} FROM staff
                 WHERE full_name LIKE ?1 ESCAPE '\\'
                    OR phone LIKE ?1 ESCAPE '\\'
                 ORDER BY full_name LIMIT 500"
            );
            (sql, Some(pattern))
        }
        _ => (
            format!("SELECT {COLUMNS} FROM staff ORDER BY full_name LIMIT 500"),
            None,
        ),
    };
    let mut stmt = conn.prepare_cached(&sql)?;
    let rows = match &pattern {
        Some(p) => stmt.query_map(params![p], row_to_staff)?,
        None => stmt.query_map([], row_to_staff)?,
    };
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

pub fn update(conn: &Connection, member: &StaffMember) -> Result<bool> {
    let changed = conn.execute(
        "UPDATE staff SET full_name = ?2, phone = ?3, job_title = ?4, status = ?5, \
         start_date = ?6, updated_at = ?7, monthly_gross_ugx = ?8 WHERE id = ?1",
        params![
            member.id.to_string(),
            member.full_name,
            member.phone,
            member.job_title,
            member.status,
            member.start_date,
            member.updated_at.to_rfc3339(),
            member.monthly_gross_ugx,
        ],
    )?;
    Ok(changed > 0)
}

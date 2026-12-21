use crate::db::support::parse_time;
use crate::domain::payroll::{PayrollItem, PayrollRun};
use crate::error::{AppError, Result};
use rusqlite::{params, Connection, OptionalExtension};
use uuid::Uuid;

const RUN_COLUMNS: &str = "id, period, total_gross_ugx, total_paye_ugx, \
    total_nssf_employee_ugx, total_nssf_employer_ugx, total_net_ugx, created_at";
const ITEM_COLUMNS: &str = "id, payroll_run_id, staff_id, staff_name, job_title, \
    gross_ugx, paye_ugx, nssf_employee_ugx, nssf_employer_ugx, net_ugx, created_at";

fn row_to_run(row: &rusqlite::Row<'_>) -> rusqlite::Result<PayrollRun> {
    Ok(PayrollRun {
        id: Uuid::parse_str(&row.get::<_, String>(0)?).unwrap_or_default(),
        period: row.get(1)?,
        total_gross_ugx: row.get(2)?,
        total_paye_ugx: row.get(3)?,
        total_nssf_employee_ugx: row.get(4)?,
        total_nssf_employer_ugx: row.get(5)?,
        total_net_ugx: row.get(6)?,
        created_at: parse_time(row.get(7)?),
    })
}

fn row_to_item(row: &rusqlite::Row<'_>) -> rusqlite::Result<PayrollItem> {
    Ok(PayrollItem {
        id: Uuid::parse_str(&row.get::<_, String>(0)?).unwrap_or_default(),
        payroll_run_id: Uuid::parse_str(&row.get::<_, String>(1)?).unwrap_or_default(),
        staff_id: Uuid::parse_str(&row.get::<_, String>(2)?).unwrap_or_default(),
        staff_name: row.get(3)?,
        job_title: row.get(4)?,
        gross_ugx: row.get(5)?,
        paye_ugx: row.get(6)?,
        nssf_employee_ugx: row.get(7)?,
        nssf_employer_ugx: row.get(8)?,
        net_ugx: row.get(9)?,
        created_at: parse_time(row.get(10)?),
    })
}

pub fn insert_run(conn: &Connection, run: &PayrollRun) -> Result<()> {
    conn.execute(
        &format!(
            "INSERT INTO payroll_runs ({RUN_COLUMNS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)"
        ),
        params![
            run.id.to_string(),
            run.period,
            run.total_gross_ugx,
            run.total_paye_ugx,
            run.total_nssf_employee_ugx,
            run.total_nssf_employer_ugx,
            run.total_net_ugx,
            run.created_at.to_rfc3339(),
        ],
    )?;
    Ok(())
}

pub fn insert_item(conn: &Connection, item: &PayrollItem) -> Result<()> {
    conn.execute(
        &format!(
            "INSERT INTO payroll_items ({ITEM_COLUMNS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)"
        ),
        params![
            item.id.to_string(),
            item.payroll_run_id.to_string(),
            item.staff_id.to_string(),
            item.staff_name,
            item.job_title,
            item.gross_ugx,
            item.paye_ugx,
            item.nssf_employee_ugx,
            item.nssf_employer_ugx,
            item.net_ugx,
            item.created_at.to_rfc3339(),
        ],
    )?;
    Ok(())
}

pub fn get_run(conn: &Connection, id: Uuid) -> Result<Option<PayrollRun>> {
    let run = conn
        .query_row(
            &format!("SELECT {RUN_COLUMNS} FROM payroll_runs WHERE id = ?1"),
            params![id.to_string()],
            row_to_run,
        )
        .optional()?;
    Ok(run)
}

pub fn require_run(conn: &Connection, id: Uuid) -> Result<PayrollRun> {
    get_run(conn, id)?.ok_or_else(|| AppError::not_found("payroll run not found"))
}

pub fn run_for_period(conn: &Connection, period: &str) -> Result<Option<PayrollRun>> {
    let run = conn
        .query_row(
            &format!("SELECT {RUN_COLUMNS} FROM payroll_runs WHERE period = ?1"),
            params![period],
            row_to_run,
        )
        .optional()?;
    Ok(run)
}

pub fn list_runs(conn: &Connection) -> Result<Vec<PayrollRun>> {
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT {RUN_COLUMNS} FROM payroll_runs ORDER BY period DESC LIMIT 60"
    ))?;
    let rows = stmt.query_map([], row_to_run)?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

pub fn list_items(conn: &Connection, run_id: Uuid) -> Result<Vec<PayrollItem>> {
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT {ITEM_COLUMNS} FROM payroll_items WHERE payroll_run_id = ?1 \
             ORDER BY staff_name LIMIT 500"
    ))?;
    let rows = stmt.query_map(params![run_id.to_string()], row_to_item)?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

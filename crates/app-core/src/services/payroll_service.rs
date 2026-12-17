//! Monthly payroll: preview (calculate, save nothing), then one
//! finalized run per month with frozen snapshots. ACTIVE and
//! ON_LEAVE staff with a salary are paid; INACTIVE staff are
//! excluded and staff without a salary are shown as skipped.

use crate::db::{payroll_repo, staff_repo, support};
use crate::domain::payroll::{
    calculate, validate_period, PayrollItem, PayrollPreview, PayrollPreviewItem, PayrollRun,
    PayrollRunDetail,
};
use crate::domain::staff::StaffMember;
use crate::error::{AppError, Result};
use chrono::Utc;
use rusqlite::Connection;
use std::sync::{Arc, Mutex};
use uuid::Uuid;

#[derive(Clone)]
pub struct PayrollService {
    db: Arc<Mutex<Connection>>,
}

fn preview_items(staff: &[StaffMember]) -> (Vec<PayrollPreviewItem>, PayrollPreview) {
    let mut items = Vec::new();
    let mut totals = PayrollPreview::default();
    for member in staff {
        if member.status != "ACTIVE" && member.status != "ON_LEAVE" {
            continue;
        }
        let payable = member.monthly_gross_ugx > 0;
        let pay = if payable {
            calculate(member.monthly_gross_ugx)
        } else {
            Default::default()
        };
        if payable {
            totals.total_gross_ugx += pay.gross_ugx;
            totals.total_paye_ugx += pay.paye_ugx;
            totals.total_nssf_employee_ugx += pay.nssf_employee_ugx;
            totals.total_nssf_employer_ugx += pay.nssf_employer_ugx;
            totals.total_net_ugx += pay.net_ugx;
        }
        items.push(PayrollPreviewItem {
            staff_id: member.id,
            staff_name: member.full_name.clone(),
            job_title: member.job_title.clone(),
            status: member.status.clone(),
            payable,
            gross_ugx: pay.gross_ugx,
            paye_ugx: pay.paye_ugx,
            nssf_employee_ugx: pay.nssf_employee_ugx,
            nssf_employer_ugx: pay.nssf_employer_ugx,
            net_ugx: pay.net_ugx,
        });
    }
    totals.items = items.clone();
    (items, totals)
}

impl PayrollService {
    pub fn new(db: Arc<Mutex<Connection>>) -> Self {
        Self { db }
    }

    pub fn preview(&self, period: &str) -> Result<PayrollPreview> {
        let period = validate_period(period)?;
        let db = self.db.lock().expect("db lock poisoned");
        let staff = staff_repo::list(&db, None)?;
        let (_, mut totals) = preview_items(&staff);
        totals.period = period;
        Ok(totals)
    }

    pub fn finalize(&self, period: &str, actor: &str) -> Result<PayrollRunDetail> {
        let period = validate_period(period)?;
        let mut db = self.db.lock().expect("db lock poisoned");
        let tx = db.transaction()?;
        if payroll_repo::run_for_period(&tx, &period)?.is_some() {
            return Err(AppError::validation(format!(
                "payroll for {period} has already been run"
            )));
        }
        let staff = staff_repo::list(&tx, None)?;
        let (items, totals) = preview_items(&staff);
        let now = Utc::now();
        let run = PayrollRun {
            id: Uuid::new_v4(),
            period: period.clone(),
            total_gross_ugx: totals.total_gross_ugx,
            total_paye_ugx: totals.total_paye_ugx,
            total_nssf_employee_ugx: totals.total_nssf_employee_ugx,
            total_nssf_employer_ugx: totals.total_nssf_employer_ugx,
            total_net_ugx: totals.total_net_ugx,
            created_at: now,
        };
        payroll_repo::insert_run(&tx, &run)?;
        let mut saved_items = Vec::new();
        for item in items.iter().filter(|i| i.payable) {
            let saved = PayrollItem {
                id: Uuid::new_v4(),
                payroll_run_id: run.id,
                staff_id: item.staff_id,
                staff_name: item.staff_name.clone(),
                job_title: item.job_title.clone(),
                gross_ugx: item.gross_ugx,
                paye_ugx: item.paye_ugx,
                nssf_employee_ugx: item.nssf_employee_ugx,
                nssf_employer_ugx: item.nssf_employer_ugx,
                net_ugx: item.net_ugx,
                created_at: now,
            };
            payroll_repo::insert_item(&tx, &saved)?;
            saved_items.push(saved);
        }
        support::audit(
            &tx,
            actor,
            "PAYROLL_RUN_FINALIZED",
            "payroll_run",
            &run.id.to_string(),
            Some(period.clone()),
        )?;
        tx.commit()?;
        Ok(PayrollRunDetail {
            run,
            items: saved_items,
        })
    }

    pub fn list_runs(&self) -> Result<Vec<PayrollRun>> {
        let db = self.db.lock().expect("db lock poisoned");
        payroll_repo::list_runs(&db)
    }

    pub fn get_run(&self, id: Uuid) -> Result<PayrollRunDetail> {
        let db = self.db.lock().expect("db lock poisoned");
        let run = payroll_repo::require_run(&db, id)?;
        let items = payroll_repo::list_items(&db, id)?;
        Ok(PayrollRunDetail { run, items })
    }
}

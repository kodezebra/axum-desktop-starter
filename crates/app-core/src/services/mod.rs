pub mod accounts_service;
pub mod billing_service;
pub mod clinical_service;
pub mod dispensing;
pub mod lab_results;
pub mod lab_service;
pub mod patients_service;
pub mod payroll_service;
pub mod pharmacy_service;
pub mod reference_service;
pub mod staff_service;
pub mod users_service;
pub mod visits_service;

use rusqlite::Connection;
use std::sync::{Arc, Mutex};

/// All clinic services over the one host database lock.
#[derive(Clone)]
pub struct ClinicServices {
    pub accounts: accounts_service::AccountsService,
    pub patients: patients_service::PatientsService,
    pub visits: visits_service::VisitsService,
    pub clinical: clinical_service::ClinicalService,
    pub pharmacy: pharmacy_service::PharmacyService,
    pub billing: billing_service::BillingService,
    pub laboratory: lab_service::LaboratoryService,
    pub staff: staff_service::StaffService,
    pub payroll: payroll_service::PayrollService,
    pub users: users_service::UsersService,
}

impl ClinicServices {
    pub fn new(db: Arc<Mutex<Connection>>) -> Self {
        Self {
            accounts: accounts_service::AccountsService::new(db.clone()),
            patients: patients_service::PatientsService::new(db.clone()),
            visits: visits_service::VisitsService::new(db.clone()),
            clinical: clinical_service::ClinicalService::new(db.clone()),
            pharmacy: pharmacy_service::PharmacyService::new(db.clone()),
            laboratory: lab_service::LaboratoryService::new(db.clone()),
            staff: staff_service::StaffService::new(db.clone()),
            payroll: payroll_service::PayrollService::new(db.clone()),
            users: users_service::UsersService::new(db.clone()),
            billing: billing_service::BillingService::new(db),
        }
    }
}

/// Server-facing facade: owns the host connection and the standard
/// reference library, and exposes the clinic services plus whole-database
/// operations (backup, integrity). One connection per database behind its
/// own mutex, always called from blocking threads in the server crate —
/// never held across an `.await`, and never both locks at once.
#[derive(Clone)]
pub struct Services {
    pub clinic: ClinicServices,
    pub references: reference_service::ReferenceService,
    db: Arc<Mutex<Connection>>,
}

impl Services {
    pub fn new(paths: &crate::config::AppPaths) -> crate::error::Result<Self> {
        // A brand-new install starts with the working catalogues
        // disabled; an existing database (or a legacy file about to be
        // renamed) keeps everything it has.
        let fresh =
            !paths.db_path().exists() && !paths.data_dir.join("droryx.db").exists();
        crate::db::migrate_db_filename(paths)?;
        let conn = crate::db::open_ready(&paths.db_path())?;
        let store = crate::references::ReferenceStore::open(&paths.reference_db_path())?;
        store.import_builtin_if_empty(&conn)?;
        store.import_curated_if_missing()?;
        if fresh {
            crate::db::deactivate_catalogues_for_fresh_install(&conn)?;
        }
        let db = Arc::new(Mutex::new(conn));
        let references = reference_service::ReferenceService::new(store, db.clone());
        references.sync_local_links()?;
        Ok(Self {
            clinic: ClinicServices::new(db.clone()),
            references,
            db,
        })
    }

    /// In-memory databases for tests: full clinic schema plus the
    /// reference library, no files. Keeps the seeded working catalogues
    /// (the shape of an upgraded installation).
    pub fn in_memory() -> Self {
        Self::in_memory_with(false, false)
    }

    /// In-memory database shaped like a brand-new install: standard
    /// library present, working catalogues disabled until enabled.
    pub fn in_memory_fresh() -> Self {
        Self::in_memory_with(true, false)
    }

    /// Like `in_memory()` — same production schema and seeded working
    /// catalogues — but skips the reference-library import and link
    /// sync. For clinic-workflow tests that never touch references;
    /// several times cheaper per test than the full fixture.
    pub fn in_memory_lite() -> Self {
        Self::in_memory_with(false, true)
    }

    fn in_memory_with(fresh: bool, lite: bool) -> Self {
        let conn = Connection::open_in_memory().expect("in-memory db");
        crate::db::init_schema(&conn).expect("clinic schema");
        let _ = conn.pragma_update(None, "user_version", crate::db::SCHEMA_VERSION);
        let store = crate::references::ReferenceStore::in_memory().expect("reference library");
        if !lite {
            store.import_builtin_if_empty(&conn).expect("reference seed");
        }
        if fresh {
            crate::db::deactivate_catalogues_for_fresh_install(&conn)
                .expect("fresh catalogue state");
        }
        let db = Arc::new(Mutex::new(conn));
        let references = reference_service::ReferenceService::new(store, db.clone());
        if !lite {
            references
                .sync_local_links()
                .expect("reference catalogue links");
        }
        Self {
            clinic: ClinicServices::new(db.clone()),
            references,
            db,
        }
    }

    pub fn backup_to(&self, dest: std::path::PathBuf) -> crate::error::Result<()> {
        // Run the copy on a SEPARATE connection to the same file so
        // the writer mutex is not held for the whole VACUUM INTO
        // (WAL allows concurrent readers; the backup snapshots a
        // consistent point-in-time while requests keep flowing).
        // In-memory databases have no file path: fall back to the
        // locked connection.
        if let Some(path) = self.db_path() {
            let conn = crate::db::open(&path)?;
            return crate::db::backup_to(&conn, &dest);
        }
        let conn = self.db.lock().expect("db lock poisoned");
        crate::db::backup_to(&conn, &dest)
    }

    pub fn integrity_check(&self) -> crate::error::Result<String> {
        if let Some(path) = self.db_path() {
            let conn = crate::db::open(&path)?;
            return crate::db::integrity_check(&conn);
        }
        let conn = self.db.lock().expect("db lock poisoned");
        crate::db::integrity_check(&conn)
    }

    fn db_path(&self) -> Option<std::path::PathBuf> {
        let conn = self.db.lock().expect("db lock poisoned");
        conn.path().map(std::path::PathBuf::from)
    }

    pub fn verify_db_file(path: &std::path::Path) -> crate::error::Result<String> {
        crate::db::verify_db_file(path)
    }

    /// Raw handle for whole-database operations in the server crate.
    pub fn db(&self) -> Arc<Mutex<Connection>> {
        self.db.clone()
    }
}

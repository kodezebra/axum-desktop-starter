//! User accounts and sessions. Credentials are argon2 hashes;
//! session tokens are random and stored hashed (sha256). Resets
//! are Admin-only at the API layer; a reset credential must be
//! changed by its owner at next login (`must_change`).

use crate::db::{staff_repo, support, users_repo};
use crate::domain::users::{
    credential_kind_for_role, validate_credential, validate_role, validate_username, AppUser,
    CreateUserInput, CurrentUser, LoginResult, PublicUser, ROLE_ADMIN,
};
use crate::error::{AppError, Result};
use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::Argon2;
use chrono::{Duration, Utc};
use rusqlite::Connection;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration as StdDuration, Instant};
use uuid::Uuid;

const MAX_FAILED_ATTEMPTS: i64 = 5;
const LOCK_MINUTES: i64 = 15;
const SESSION_HOURS: i64 = 24;
const INVALID_LOGIN: &str = "invalid username or credential";
/// Session-validation cache TTL: the auth middleware runs this on
/// every request, so a hit avoids taking the global DB lock just to
/// look up a session row. 60s bounds staleness (deactivation/reset
/// purge eagerly; expiry is re-checked against the cached entry's
/// presence only — a session expiring mid-TTL lives at most 60s).
const SESSION_CACHE_TTL: StdDuration = StdDuration::from_secs(60);

fn hash_credential(credential: &str) -> Result<String> {
    // UUIDv4 bytes as salt entropy (avoids a rand_core/getrandom dep edge).
    let salt = SaltString::encode_b64(Uuid::new_v4().as_bytes())
        .map_err(|e| AppError::validation(format!("could not salt credential: {e}")))?;
    Argon2::default()
        .hash_password(credential.as_bytes(), &salt)
        .map(|h| h.to_string())
        .map_err(|e| AppError::validation(format!("could not hash credential: {e}")))
}

fn verify_credential(credential: &str, stored_hash: &str) -> bool {
    let Ok(parsed) = PasswordHash::new(stored_hash) else {
        return false;
    };
    Argon2::default()
        .verify_password(credential.as_bytes(), &parsed)
        .is_ok()
}

fn token_hash(token: &str) -> String {
    let digest = Sha256::digest(token.as_bytes());
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

fn new_session_token() -> String {
    format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple())
}

fn session_expired() -> AppError {
    AppError::forbidden("session expired or invalid — please log in again")
}

#[derive(Clone)]
pub struct UsersService {
    db: Arc<Mutex<Connection>>,
    session_cache: Arc<Mutex<HashMap<String, (CurrentUser, Instant)>>>,
}

impl UsersService {
    pub fn new(db: Arc<Mutex<Connection>>) -> Self {
        Self {
            db,
            session_cache: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    fn cache_get(&self, hash: &str) -> Option<CurrentUser> {
        let mut cache = self.session_cache.lock().expect("session cache poisoned");
        match cache.get(hash) {
            Some((user, at)) if at.elapsed() < SESSION_CACHE_TTL => Some(user.clone()),
            Some(_) => {
                cache.remove(hash);
                None
            }
            None => None,
        }
    }

    fn cache_put(&self, hash: String, user: CurrentUser) {
        let mut cache = self.session_cache.lock().expect("session cache poisoned");
        cache.retain(|_, (_, at)| at.elapsed() < SESSION_CACHE_TTL);
        if cache.len() > 1024 {
            cache.clear();
        }
        cache.insert(hash, (user, Instant::now()));
    }

    fn cache_remove(&self, hash: &str) {
        self.session_cache
            .lock()
            .expect("session cache poisoned")
            .remove(hash);
    }

    fn cache_purge_user(&self, user_id: Uuid) {
        self.session_cache
            .lock()
            .expect("session cache poisoned")
            .retain(|_, (user, _)| user.user_id != user_id);
    }

    pub fn needs_setup(&self) -> Result<bool> {
        let db = self.db.lock().expect("db lock poisoned");
        Ok(users_repo::count(&db)? == 0)
    }

    fn create_inner(
        &self,
        db: &mut Connection,
        input: &CreateUserInput,
        role: String,
        must_change: bool,
        actor: &str,
    ) -> Result<AppUser> {
        let username = validate_username(&input.username)?;
        let kind = credential_kind_for_role(&role).to_string();
        validate_credential(&kind, &input.credential)?;
        if let Some(staff_id) = input.staff_id {
            staff_repo::require(db, staff_id)?;
            if users_repo::get_by_staff(db, staff_id)?.is_some() {
                return Err(AppError::validation(
                    "this staff member already has a login",
                ));
            }
        }
        if users_repo::get_by_username(db, &username)?.is_some() {
            return Err(AppError::validation("username is already taken"));
        }
        let tx = db.transaction()?;
        let now = Utc::now();
        let user = AppUser {
            id: Uuid::new_v4(),
            staff_id: input.staff_id,
            username: username.clone(),
            role: role.clone(),
            credential_kind: kind,
            active: true,
            must_change,
            created_at: now,
            updated_at: now,
        };
        let hash = hash_credential(&input.credential)?;
        users_repo::insert(&tx, &user, &hash)?;
        support::audit(
            &tx,
            actor,
            "USER_CREATED",
            "app_user",
            &user.id.to_string(),
            Some(format!("{username} ({role})")),
        )?;
        tx.commit()?;
        Ok(user)
    }

    /// First administrator, only while no users exist at all.
    /// Role is forced to ADMIN; the creator keeps this credential
    /// (no forced change).
    pub fn bootstrap_admin(&self, input: CreateUserInput) -> Result<AppUser> {
        let mut db = self.db.lock().expect("db lock poisoned");
        if users_repo::count(&db)? > 0 {
            return Err(AppError::validation("users already exist"));
        }
        self.create_inner(&mut db, &input, ROLE_ADMIN.to_string(), false, "setup")
    }

    /// Admin creates a user for a staff member (or unlinked, e.g.
    /// dev support). The new credential must be changed at first login.
    pub fn create_user(&self, actor: &str, input: CreateUserInput) -> Result<AppUser> {
        let role = validate_role(&input.role)?;
        let mut db = self.db.lock().expect("db lock poisoned");
        self.create_inner(&mut db, &input, role, true, actor)
    }

    pub fn list_users(&self) -> Result<Vec<AppUser>> {
        let db = self.db.lock().expect("db lock poisoned");
        users_repo::list(&db)
    }

    /// Active accounts for the sign-in picker, with staff names.
    pub fn list_public_users(&self) -> Result<Vec<PublicUser>> {
        let db = self.db.lock().expect("db lock poisoned");
        let staff = staff_repo::list(&db, None)?;
        let names: std::collections::HashMap<Uuid, String> =
            staff.into_iter().map(|m| (m.id, m.full_name)).collect();
        Ok(users_repo::list(&db)?
            .into_iter()
            .filter(|u| u.active)
            .map(|u| PublicUser {
                display_name: u
                    .staff_id
                    .and_then(|id| names.get(&id).cloned())
                    .unwrap_or_else(|| u.username.clone()),
                username: u.username,
                role: u.role,
                credential_kind: u.credential_kind,
            })
            .collect())
    }

    pub fn login(&self, username: &str, credential: &str) -> Result<LoginResult> {
        let db = self.db.lock().expect("db lock poisoned");
        let Some(record) = users_repo::get_by_username(&db, username.trim())? else {
            return Err(AppError::validation(INVALID_LOGIN));
        };
        let user = &record.user;
        if !user.active {
            return Err(AppError::validation(INVALID_LOGIN));
        }
        let now = Utc::now();
        if let Some(until) = record.locked_until {
            if until > now {
                return Err(AppError::validation(
                    "account locked for a few minutes after too many wrong tries",
                ));
            }
        }
        if !verify_credential(credential, &record.credential_hash) {
            let attempts = record.failed_attempts + 1;
            let locked_until =
                (attempts >= MAX_FAILED_ATTEMPTS).then(|| now + Duration::minutes(LOCK_MINUTES));
            users_repo::register_failed_attempt(&db, user.id, attempts, locked_until)?;
            return Err(AppError::validation(INVALID_LOGIN));
        }
        users_repo::clear_lockout(&db, user.id)?;
        let token = new_session_token();
        users_repo::insert_session(
            &db,
            &token_hash(&token),
            user.id,
            now,
            now + Duration::hours(SESSION_HOURS),
        )?;
        support::audit(
            &db,
            &user.id.to_string(),
            "USER_LOGIN",
            "app_user",
            &user.id.to_string(),
            Some(user.username.clone()),
        )?;
        let result = LoginResult {
            token: token.clone(),
            user: CurrentUser::from(user),
        };
        self.cache_put(token_hash(&token), result.user.clone());
        Ok(result)
    }

    pub fn validate_session(&self, token: &str) -> Result<CurrentUser> {
        let hash = token_hash(token);
        if let Some(user) = self.cache_get(&hash) {
            return Ok(user);
        }
        let db = self.db.lock().expect("db lock poisoned");
        let Some((user_id, expires_at)) = users_repo::session_user(&db, &hash)? else {
            return Err(session_expired());
        };
        if expires_at <= Utc::now() {
            users_repo::delete_session(&db, &hash)?;
            return Err(session_expired());
        }
        let record = users_repo::require_record(&db, user_id)?;
        if !record.user.active {
            users_repo::delete_user_sessions(&db, user_id)?;
            return Err(session_expired());
        }
        let user = CurrentUser::from(&record.user);
        drop(db);
        self.cache_put(hash, user.clone());
        Ok(user)
    }

    pub fn logout(&self, token: &str) -> Result<()> {
        self.cache_remove(&token_hash(token));
        let db = self.db.lock().expect("db lock poisoned");
        users_repo::delete_session(&db, &token_hash(token))?;
        Ok(())
    }

    /// User changes their own credential (current must match first).
    pub fn change_own_credential(
        &self,
        token: &str,
        current: &str,
        new_credential: &str,
    ) -> Result<CurrentUser> {
        let db = self.db.lock().expect("db lock poisoned");
        let hash = token_hash(token);
        let Some((user_id, _)) = users_repo::session_user(&db, &hash)? else {
            return Err(session_expired());
        };
        let record = users_repo::require_record(&db, user_id)?;
        if !record.user.active {
            return Err(session_expired());
        }
        if !verify_credential(current, &record.credential_hash) {
            return Err(AppError::validation("current credential is wrong"));
        }
        validate_credential(&record.user.credential_kind, new_credential)?;
        let new_hash = hash_credential(new_credential)?;
        users_repo::set_credential(&db, user_id, &new_hash, false, Utc::now())?;
        users_repo::delete_other_sessions(&db, user_id, &hash)?;
        let mut user = record.user;
        user.must_change = false;
        let current = CurrentUser::from(&user);
        self.cache_purge_user(user_id);
        self.cache_put(hash, current.clone());
        Ok(current)
    }

    /// Admin resets another account's credential to a temporary one
    /// the owner must change at next login. All their sessions end.
    pub fn reset_credential(
        &self,
        actor: &str,
        target_id: Uuid,
        new_credential: &str,
    ) -> Result<AppUser> {
        let db = self.db.lock().expect("db lock poisoned");
        let tx_db = &db;
        let record = users_repo::require_record(tx_db, target_id)?;
        validate_credential(&record.user.credential_kind, new_credential)?;
        let hash = hash_credential(new_credential)?;
        users_repo::set_credential(tx_db, target_id, &hash, true, Utc::now())?;
        users_repo::delete_user_sessions(tx_db, target_id)?;
        self.cache_purge_user(target_id);
        support::audit(
            tx_db,
            actor,
            "USER_CREDENTIAL_RESET",
            "app_user",
            &target_id.to_string(),
            Some(record.user.username.clone()),
        )?;
        users_repo::require(tx_db, target_id)
    }

    pub fn set_active(&self, actor: &str, target_id: Uuid, active: bool) -> Result<AppUser> {
        let db = self.db.lock().expect("db lock poisoned");
        let record = users_repo::require_record(&db, target_id)?;
        if !active {
            if actor == target_id.to_string() {
                return Err(AppError::validation(
                    "you cannot deactivate your own account",
                ));
            }
            if record.user.role == ROLE_ADMIN && users_repo::count_active_admins(&db)? <= 1 {
                return Err(AppError::validation(
                    "this is the last active administrator",
                ));
            }
        }
        users_repo::set_active(&db, target_id, active, Utc::now())?;
        if !active {
            users_repo::delete_user_sessions(&db, target_id)?;
            self.cache_purge_user(target_id);
        }
        support::audit(
            &db,
            actor,
            "USER_ACTIVATED_OR_DEACTIVATED",
            "app_user",
            &target_id.to_string(),
            Some(format!("{} active={active}", record.user.username)),
        )?;
        users_repo::require(&db, target_id)
    }
}

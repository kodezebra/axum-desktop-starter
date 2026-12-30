//! App users: a login linked (usually) to a staff member, with one
//! preset access role. Job titles stay free text on the staff
//! record (cook, driver, surgeon…); roles here are the fixed
//! small set that decides workspace access and credential kind:
//! ADMIN/BILLING use passwords, everyone else a PIN.

use crate::error::{AppError, Result};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub const ROLES: [&str; 8] = [
    "ADMIN",
    "RECEPTION",
    "CLINICIAN",
    "NURSE",
    "PHARMACY",
    "BILLING",
    "LABORATORY",
    "NONE",
];

pub const ROLE_ADMIN: &str = "ADMIN";
pub const ROLE_NONE: &str = "NONE";

pub const CREDENTIAL_PASSWORD: &str = "PASSWORD";
pub const CREDENTIAL_PIN: &str = "PIN";

/// Friendly role name for dropdowns and lists.
pub fn role_label(role: &str) -> String {
    match role {
        "ADMIN" => "Administrator".to_string(),
        "RECEPTION" => "Reception".to_string(),
        "CLINICIAN" => "Clinician".to_string(),
        "NURSE" => "Nurse".to_string(),
        "PHARMACY" => "Pharmacy".to_string(),
        "BILLING" => "Billing".to_string(),
        "LABORATORY" => "Laboratory".to_string(),
        "NONE" => "No app access".to_string(),
        other => other.to_string(),
    }
}

/// One-line hint shown under the role picker so nobody has to guess
/// what a role can do.
pub fn role_hint(role: &str) -> String {
    match role {
        "ADMIN" => {
            "Full access to everything, including staff, payroll and user accounts. Password login."
                .to_string()
        }
        "RECEPTION" => {
            "Front desk: patients, appointments/queue and billing — take payments. PIN login."
                .to_string()
        }
        "CLINICIAN" => {
            "Doctor/dentist/surgeon: patients, queue, consultation, laboratory and pharmacy. PIN login."
                .to_string()
        }
        "NURSE" => "Nursing station: queue and vitals in consultation. PIN login.".to_string(),
        "PHARMACY" => "Pharmacy: medicines, stock and dispensing. PIN login.".to_string(),
        "BILLING" => {
            "Cashier/accounts: billing and company accounts. Password login (handles money)."
                .to_string()
        }
        "LABORATORY" => "Laboratory: orders, samples and results. PIN login.".to_string(),
        "NONE" => {
            "No workspace access (e.g. cook, driver, gardener on payroll only). Login optional."
                .to_string()
        }
        other => other.to_string(),
    }
}

/// Which credential a role uses. Sensitive roles (money, users,
/// payroll) always get a password; everyone else a fast PIN.
pub fn credential_kind_for_role(role: &str) -> &'static str {
    match role {
        "ADMIN" | "BILLING" => CREDENTIAL_PASSWORD,
        _ => CREDENTIAL_PIN,
    }
}

/// Credential policy per kind: password = at least 8 characters,
/// PIN = 4–8 digits.
pub fn validate_credential(kind: &str, credential: &str) -> Result<()> {
    let value = credential.trim();
    match kind {
        CREDENTIAL_PASSWORD => {
            if value.chars().count() < 8 {
                return Err(AppError::validation(
                    "password must be at least 8 characters",
                ));
            }
        }
        CREDENTIAL_PIN => {
            if value.len() < 4 || value.len() > 8 || !value.chars().all(|c| c.is_ascii_digit()) {
                return Err(AppError::validation("PIN must be 4 to 8 digits"));
            }
        }
        other => {
            return Err(AppError::validation(format!(
                "unknown credential kind {other}"
            )))
        }
    }
    Ok(())
}

/// Workspace gate. Areas: patients, queue, consultation, pharmacy,
/// laboratory, billing, accounts, staff, payroll, users.
/// Dashboard/network/settings are open to every signed-in role.
pub fn role_can(role: &str, area: &str) -> bool {
    if role == ROLE_ADMIN {
        return true;
    }
    match role {
        "RECEPTION" => matches!(area, "patients" | "queue" | "billing"),
        "CLINICIAN" => matches!(
            area,
            "patients" | "queue" | "consultation" | "laboratory" | "pharmacy"
        ),
        "NURSE" => matches!(area, "queue" | "consultation"),
        "PHARMACY" => matches!(area, "patients" | "pharmacy"),
        "BILLING" => matches!(area, "patients" | "billing" | "accounts"),
        "LABORATORY" => matches!(area, "patients" | "laboratory"),
        _ => false,
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AppUser {
    pub id: Uuid,
    #[serde(default)]
    pub staff_id: Option<Uuid>,
    pub username: String,
    pub role: String,
    pub credential_kind: String,
    pub active: bool,
    pub must_change: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// The signed-in user carried per request (never includes hashes).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CurrentUser {
    pub user_id: Uuid,
    pub username: String,
    pub role: String,
    pub staff_id: Option<Uuid>,
    pub must_change: bool,
}

impl From<&AppUser> for CurrentUser {
    fn from(user: &AppUser) -> Self {
        Self {
            user_id: user.id,
            username: user.username.clone(),
            role: user.role.clone(),
            staff_id: user.staff_id,
            must_change: user.must_change,
        }
    }
}

/// Sign-in picker row: who can be picked and how they sign in.
/// No ids, no hashes — safe to list before authentication.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PublicUser {
    pub username: String,
    pub display_name: String,
    pub role: String,
    pub credential_kind: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct CreateUserInput {
    #[serde(default)]
    pub staff_id: Option<Uuid>,
    pub username: String,
    pub credential: String,
    #[serde(default)]
    pub role: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LoginResult {
    pub token: String,
    #[serde(flatten)]
    pub user: CurrentUser,
}

pub fn validate_username(username: &str) -> Result<String> {
    let name = username.trim().to_string();
    let ok = !name.is_empty()
        && name.chars().count() <= 30
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '.'));
    if !ok {
        return Err(AppError::validation(
            "username must be 1–30 letters, digits, _ - .",
        ));
    }
    Ok(name)
}

pub fn validate_role(role: &str) -> Result<String> {
    let value = role.trim().to_uppercase();
    if !ROLES.contains(&value.as_str()) {
        return Err(AppError::validation(format!(
            "role must be one of {}",
            ROLES.join(", ")
        )));
    }
    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn credential_kind_follows_role_sensitivity() {
        assert_eq!(credential_kind_for_role("ADMIN"), CREDENTIAL_PASSWORD);
        assert_eq!(credential_kind_for_role("BILLING"), CREDENTIAL_PASSWORD);
        assert_eq!(credential_kind_for_role("NURSE"), CREDENTIAL_PIN);
        assert_eq!(credential_kind_for_role("NONE"), CREDENTIAL_PIN);
    }

    #[test]
    fn credential_policy_enforced() {
        assert!(validate_credential(CREDENTIAL_PASSWORD, "short").is_err());
        assert!(validate_credential(CREDENTIAL_PASSWORD, "longenough").is_ok());
        assert!(validate_credential(CREDENTIAL_PIN, "123").is_err());
        assert!(validate_credential(CREDENTIAL_PIN, "123456").is_ok());
        assert!(validate_credential(CREDENTIAL_PIN, "12a456").is_err());
        assert!(validate_credential(CREDENTIAL_PIN, "123456789").is_err());
    }

    #[test]
    fn role_gates_match_the_matrix() {
        for area in ["patients", "payroll", "users", "staff"] {
            assert!(role_can("ADMIN", area), "admin {area}");
        }
        assert!(role_can("RECEPTION", "queue"));
        // Front desk often takes payments; company accounts and
        // payroll stay with Billing/Admin respectively.
        assert!(role_can("RECEPTION", "billing"));
        assert!(!role_can("RECEPTION", "accounts"));
        assert!(!role_can("RECEPTION", "payroll"));
        assert!(role_can("CLINICIAN", "queue"));
        assert!(role_can("CLINICIAN", "consultation"));
        assert!(role_can("CLINICIAN", "laboratory"));
        assert!(role_can("CLINICIAN", "pharmacy"));
        assert!(role_can("PHARMACY", "pharmacy"));
        assert!(role_can("BILLING", "accounts"));
        assert!(!role_can("BILLING", "payroll"));
        assert!(role_can("LABORATORY", "laboratory"));
        assert!(!role_can("NONE", "patients"));
        assert!(!role_can("WHATEVER", "patients"));
    }

    #[test]
    fn hints_exist_for_every_role() {
        for role in ROLES {
            assert!(!role_label(role).is_empty());
            assert!(!role_hint(role).is_empty());
        }
    }
}

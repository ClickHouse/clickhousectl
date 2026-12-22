use crate::cloud::client::{CloudError, Result as CloudResult};
use crate::failure::{ApiFailure, FailureKind};
use crate::init;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

const CREDENTIALS_LOCK: &str = "credentials.lock";
const CREDENTIALS_FILE: &str = "credentials.json";

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Credentials {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub api_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub api_secret: Option<String>,
    /// Non-production API base URL this key pair belongs to; absent means production.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub api_url: Option<String>,
    /// Legacy per-service Query API key records, keyed by service ID. Never used to
    /// authenticate; kept opaque until [`take_legacy_service_query_key`] retires them.
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub service_query_keys: HashMap<String, serde_json::Value>,
    /// Grant from `cloud access request`, cleared whenever the key pair is overwritten another way.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub access_grant: Option<crate::cloud::grant::AccessGrant>,
    /// The claimable organisation `cloud trial start` created with this key pair.
    /// It belongs to the key pair: saving another pair drops it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub organization_id: Option<String>,
    /// When the claimable organisation expires, as the API last reported it.
    /// A cached value, not the source of truth; it belongs to the key pair
    /// like `organization_id`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<jiff::Timestamp>,
}

impl Credentials {
    pub(crate) fn api_credentials(&self) -> Option<(&str, &str)> {
        let key = self.api_key.as_deref()?;
        let secret = self.api_secret.as_deref()?;
        (!key.is_empty() && !secret.is_empty()).then_some((key, secret))
    }

    /// Replace the management key pair and the API it belongs to. The
    /// claimable organisation fields and the access grant describe the old
    /// pair, so they go too; `service_query_keys` records are kept.
    fn replace_api_key(&mut self, api_key: String, api_secret: String, api_url: &str) {
        self.api_key = Some(api_key);
        self.api_secret = Some(api_secret);
        self.api_url = stored_api_url(api_url);
        self.organization_id = None;
        self.expires_at = None;
        self.access_grant = None;
    }

    pub(crate) fn api_base_url(&self) -> String {
        self.api_url
            .as_deref()
            .map(crate::cloud::auth::normalize_api_url)
            .unwrap_or_else(|| crate::cloud::client::DEFAULT_BASE_URL.to_string())
    }

    /// Returns `(organization_id, expires_at)` when these credentials represent
    /// an active unclaimed trial organization.
    #[cfg(feature = "experimental-claimable")]
    pub(crate) fn unclaimed_trial(&self) -> Option<(&str, jiff::Timestamp)> {
        self.api_credentials()?;
        let org_id = self
            .organization_id
            .as_deref()
            .filter(|id| !id.is_empty())?;
        let expires_at = self.expires_at?;
        Some((org_id, expires_at))
    }
}

/// Returns `(organization_id, expires_at)` when `source` is the project's saved
/// credentials file and it belongs to an unclaimed trial organization.
#[cfg(feature = "experimental-claimable")]
pub(crate) fn active_unclaimed_trial(
    source: crate::cloud::client::AuthSource,
) -> Option<(String, jiff::Timestamp)> {
    if source != crate::cloud::client::AuthSource::CredentialsFile {
        return None;
    }
    let creds = try_load_credentials().ok()??;
    let (org_id, expires_at) = creds.unclaimed_trial()?;
    Some((org_id.to_owned(), expires_at))
}

/// Threshold below which unclaimed trial notices escalate from an informational
/// `Note:` to an urgent deletion `WARNING:` (6 hours).
#[cfg(feature = "experimental-claimable")]
pub(crate) const TRIAL_EXPIRY_WARNING_SECS: i64 = 6 * 3600;

#[cfg(feature = "experimental-claimable")]
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TrialRemaining {
    pub(crate) human: String,
    pub(crate) seconds: i64,
}

#[cfg(feature = "experimental-claimable")]
impl TrialRemaining {
    pub(crate) fn expiring_soon(&self) -> bool {
        self.seconds > 0 && self.seconds <= TRIAL_EXPIRY_WARNING_SECS
    }
}

#[cfg(feature = "experimental-claimable")]
pub(crate) fn trial_remaining(expires_at: jiff::Timestamp, now: jiff::Timestamp) -> TrialRemaining {
    if expires_at <= now {
        return TrialRemaining {
            human: "expired".to_string(),
            seconds: 0,
        };
    }
    let diff = expires_at.duration_since(now);
    let raw_secs = diff.as_secs();
    let seconds = raw_secs.max(1);
    let hours = raw_secs / 3600;
    let mins = (raw_secs % 3600) / 60;
    let human = if hours > 0 && mins > 0 {
        format!("{hours}h {mins}m")
    } else if hours > 0 {
        format!("{hours}h")
    } else if mins > 0 {
        format!("{mins}m")
    } else if raw_secs > 0 {
        format!("{raw_secs}s")
    } else {
        "<1s".to_string()
    };
    TrialRemaining { human, seconds }
}

pub fn credentials_path() -> std::io::Result<PathBuf> {
    Ok(init::local_dir()?.join(CREDENTIALS_FILE))
}

/// Directory where upward discovery found no project (so no `credentials.json` exists here or above).
/// Returns `None` when a project was found or set via [`init::PROJECT_DIR_ENV`], since ancestors were not searched.
pub(crate) fn no_key_search_dir() -> Option<String> {
    no_key_search_dir_for(init::project_root())
}

fn no_key_search_dir_for(root: std::io::Result<&init::ProjectRoot>) -> Option<String> {
    match root {
        Ok(root) if root.kind == init::ProjectRootKind::Unmarked => {
            Some(root.dir.display().to_string())
        }
        Ok(_) => None,
        Err(_) => Some("this directory".to_string()),
    }
}

pub(crate) fn ensure_dir(dir: &Path) -> CloudResult<()> {
    std::fs::create_dir_all(dir)?;
    let gitignore = dir.join(".gitignore");
    if !gitignore.exists() {
        std::fs::write(gitignore, "*\n")?;
    }
    Ok(())
}

pub(crate) fn open_lock_file(path: &Path) -> std::io::Result<std::fs::File> {
    let file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)?;
    file.lock()?;
    Ok(file)
}

pub(crate) fn lock_credentials_mutation() -> CloudResult<std::fs::File> {
    lock_credentials_mutation_in(&init::local_dir()?)
}

fn lock_credentials_mutation_in(dir: &Path) -> CloudResult<std::fs::File> {
    ensure_dir(dir)?;
    let path = dir.join(CREDENTIALS_LOCK);
    open_lock_file(&path).map_err(|error| {
        CloudError::new(format!(
            "failed to lock credential mutations at {}: {error}",
            path.display()
        ))
        .with_failure(ApiFailure::new(FailureKind::Io))
    })
}

/// Read saved credentials, or `None` if absent. Read/parse errors propagate
/// rather than returning `None` so auth resolution never silently falls through.
pub(crate) fn try_load_credentials() -> CloudResult<Option<Credentials>> {
    load_credentials_from(&credentials_path()?)
}

fn load_credentials_from(path: &Path) -> CloudResult<Option<Credentials>> {
    let data = match std::fs::read_to_string(path) {
        Ok(data) => data,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => {
            return Err(
                CloudError::new(format!("failed to read {}: {error}", path.display()))
                    .with_failure(ApiFailure::new(FailureKind::Io)),
            );
        }
    };
    let credentials = serde_json::from_str(&data).map_err(|error| {
        CloudError::new(format!(
            "failed to parse {}: {error}. Fix or remove the file \
             (`clickhousectl cloud auth logout --api-keys` removes it).",
            path.display()
        ))
    })?;
    Ok(Some(credentials))
}

pub fn clear_credentials() -> CloudResult<()> {
    let _lock = lock_credentials_mutation()?;
    let path = credentials_path()?;
    match std::fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.into()),
    }
}

fn save_credentials_in(dir: &Path, creds: &Credentials) -> CloudResult<()> {
    ensure_dir(dir)?;
    let json = serde_json::to_string_pretty(creds)?;
    crate::paths::atomic_write(&dir.join(CREDENTIALS_FILE), json.as_bytes(), 0o600)?;
    Ok(())
}

/// Save the credentials returned by `POST /v1/claimable`.
///
/// The lock must be acquired before calling this function (see the TOCTOU-safe
/// pattern in `cloud/init.rs`). The key secret is written to `api_secret` and
/// must not be logged or printed elsewhere.
#[cfg(feature = "experimental-claimable")]
pub(crate) fn save_claimable_credentials(
    organization_id: String,
    key_id: String,
    key_secret: String,
    expires_at: jiff::Timestamp,
    api_url: &str,
) -> CloudResult<()> {
    // Load the existing credentials so that any `service_query_keys` records
    // are preserved — those survive until `take_legacy_service_query_key`
    // removes them, and a fresh `Default` would silently drop them.
    let dir = init::local_dir()?;
    let mut creds = load_credentials_from(&dir.join(CREDENTIALS_FILE))?.unwrap_or_default();
    creds.replace_api_key(key_id, key_secret, api_url);
    creds.organization_id = Some(organization_id);
    creds.expires_at = Some(expires_at);
    save_credentials_in(&dir, &creds)
}

/// Replace the saved claimable organisation's expiry, keeping every other
/// field. `None` removes it: the organisation is claimed and no longer
/// expires. The lock must be held (see `cloud/claim.rs`).
#[cfg(feature = "experimental-claimable")]
pub(crate) fn update_claimable_expiry(expires_at: Option<jiff::Timestamp>) -> CloudResult<()> {
    update_claimable_expiry_in(&init::local_dir()?, expires_at)
}

#[cfg(feature = "experimental-claimable")]
fn update_claimable_expiry_in(dir: &Path, expires_at: Option<jiff::Timestamp>) -> CloudResult<()> {
    let mut creds = load_credentials_from(&dir.join(CREDENTIALS_FILE))?.unwrap_or_default();
    creds.expires_at = expires_at;
    save_credentials_in(dir, &creds)
}

/// Save a management key pair with the resolved API base URL it belongs to.
pub(crate) fn set_api_credentials(
    api_key: String,
    api_secret: String,
    api_url: &str,
) -> CloudResult<()> {
    // A key saved any other way has no grant: `replace_api_key` drops it.
    set_api_credentials_in(
        &init::local_dir()?,
        api_key,
        api_secret,
        api_url,
        |_creds| {},
    )
}

pub(crate) fn set_api_credentials_with_grant(
    api_key: String,
    api_secret: String,
    api_url: &str,
    grant: crate::cloud::grant::AccessGrant,
) -> CloudResult<()> {
    set_api_credentials_in(&init::local_dir()?, api_key, api_secret, api_url, |creds| {
        creds.access_grant = Some(grant);
    })
}

fn set_api_credentials_in(
    dir: &Path,
    api_key: String,
    api_secret: String,
    api_url: &str,
    update: impl FnOnce(&mut Credentials),
) -> CloudResult<()> {
    let _lock = lock_credentials_mutation_in(dir)?;
    let mut creds = load_credentials_from(&dir.join(CREDENTIALS_FILE))?.unwrap_or_default();
    creds.replace_api_key(api_key, api_secret, api_url);
    update(&mut creds);
    save_credentials_in(dir, &creds)
}

fn stored_api_url(api_url: &str) -> Option<String> {
    let api_url = crate::cloud::auth::normalize_api_url(api_url);
    (api_url != crate::cloud::client::DEFAULT_BASE_URL).then_some(api_url)
}

/// Remove and return any legacy per-service Query API key record for `service_id`.
/// Must not create `.clickhouse/` when no record exists, since that would mark cwd as a project root.
pub(crate) fn take_legacy_service_query_key(
    service_id: &str,
) -> CloudResult<Option<serde_json::Value>> {
    take_legacy_service_query_key_in(&init::local_dir()?, service_id)
}

fn take_legacy_service_query_key_in(
    dir: &Path,
    service_id: &str,
) -> CloudResult<Option<serde_json::Value>> {
    let path = dir.join(CREDENTIALS_FILE);
    let has_record = |creds: &Option<Credentials>| {
        creds
            .as_ref()
            .is_some_and(|creds| creds.service_query_keys.contains_key(service_id))
    };
    if !has_record(&load_credentials_from(&path)?) {
        return Ok(None);
    }
    let _lock = lock_credentials_mutation_in(dir)?;
    // Another process may have dropped the record before the lock was taken.
    let Some(mut creds) = load_credentials_from(&path)? else {
        return Ok(None);
    };
    let Some(record) = creds.service_query_keys.remove(service_id) else {
        return Ok(None);
    };
    save_credentials_in(dir, &creds)?;
    Ok(Some(record))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_no_key_directory_is_named_only_when_no_project_was_found() {
        let root = |kind| init::ProjectRoot {
            dir: PathBuf::from("/work/dir"),
            kind,
        };
        assert_eq!(
            no_key_search_dir_for(Ok(&root(init::ProjectRootKind::Unmarked))).as_deref(),
            Some("/work/dir")
        );
        for kind in [
            init::ProjectRootKind::Marked,
            init::ProjectRootKind::Override,
        ] {
            assert_eq!(no_key_search_dir_for(Ok(&root(kind))), None, "{kind:?}");
        }
        let unreadable = std::io::Error::from(std::io::ErrorKind::NotFound);
        assert_eq!(
            no_key_search_dir_for(Err(unreadable)).as_deref(),
            Some("this directory")
        );
    }

    #[test]
    fn a_grant_is_saved_with_its_key_and_dropped_by_any_other_key_write() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join(".clickhouse");
        let grant = crate::cloud::grant::AccessGrant {
            api_key: "issued".into(),
            key_id: "key-id".into(),
            organization_id: "org".into(),
            request_id: "request".into(),
            expires_at: Some("2026-11-19T09:58:23Z".into()),
            roles: vec![crate::cloud::grant::GrantedRole {
                id: "role-id".into(),
                name: Some("Service Admin".into()),
                policies: Some(vec![crate::cloud::grant::GrantPolicy {
                    effect: "ALLOW".into(),
                    permissions: vec!["control-plane:service:manage".into()],
                    resources: vec!["instance/*".into()],
                }]),
            }],
        };
        let saved = grant.clone();
        set_api_credentials_in(
            &dir,
            "issued".into(),
            "secret".into(),
            "https://api.clickhouse.cloud/v1",
            |creds| creds.access_grant = Some(saved),
        )
        .unwrap();
        let path = dir.join(CREDENTIALS_FILE);
        let loaded = load_credentials_from(&path).unwrap().unwrap();
        assert_eq!(loaded.access_grant.as_ref(), Some(&grant));
        assert_eq!(loaded.api_credentials(), Some(("issued", "secret")));
        let raw: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(raw["access_grant"]["roles"][0]["name"], "Service Admin");
        assert!(!raw["access_grant"].to_string().contains("secret"));

        set_api_credentials_in(
            &dir,
            "other".into(),
            "other-secret".into(),
            "https://api.clickhouse.cloud/v1",
            |_| {},
        )
        .unwrap();
        let loaded = load_credentials_from(&path).unwrap().unwrap();
        assert!(loaded.access_grant.is_none());
        assert!(
            !std::fs::read_to_string(&path)
                .unwrap()
                .contains("access_grant")
        );
    }

    #[test]
    fn a_file_without_a_grant_still_loads() {
        let creds: Credentials =
            serde_json::from_str(r#"{"api_key":"k","api_secret":"s"}"#).unwrap();
        assert_eq!(creds.api_credentials(), Some(("k", "s")));
        assert!(creds.access_grant.is_none());
    }

    #[test]
    fn only_a_non_prod_api_url_is_recorded() {
        for prod in [
            "https://api.clickhouse.cloud",
            "https://api.clickhouse.cloud/",
            "https://api.clickhouse.cloud/v1",
        ] {
            assert_eq!(stored_api_url(prod), None, "{prod}");
        }
        assert_eq!(
            stored_api_url("https://api.control-plane.clickhouse-dev.com").as_deref(),
            Some("https://api.control-plane.clickhouse-dev.com/v1")
        );
    }

    #[test]
    fn a_file_without_api_url_is_a_prod_key_and_stays_that_shape() {
        let creds: Credentials =
            serde_json::from_value(serde_json::json!({"api_key": "k", "api_secret": "s"})).unwrap();
        assert_eq!(creds.api_url, None);
        assert_eq!(creds.api_base_url(), crate::cloud::client::DEFAULT_BASE_URL);
        let written = serde_json::to_value(&creds).unwrap();
        assert!(written.get("api_url").is_none());

        let dev: Credentials = serde_json::from_value(serde_json::json!({
            "api_key": "k",
            "api_secret": "s",
            "api_url": "https://api.control-plane.clickhouse-dev.com/v1",
        }))
        .unwrap();
        assert_eq!(
            dev.api_base_url(),
            "https://api.control-plane.clickhouse-dev.com/v1"
        );
    }

    #[test]
    fn legacy_credentials_round_trip() {
        let raw = r#"{"api_key":"k","api_secret":"s"}"#;
        let creds: Credentials = serde_json::from_str(raw).unwrap();
        assert_eq!(creds.api_key.as_deref(), Some("k"));
        assert_eq!(creds.api_secret.as_deref(), Some("s"));
        assert!(creds.service_query_keys.is_empty());

        let written = serde_json::to_string(&creds).unwrap();
        assert!(written.contains("\"api_key\":\"k\""));
        assert!(!written.contains("service_query_keys"));
    }

    #[test]
    fn a_stored_query_key_record_survives_a_credential_write_untouched() {
        let raw = r#"{"api_key":"k","api_secret":"s","service_query_keys":{"svc-1":
            {"organization_id":"org-1","api_key_id":"key-1","key_id":"kid","key_secret":"sec",
            "pending_cleanup_api_key_ids":["key-0"],"service_name":"demo",
            "created_at":"2026-05-11T12:00:00Z","unknown":true}}}"#;
        let mut creds: Credentials = serde_json::from_str(raw).unwrap();
        let record = creds.service_query_keys["svc-1"].clone();
        creds.api_key = Some("k2".into());

        let back: Credentials =
            serde_json::from_str(&serde_json::to_string(&creds).unwrap()).unwrap();
        assert_eq!(back.service_query_keys["svc-1"], record);
        assert_eq!(back.api_key.as_deref(), Some("k2"));
    }

    #[test]
    fn replacing_the_key_pair_drops_the_claimable_organisation() {
        let raw = r#"{"api_key":"claim-key","api_secret":"claim-secret",
            "organization_id":"org-claimable","expires_at":"2026-12-31T23:59:59Z",
            "service_query_keys":{"svc-1":{"api_key_id":"key-1"}}}"#;
        let mut creds: Credentials = serde_json::from_str(raw).unwrap();
        creds.replace_api_key(
            "k2".into(),
            "s2".into(),
            crate::cloud::client::DEFAULT_BASE_URL,
        );

        assert_eq!(creds.api_credentials(), Some(("k2", "s2")));
        assert_eq!(creds.organization_id, None);
        assert_eq!(creds.expires_at, None);
        assert!(creds.service_query_keys.contains_key("svc-1"));
    }

    #[test]
    fn taking_a_legacy_query_key_creates_nothing_unless_a_record_exists() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join(".clickhouse");
        assert!(
            take_legacy_service_query_key_in(&dir, "svc-1")
                .unwrap()
                .is_none()
        );
        assert!(!dir.exists());

        std::fs::create_dir(&dir).unwrap();
        let other = serde_json::json!({
            "api_key": "k", "api_secret": "s",
            "service_query_keys": {"svc-2": {"key_id": "kid"}}
        });
        std::fs::write(dir.join(CREDENTIALS_FILE), other.to_string()).unwrap();
        assert!(
            take_legacy_service_query_key_in(&dir, "svc-1")
                .unwrap()
                .is_none()
        );
        assert!(!dir.join(CREDENTIALS_LOCK).exists());
        assert!(!dir.join(".gitignore").exists());

        let record = take_legacy_service_query_key_in(&dir, "svc-2").unwrap();
        assert_eq!(record, Some(serde_json::json!({"key_id": "kid"})));
        let left = load_credentials_from(&dir.join(CREDENTIALS_FILE))
            .unwrap()
            .unwrap();
        assert!(left.service_query_keys.is_empty());
        assert_eq!(left.api_credentials(), Some(("k", "s")));
        assert!(
            take_legacy_service_query_key_in(&dir, "svc-2")
                .unwrap()
                .is_none()
        );
    }

    #[cfg(feature = "experimental-claimable")]
    #[test]
    fn updating_the_claimable_expiry_keeps_every_other_field() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join(".clickhouse");
        std::fs::create_dir(&dir).unwrap();
        let saved = serde_json::json!({
            "api_key": "k", "api_secret": "s",
            "api_url": "https://api.control-plane.clickhouse-dev.com/v1",
            "organization_id": "org-1",
            "expires_at": "2026-12-31T23:59:59Z",
            "service_query_keys": {"svc-1": {"key_id": "kid"}}
        });
        std::fs::write(dir.join(CREDENTIALS_FILE), saved.to_string()).unwrap();
        let read = || -> serde_json::Value {
            serde_json::from_str(&std::fs::read_to_string(dir.join(CREDENTIALS_FILE)).unwrap())
                .unwrap()
        };

        let later: jiff::Timestamp = "2027-01-01T00:00:00Z".parse().unwrap();
        update_claimable_expiry_in(&dir, Some(later)).unwrap();
        let mut expected = saved.clone();
        expected["expires_at"] = "2027-01-01T00:00:00Z".into();
        assert_eq!(read(), expected);

        update_claimable_expiry_in(&dir, None).unwrap();
        expected.as_object_mut().unwrap().remove("expires_at");
        assert_eq!(read(), expected);
    }

    #[test]
    fn expires_at_round_trips_through_serde() {
        let ts: jiff::Timestamp = "2026-12-31T23:59:59Z".parse().unwrap();
        let creds = Credentials {
            api_key: Some("k".into()),
            api_secret: Some("s".into()),
            expires_at: Some(ts),
            ..Default::default()
        };
        let json = serde_json::to_string(&creds).unwrap();
        assert!(json.contains("expires_at"), "expires_at absent: {json}");
        let back: Credentials = serde_json::from_str(&json).unwrap();
        assert_eq!(back.expires_at, Some(ts));
    }

    #[test]
    fn absent_expires_at_is_omitted_from_serialized_output() {
        let creds = Credentials {
            api_key: Some("k".into()),
            api_secret: Some("s".into()),
            ..Default::default()
        };
        let json = serde_json::to_string(&creds).unwrap();
        assert!(!json.contains("expires_at"), "expires_at present: {json}");
    }

    #[cfg(feature = "experimental-claimable")]
    #[test]
    fn unclaimed_trial_requires_key_pair_org_id_and_expiry() {
        let ts: jiff::Timestamp = "2099-01-01T00:00:00Z".parse().unwrap();
        let full = Credentials {
            api_key: Some("k".into()),
            api_secret: Some("s".into()),
            organization_id: Some("org-1".into()),
            expires_at: Some(ts),
            ..Default::default()
        };
        assert_eq!(full.unclaimed_trial(), Some(("org-1", ts)));

        // Claimed (expires_at cleared) is no longer an unclaimed trial.
        let claimed = Credentials {
            expires_at: None,
            ..full
        };
        assert_eq!(claimed.unclaimed_trial(), None);

        // Missing org_id or empty org_id or missing key pair.
        assert_eq!(
            Credentials {
                api_key: Some("k".into()),
                api_secret: Some("s".into()),
                organization_id: None,
                expires_at: Some(ts),
                ..Default::default()
            }
            .unclaimed_trial(),
            None
        );
        assert_eq!(
            Credentials {
                api_key: Some("k".into()),
                api_secret: Some("s".into()),
                organization_id: Some(String::new()),
                expires_at: Some(ts),
                ..Default::default()
            }
            .unclaimed_trial(),
            None
        );
        assert_eq!(
            Credentials {
                api_key: Some("k".into()),
                api_secret: None,
                organization_id: Some("org-1".into()),
                expires_at: Some(ts),
                ..Default::default()
            }
            .unclaimed_trial(),
            None
        );
    }

    #[cfg(feature = "experimental-claimable")]
    #[test]
    fn trial_remaining_formats_hours_minutes_seconds_and_expired() {
        let now: jiff::Timestamp = "2026-12-15T12:00:00Z".parse().unwrap();
        let at = |s: &str| s.parse::<jiff::Timestamp>().unwrap();

        assert_eq!(
            trial_remaining(at("2026-12-17T11:12:30Z"), now),
            TrialRemaining {
                human: "47h 12m".into(),
                seconds: 47 * 3600 + 12 * 60 + 30,
            }
        );
        assert_eq!(
            trial_remaining(at("2026-12-17T12:00:00Z"), now),
            TrialRemaining {
                human: "48h".into(),
                seconds: 48 * 3600,
            }
        );
        assert_eq!(
            trial_remaining(at("2026-12-15T12:52:00Z"), now),
            TrialRemaining {
                human: "52m".into(),
                seconds: 52 * 60,
            }
        );
        assert_eq!(
            trial_remaining(at("2026-12-15T12:00:45Z"), now),
            TrialRemaining {
                human: "45s".into(),
                seconds: 45,
            }
        );
        assert_eq!(
            trial_remaining(at("2026-12-15T12:00:00Z"), now),
            TrialRemaining {
                human: "expired".into(),
                seconds: 0,
            }
        );
        assert_eq!(
            trial_remaining(at("2026-12-15T11:00:00Z"), now),
            TrialRemaining {
                human: "expired".into(),
                seconds: 0,
            }
        );
    }
}

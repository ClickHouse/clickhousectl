//! Project-local pinned Cloud context (`.clickhouse/context.json`), set by `cloud use`.
//! Pins are gitignored per checkout, hold IDs only, and are scoped to the API URL they
//! were set against. A service pin needs an org pin; re-pinning another org clears them.

use super::permissions::{
    CLICKHOUSE_BY_NAME, Conditional, Declaration as Permission, POSTGRES_BY_NAME,
};
use crate::cloud::client::{CloudClient, CloudError, Result as CloudResult};
use crate::failure::{ApiFailure, FailureKind};
use clap::Args;
use clap::builder::NonEmptyStringValueParser;
use clickhouse_cloud_api::meta::operations as op;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

// Showing or clearing pins makes no call; pinning verifies each pinned resource first.
pub(super) const PERMISSIONS: &[Permission] = &[Permission::api("use", &[])
    .when(&[
        Conditional::new("With an --org ID", &[&op::ORGANIZATION_GET]).when_any_flag(&["org"]),
        Conditional::new("When --org is a name", &[&op::ORGANIZATION_GET_LIST]).when_name("org"),
        Conditional::new("With a --clickhouse ID", &[&op::INSTANCE_GET])
            .when_any_flag(&["clickhouse"]),
        CLICKHOUSE_BY_NAME,
        Conditional::new("With a --postgres ID", &[&op::POSTGRES_SERVICE_GET])
            .when_any_flag(&["postgres"]),
        POSTGRES_BY_NAME,
    ])
    .unscoped()];

const CONTEXT_FILE: &str = "context.json";
/// Format schema version; bump only on breaking changes (unknown keys are preserved via `Context::other`).
const CONTEXT_VERSION: u32 = 1;

#[derive(Args)]
pub struct UseArgs {
    /// Pin a ClickHouse service by ID or exact name
    #[arg(
        long,
        value_name = "ID_OR_NAME",
        value_parser = NonEmptyStringValueParser::new(),
        conflicts_with = "clear",
        display_order = 1
    )]
    pub clickhouse: Option<String>,

    /// Pin a Postgres service by ID or exact name
    #[arg(
        long,
        value_name = "ID_OR_NAME",
        value_parser = NonEmptyStringValueParser::new(),
        conflicts_with = "clear",
        display_order = 2
    )]
    pub postgres: Option<String>,

    /// Remove every pin, or only SLOT and the pins under it
    #[arg(long, value_enum, value_name = "SLOT", display_order = 3)]
    pub clear: Option<Option<PinSlot>>,
}

impl UseArgs {
    /// No service to pin: with no `--org` either, the command only shows or clears.
    pub(crate) fn pins_no_service(&self) -> bool {
        self.clickhouse.is_none() && self.postgres.is_none()
    }
}

/// One pinnable slot of `context.json`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, clap::ValueEnum)]
#[serde(rename_all = "lowercase")]
pub enum PinSlot {
    Org,
    Clickhouse,
    Postgres,
}

impl PinSlot {
    const ALL: [PinSlot; 3] = [PinSlot::Org, PinSlot::Clickhouse, PinSlot::Postgres];

    pub(crate) const fn noun(self) -> &'static str {
        match self {
            Self::Org => "organization",
            Self::Clickhouse => "ClickHouse service",
            Self::Postgres => "Postgres service",
        }
    }

    const fn label(self) -> &'static str {
        match self {
            Self::Org => "Organization",
            Self::Clickhouse => "ClickHouse service",
            Self::Postgres => "Postgres service",
        }
    }

    /// The selector flag that both pins this slot and overrides it on a command.
    pub(crate) const fn flag(self) -> &'static str {
        match self {
            Self::Org => "org",
            Self::Clickhouse => "clickhouse",
            Self::Postgres => "postgres",
        }
    }

    /// Clearing a slot clears these too.
    const fn with_children(self) -> &'static [PinSlot] {
        match self {
            Self::Org => &Self::ALL,
            Self::Clickhouse => &[Self::Clickhouse],
            Self::Postgres => &[Self::Postgres],
        }
    }

    /// `cloud use --clear` argument that removes this slot.
    const fn clear_argument(self) -> &'static str {
        match self {
            Self::Org => "",
            Self::Clickhouse => " clickhouse",
            Self::Postgres => " postgres",
        }
    }
}

/// A pinned resource. Unknown keys are dropped, so the `name` v0.6.1 stored for the
/// organization disappears on the next write.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct PinnedId {
    id: String,
}

/// A pinned Postgres service. Keys this version does not know (a newer version's
/// `branch`) survive an unrelated rewrite; re-pinning the service starts afresh.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct PinnedPostgres {
    id: String,
    #[serde(flatten)]
    other: serde_json::Map<String, serde_json::Value>,
}

#[derive(Debug, Serialize, Deserialize)]
struct Context {
    #[serde(default = "current_version")]
    version: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    api_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    org: Option<PinnedId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    clickhouse: Option<PinnedId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    postgres: Option<PinnedPostgres>,
    /// Preserves unknown keys written by other versions across read-modify-write.
    #[serde(flatten)]
    other: serde_json::Map<String, serde_json::Value>,
}

fn current_version() -> u32 {
    CONTEXT_VERSION
}

impl Default for Context {
    fn default() -> Self {
        Self {
            version: CONTEXT_VERSION,
            api_url: None,
            org: None,
            clickhouse: None,
            postgres: None,
            other: serde_json::Map::new(),
        }
    }
}

impl Context {
    fn api_base_url(&self) -> String {
        self.api_url
            .as_deref()
            .map(crate::cloud::auth::normalize_api_url)
            .unwrap_or_else(|| crate::cloud::client::DEFAULT_BASE_URL.to_string())
    }

    fn get(&self, slot: PinSlot) -> Option<&str> {
        match slot {
            PinSlot::Org => self.org.as_ref().map(|pin| pin.id.as_str()),
            PinSlot::Clickhouse => self.clickhouse.as_ref().map(|pin| pin.id.as_str()),
            PinSlot::Postgres => self.postgres.as_ref().map(|pin| pin.id.as_str()),
        }
    }

    fn take(&mut self, slot: PinSlot) -> Option<String> {
        match slot {
            PinSlot::Org => self.org.take().map(|pin| pin.id),
            PinSlot::Clickhouse => self.clickhouse.take().map(|pin| pin.id),
            PinSlot::Postgres => self.postgres.take().map(|pin| pin.id),
        }
    }

    fn has_pins(&self) -> bool {
        PinSlot::ALL.iter().any(|slot| self.get(*slot).is_some())
    }

    /// Record `change` for `api_url`, returning the pins it displaced: pinning another
    /// org (or the same one for another API) clears service pins not set alongside it.
    fn apply(&mut self, api_url: &str, change: &PinChange) -> Vec<(PinSlot, String)> {
        let api_url = crate::cloud::auth::normalize_api_url(api_url);
        let mut cleared = Vec::new();
        if let Some(org) = &change.org {
            let same_org = self.api_base_url() == api_url
                && self
                    .get(PinSlot::Org)
                    .is_some_and(|id| id.eq_ignore_ascii_case(org));
            if !same_org {
                for child in [PinSlot::Clickhouse, PinSlot::Postgres] {
                    if change.get(child).is_none()
                        && let Some(id) = self.take(child)
                    {
                        cleared.push((child, id));
                    }
                }
            }
            self.org = Some(PinnedId { id: org.clone() });
        }
        self.api_url = Some(api_url);
        if let Some(id) = &change.clickhouse {
            self.clickhouse = Some(PinnedId { id: id.clone() });
        }
        if let Some(id) = &change.postgres {
            self.postgres = Some(PinnedPostgres {
                id: id.clone(),
                other: serde_json::Map::new(),
            });
        }
        cleared
    }
}

/// Verified IDs `cloud use` is about to pin.
#[derive(Debug, Default)]
struct PinChange {
    org: Option<String>,
    clickhouse: Option<String>,
    postgres: Option<String>,
}

impl PinChange {
    fn get(&self, slot: PinSlot) -> Option<&str> {
        match slot {
            PinSlot::Org => self.org.as_deref(),
            PinSlot::Clickhouse => self.clickhouse.as_deref(),
            PinSlot::Postgres => self.postgres.as_deref(),
        }
    }
}

/// The pins that apply to the API a command runs against.
#[derive(Debug, Clone)]
pub(crate) struct ProjectPins {
    org: Option<String>,
    clickhouse: Option<String>,
    postgres: Option<String>,
    path: PathBuf,
}

impl ProjectPins {
    pub(crate) fn get(&self, slot: PinSlot) -> Option<&str> {
        match slot {
            PinSlot::Org => self.org.as_deref(),
            PinSlot::Clickhouse => self.clickhouse.as_deref(),
            PinSlot::Postgres => self.postgres.as_deref(),
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
enum PinLookup {
    Unset,
    Applies,
    OtherApi { pinned_api: String },
}

fn lookup(context: &Context, base_url: &str) -> PinLookup {
    let pinned_api = context.api_base_url();
    if !context.has_pins() {
        PinLookup::Unset
    } else if pinned_api != crate::cloud::auth::normalize_api_url(base_url) {
        PinLookup::OtherApi { pinned_api }
    } else {
        PinLookup::Applies
    }
}

/// The pins in `dir` that apply to `base_url`, warning on stderr when a file is ignored.
pub(crate) fn project_pins(dir: &Path, base_url: &str) -> CloudResult<Option<ProjectPins>> {
    let path = context_path(dir);
    let context = match load(dir)? {
        Stored::Missing => return Ok(None),
        Stored::Newer { version } => {
            warn_newer(&path, version);
            return Ok(None);
        }
        Stored::Current(context) => *context,
    };
    match lookup(&context, base_url) {
        PinLookup::Unset => Ok(None),
        PinLookup::OtherApi { pinned_api } => {
            eprintln!(
                "warning: ignoring the pins in {}: they were set for {pinned_api}, \
                 but this command uses {}",
                display_path(&path),
                crate::cloud::auth::normalize_api_url(base_url),
            );
            Ok(None)
        }
        PinLookup::Applies => Ok(Some(ProjectPins {
            org: context.get(PinSlot::Org).map(str::to_string),
            clickhouse: context.get(PinSlot::Clickhouse).map(str::to_string),
            postgres: context.get(PinSlot::Postgres).map(str::to_string),
            path,
        })),
    }
}

pub(crate) fn note_pin_used(slot: PinSlot, id: &str, pins: &ProjectPins) {
    eprintln!(
        "Using {} {id} pinned in {}",
        slot.noun(),
        display_path(&pins.path)
    );
}

/// Annotate `error` with the pin `id` came from and how to change it, preserving kind,
/// failure, and details.
pub(crate) fn stale_pin_error(
    error: CloudError,
    slot: PinSlot,
    id: &str,
    pins: &ProjectPins,
) -> CloudError {
    let message = format!(
        "{}\n{} {id} comes from the pin in {}. Unpin it with \
         `clickhousectl cloud use --clear{}`, or pin another with \
         `clickhousectl cloud use --{} <ID_OR_NAME>`.",
        error.message,
        slot.label(),
        display_path(&pins.path),
        slot.clear_argument(),
        slot.flag(),
    );
    let details = error.details.map(|mut details| {
        details.message = message.clone();
        details
    });
    CloudError {
        message,
        details,
        ..error
    }
}

fn context_path(dir: &Path) -> PathBuf {
    dir.join(CONTEXT_FILE)
}

fn display_path(path: &Path) -> String {
    std::env::current_dir()
        .and_then(|cwd| cwd.canonicalize())
        .ok()
        .and_then(|cwd| path.strip_prefix(cwd).ok().map(Path::to_path_buf))
        .unwrap_or_else(|| path.to_path_buf())
        .display()
        .to_string()
}

fn read(path: &Path) -> CloudResult<Option<String>> {
    match std::fs::read_to_string(path) {
        Ok(data) => Ok(Some(data)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(
            CloudError::new(format!("failed to read {}: {error}", path.display()))
                .with_failure(ApiFailure::new(FailureKind::Io)),
        ),
    }
}

fn parse(path: &Path, data: &str) -> CloudResult<Context> {
    serde_json::from_str(data).map_err(|error| {
        CloudError::new(format!(
            "failed to parse {}: {error}. Fix the file, or remove it with \
             `clickhousectl cloud use --clear`.",
            path.display()
        ))
        .with_failure(ApiFailure::new(FailureKind::Other))
    })
}

/// Peek `version` before full deserialization so an unreadable newer format is still recognized.
fn newer_version(data: &str) -> Option<u64> {
    #[derive(Deserialize)]
    struct Header {
        version: Option<serde_json::Value>,
    }
    let version = serde_json::from_str::<Header>(data)
        .ok()?
        .version?
        .as_u64()?;
    (version > u64::from(CONTEXT_VERSION)).then_some(version)
}

fn newer_reason(version: u64) -> String {
    format!(
        "written by a newer clickhousectl (format version {version}, this one understands \
         {CONTEXT_VERSION})"
    )
}

fn warn_newer(path: &Path, version: u64) {
    eprintln!(
        "warning: ignoring the pins in {}: it was {}; upgrade clickhousectl to use them",
        display_path(path),
        newer_reason(version)
    );
}

fn newer_error(path: &Path, version: u64) -> CloudError {
    CloudError::new(format!(
        "{} was {}; upgrade clickhousectl to change it",
        display_path(path),
        newer_reason(version)
    ))
    .with_failure(ApiFailure::new(FailureKind::Other))
}

#[derive(Debug)]
enum Stored {
    Missing,
    Newer { version: u64 },
    Current(Box<Context>),
}

fn load(dir: &Path) -> CloudResult<Stored> {
    let path = context_path(dir);
    let Some(data) = read(&path)? else {
        return Ok(Stored::Missing);
    };
    if let Some(version) = newer_version(&data) {
        return Ok(Stored::Newer { version });
    }
    parse(&path, &data).map(|context| Stored::Current(Box::new(context)))
}

/// The stored context to modify, refusing a newer format version.
fn load_for_update(dir: &Path) -> CloudResult<Context> {
    match load(dir)? {
        Stored::Missing => Ok(Context::default()),
        Stored::Newer { version } => Err(newer_error(&context_path(dir), version)),
        Stored::Current(context) => Ok(*context),
    }
}

fn write(dir: &Path, context: &Context) -> CloudResult<()> {
    crate::cloud::credentials::ensure_dir(dir)?;
    let json = serde_json::to_string_pretty(context)?;
    crate::paths::atomic_write(&context_path(dir), json.as_bytes(), 0o644)?;
    Ok(())
}

fn remove(path: &Path) -> CloudResult<()> {
    match std::fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.into()),
    }
}

fn save(dir: &Path, api_url: &str, change: &PinChange) -> CloudResult<Vec<(PinSlot, String)>> {
    let mut context = load_for_update(dir)?;
    let cleared = context.apply(api_url, change);
    write(dir, &context)?;
    Ok(cleared)
}

/// Fail now if `save_org_in` could not update the context file in `dir`: one that does
/// not parse or is in a newer format. `cloud trial start` checks before creating anything.
#[cfg(feature = "experimental-claimable")]
pub(crate) fn check_updatable(dir: &Path) -> CloudResult<()> {
    load_for_update(dir).map(|_| ())
}

/// Pin the organization `cloud trial start` created for `api_url` in `dir`, keeping any
/// other keys in the file; service pins of a previous organization are cleared.
#[cfg(feature = "experimental-claimable")]
pub(crate) fn save_org_in(dir: &Path, api_url: &str, org_id: &str) -> CloudResult<()> {
    let change = PinChange {
        org: Some(org_id.to_string()),
        ..PinChange::default()
    };
    save(dir, api_url, &change).map(|_| ())
}

/// Remove `slot` (every slot when `None`) and the pins under it, returning what was
/// removed. Deletes the file once nothing is left in it; a file that does not parse is
/// deleted by a full clear, but a newer format version is always refused.
fn clear(dir: &Path, slot: Option<PinSlot>) -> CloudResult<(Vec<(PinSlot, String)>, Context)> {
    let path = context_path(dir);
    let Some(data) = read(&path)? else {
        return Ok((Vec::new(), Context::default()));
    };
    if let Some(version) = newer_version(&data) {
        return Err(newer_error(&path, version));
    }
    let slots = slot.map_or(&PinSlot::ALL[..], PinSlot::with_children);
    let mut context = match parse(&path, &data) {
        Ok(context) => context,
        Err(_) if slots.contains(&PinSlot::Org) => {
            remove(&path)?;
            return Ok((Vec::new(), Context::default()));
        }
        Err(error) => return Err(error),
    };
    let removed: Vec<_> = slots
        .iter()
        .filter_map(|slot| context.take(*slot).map(|id| (*slot, id)))
        .collect();
    if !context.has_pins() && context.other.is_empty() {
        remove(&path)?;
    } else if !removed.is_empty() {
        write(dir, &context)?;
    }
    Ok((removed, context))
}

#[derive(Serialize)]
struct PinView<'a> {
    id: &'a str,
}

#[derive(Serialize)]
struct UseOutput<'a> {
    org: Option<PinView<'a>>,
    clickhouse: Option<PinView<'a>>,
    postgres: Option<PinView<'a>>,
    api_url: Option<String>,
    path: String,
    /// Slots this invocation removed.
    #[serde(skip_serializing_if = "Option::is_none")]
    cleared: Option<Vec<PinSlot>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    newer_format_version: Option<u64>,
}

impl<'a> UseOutput<'a> {
    fn new(context: Option<&'a Context>, path: String) -> Self {
        let view = |slot| context.and_then(|context| context.get(slot).map(|id| PinView { id }));
        Self {
            org: view(PinSlot::Org),
            clickhouse: view(PinSlot::Clickhouse),
            postgres: view(PinSlot::Postgres),
            api_url: context
                .filter(|context| context.has_pins())
                .map(Context::api_base_url),
            path,
            cleared: None,
            newer_format_version: None,
        }
    }

    fn cleared(mut self, removed: &[(PinSlot, String)]) -> Self {
        self.cleared = Some(removed.iter().map(|(slot, _)| *slot).collect());
        self
    }
}

fn describe(pins: &[(PinSlot, String)]) -> String {
    pins.iter()
        .map(|(slot, id)| format!("{} {id}", slot.noun()))
        .collect::<Vec<_>>()
        .join(", ")
}

/// Show or clear pins: neither needs credentials or the network.
pub(super) fn run_local(args: &UseArgs, json: bool) -> CloudResult<()> {
    let dir = crate::init::local_dir()?;
    let path = display_path(&context_path(&dir));
    if let Some(slot) = args.clear {
        let (removed, context) = clear(&dir, slot)?;
        if json {
            let output = UseOutput::new(Some(&context), path).cleared(&removed);
            println!("{}", serde_json::to_string_pretty(&output)?);
        } else if removed.is_empty() {
            println!("Nothing to unpin");
        } else {
            println!("Unpinned {}", describe(&removed));
        }
        return Ok(());
    }

    let (context, newer) = match load(&dir)? {
        Stored::Missing => (None, None),
        Stored::Newer { version } => (None, Some(version)),
        Stored::Current(context) => (Some(*context), None),
    };
    if json {
        if let Some(version) = newer {
            warn_newer(&context_path(&dir), version);
        }
        let output = UseOutput {
            newer_format_version: newer,
            ..UseOutput::new(context.as_ref(), path)
        };
        println!("{}", serde_json::to_string_pretty(&output)?);
    } else if let Some(version) = newer {
        println!(
            "No usable pins: {path} was {}. Upgrade clickhousectl to use or change them.",
            newer_reason(version)
        );
    } else if let Some(context) = context.as_ref().filter(|context| context.has_pins()) {
        for slot in PinSlot::ALL {
            println!(
                "{}: {}",
                slot.label(),
                context.get(slot).unwrap_or("not pinned")
            );
        }
        println!("API: {}", context.api_base_url());
        println!("Pinned in: {path}");
    } else {
        println!(
            "Nothing pinned. Pin an organization with \
             `clickhousectl cloud use --org <ID_OR_NAME>`."
        );
    }
    Ok(())
}

/// Reject pinning into `~/.clickhouse/`, which is global and would affect every non-project directory.
fn pin_dir() -> CloudResult<PathBuf> {
    project_state_dir("use")
}

/// The project's `.clickhouse/` for `cloud <command>` to write project state into,
/// refusing the home directory, whose `.clickhouse/` is global.
pub(crate) fn project_state_dir(command: &str) -> CloudResult<PathBuf> {
    if crate::init::project_root_is_home()? {
        return Err(CloudError::usage(format!(
            "the current directory is the home directory, whose .clickhouse/ is global, \
             not a project; run `clickhousectl cloud {command}` inside a project directory or set \
             CLICKHOUSECTL_PROJECT_DIR"
        ))
        .with_failure(ApiFailure::new(FailureKind::Other)));
    }
    Ok(crate::init::local_dir()?)
}

/// `cloud use --clickhouse/--postgres` without `--org` needs an org pin for this API;
/// `pinned_api` is the API an existing org pin was set for instead.
fn org_pin_required(args: &UseArgs, pinned_api: Option<&str>) -> CloudError {
    let mut command = String::from("clickhousectl cloud use --org <ID_OR_NAME>");
    for (flag, value) in [
        ("clickhouse", &args.clickhouse),
        ("postgres", &args.postgres),
    ] {
        if let Some(value) = value {
            command.push_str(&format!(" --{flag} {value}"));
        }
    }
    let reason = match pinned_api {
        Some(pinned_api) => format!(
            "pinning a service needs an organization pin for this API, but the pinned \
             organization is for {pinned_api}: pin one for this API first"
        ),
        None => "pinning a service needs an organization pin: pin one first".to_string(),
    };
    CloudError::usage(format!("{reason}, or in the same command: `{command}`"))
        .with_failure(ApiFailure::new(FailureKind::Other))
}

/// The organization `--org` names, confirmed to exist.
async fn verified_org(client: &CloudClient, value: &str) -> CloudResult<String> {
    if !crate::cloud::selectors::ORG.is_id(value) {
        return client.resolve_organization_id().await;
    }
    let organization = client.get_organization(value).await?;
    Ok(organization
        .id
        .map_or_else(|| value.to_string(), |id| id.to_string()))
}

pub(super) async fn run(client: &CloudClient, args: UseArgs, json: bool) -> CloudResult<()> {
    if client.org_selector().is_none() && args.pins_no_service() {
        return run_local(&args, json);
    }
    // Refused before any request: there is nowhere to keep the pin.
    let dir = pin_dir()?;
    let stored = load_for_update(&dir)?;
    let api_url = crate::cloud::auth::normalize_api_url(client.base_url());
    let (org, org_change) = match client.org_selector() {
        Some(value) => {
            let id = verified_org(client, value).await?;
            (id.clone(), Some(id))
        }
        None => match stored.get(PinSlot::Org) {
            Some(id) if stored.api_base_url() == api_url => (id.to_string(), None),
            Some(_) => return Err(org_pin_required(&args, Some(&stored.api_base_url()))),
            None => return Err(org_pin_required(&args, None)),
        },
    };
    let mut change = PinChange {
        org: org_change,
        ..PinChange::default()
    };
    use crate::cloud::selectors::ServiceKind;
    if let Some(value) = &args.clickhouse {
        change.clickhouse = Some(ServiceKind::ClickHouse.verify(client, &org, value).await?);
    }
    if let Some(value) = &args.postgres {
        change.postgres = Some(ServiceKind::Postgres.verify(client, &org, value).await?);
    }

    let cleared = save(&dir, client.base_url(), &change)?;
    let context = load_for_update(&dir)?;
    let path = display_path(&context_path(&dir));
    if json {
        let output = UseOutput::new(Some(&context), path).cleared(&cleared);
        println!("{}", serde_json::to_string_pretty(&output)?);
    } else {
        let pinned: Vec<_> = PinSlot::ALL
            .into_iter()
            .filter_map(|slot| change.get(slot).map(|id| (slot, id.to_string())))
            .collect();
        println!("Pinned {} for this project ({path})", describe(&pinned));
        if !cleared.is_empty() {
            println!(
                "Unpinned {}: it belongs to the previous organization",
                describe(&cleared)
            );
        }
    }
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    const API: &str = "https://api.clickhouse.cloud";

    /// Pin `org` (and optionally services) in `dir` for `api_url`.
    pub(crate) fn pin(dir: &Path, api_url: &str, org: &str) {
        save(
            dir,
            api_url,
            &PinChange {
                org: Some(org.into()),
                ..PinChange::default()
            },
        )
        .unwrap();
    }

    pub(crate) fn pin_service(dir: &Path, api_url: &str, slot: PinSlot, id: &str) {
        let mut change = PinChange::default();
        match slot {
            PinSlot::Org => change.org = Some(id.into()),
            PinSlot::Clickhouse => change.clickhouse = Some(id.into()),
            PinSlot::Postgres => change.postgres = Some(id.into()),
        }
        save(dir, api_url, &change).unwrap();
    }

    fn stored(dir: &Path) -> serde_json::Value {
        serde_json::from_str(&std::fs::read_to_string(context_path(dir)).unwrap()).unwrap()
    }

    fn all(org: &str, clickhouse: &str, postgres: &str) -> PinChange {
        PinChange {
            org: Some(org.into()),
            clickhouse: Some(clickhouse.into()),
            postgres: Some(postgres.into()),
        }
    }

    #[test]
    fn pinning_creates_a_gitignored_file_of_ids_and_clearing_removes_it_idempotently() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join(".clickhouse");
        assert!(matches!(load(&dir).unwrap(), Stored::Missing));

        save(&dir, API, &all("org-1", "ch-1", "pg-1")).unwrap();
        assert_eq!(
            std::fs::read_to_string(dir.join(".gitignore")).unwrap(),
            "*\n"
        );
        assert_eq!(
            stored(&dir),
            serde_json::json!({
                "version": 1,
                "api_url": "https://api.clickhouse.cloud/v1",
                "org": {"id": "org-1"},
                "clickhouse": {"id": "ch-1"},
                "postgres": {"id": "pg-1"},
            })
        );

        let (removed, _) = clear(&dir, None).unwrap();
        assert_eq!(
            removed,
            [
                (PinSlot::Org, "org-1".into()),
                (PinSlot::Clickhouse, "ch-1".into()),
                (PinSlot::Postgres, "pg-1".into())
            ]
        );
        assert!(!context_path(&dir).exists());
        assert!(clear(&dir, None).unwrap().0.is_empty());
    }

    #[test]
    fn a_v0_6_1_file_loads_and_drops_the_org_name_on_the_next_write() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        std::fs::write(
            context_path(dir),
            r#"{"version": 1, "api_url": "https://api.clickhouse.cloud/v1",
                "org": {"id": "org-1", "name": "acme"}}"#,
        )
        .unwrap();
        let pins = project_pins(dir, API).unwrap().unwrap();
        assert_eq!(pins.get(PinSlot::Org), Some("org-1"));

        pin_service(dir, API, PinSlot::Clickhouse, "ch-1");
        let written = stored(dir);
        assert_eq!(written["org"], serde_json::json!({"id": "org-1"}));
        assert_eq!(written["clickhouse"], serde_json::json!({"id": "ch-1"}));
    }

    #[test]
    fn pinning_another_org_clears_services_unless_they_are_set_with_it() {
        let mut context = Context::default();
        assert!(context.apply(API, &all("org-1", "ch-1", "pg-1")).is_empty());

        let same_org = PinChange {
            org: Some("ORG-1".into()),
            ..PinChange::default()
        };
        assert!(context.apply(API, &same_org).is_empty());
        assert_eq!(context.get(PinSlot::Clickhouse), Some("ch-1"));

        let other_org = PinChange {
            org: Some("org-2".into()),
            postgres: Some("pg-2".into()),
            ..PinChange::default()
        };
        assert_eq!(
            context.apply(API, &other_org),
            [(PinSlot::Clickhouse, "ch-1".to_string())]
        );
        assert_eq!(context.get(PinSlot::Org), Some("org-2"));
        assert_eq!(context.get(PinSlot::Clickhouse), None);
        assert_eq!(context.get(PinSlot::Postgres), Some("pg-2"));

        // The same org ID pinned for another API is a different pin.
        let elsewhere = PinChange {
            org: Some("org-2".into()),
            ..PinChange::default()
        };
        assert_eq!(
            context.apply("https://api.control-plane.clickhouse-dev.com", &elsewhere),
            [(PinSlot::Postgres, "pg-2".to_string())]
        );
    }

    #[test]
    fn clearing_one_slot_keeps_the_others_and_clearing_org_clears_everything() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        save(dir, API, &all("org-1", "ch-1", "pg-1")).unwrap();

        let (removed, left) = clear(dir, Some(PinSlot::Clickhouse)).unwrap();
        assert_eq!(removed, [(PinSlot::Clickhouse, "ch-1".to_string())]);
        assert_eq!(left.get(PinSlot::Org), Some("org-1"));
        assert!(stored(dir).get("clickhouse").is_none());
        assert_eq!(stored(dir)["postgres"]["id"], "pg-1");
        assert!(clear(dir, Some(PinSlot::Clickhouse)).unwrap().0.is_empty());

        let (removed, _) = clear(dir, Some(PinSlot::Org)).unwrap();
        assert_eq!(
            removed,
            [
                (PinSlot::Org, "org-1".to_string()),
                (PinSlot::Postgres, "pg-1".to_string())
            ]
        );
        assert!(!context_path(dir).exists());
    }

    #[test]
    fn unknown_keys_survive_rewrites_and_re_pinning_postgres_starts_afresh() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        let branch = serde_json::json!({"id": "branch-1"});
        let service = serde_json::json!({"id": "svc-1"});
        std::fs::write(
            context_path(dir),
            serde_json::json!({
                "version": 1,
                "org": {"id": "org-1"},
                "postgres": {"id": "pg-1", "branch": branch},
                "future": service,
            })
            .to_string(),
        )
        .unwrap();

        pin_service(dir, API, PinSlot::Clickhouse, "ch-1");
        assert_eq!(stored(dir)["postgres"]["branch"], branch);
        assert_eq!(stored(dir)["future"], service);

        pin_service(dir, API, PinSlot::Postgres, "pg-2");
        assert_eq!(stored(dir)["postgres"], serde_json::json!({"id": "pg-2"}));

        clear(dir, None).unwrap();
        let left = stored(dir);
        assert_eq!(left["future"], service);
        assert!(left.get("org").is_none());
        assert!(left.get("postgres").is_none());
    }

    #[test]
    fn an_unparsable_file_is_an_error_naming_it_and_only_a_full_clear_removes_it() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        std::fs::write(context_path(dir), "{not json").unwrap();
        let error = load(dir).unwrap_err();
        assert!(
            error
                .message
                .contains(&context_path(dir).display().to_string())
        );
        assert!(error.message.contains("cloud use --clear"));
        assert!(clear(dir, Some(PinSlot::Postgres)).is_err());
        assert!(context_path(dir).exists());
        assert!(clear(dir, None).unwrap().0.is_empty());
        assert!(!context_path(dir).exists());
    }

    const NEWER: &str = r#"{"version": 2, "org": ["a", "shape", "v1", "cannot", "read"]}"#;

    #[test]
    fn a_newer_format_is_ignored_on_lookup_without_an_error() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        std::fs::write(context_path(dir), NEWER).unwrap();
        assert!(matches!(load(dir).unwrap(), Stored::Newer { version: 2 }));
        assert!(project_pins(dir, API).unwrap().is_none());
    }

    #[test]
    fn pinning_and_clearing_refuse_a_newer_format_and_leave_it_untouched() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        std::fs::write(context_path(dir), NEWER).unwrap();
        for error in [
            save(dir, API, &all("org-1", "ch-1", "pg-1")).unwrap_err(),
            clear(dir, None).unwrap_err(),
            clear(dir, Some(PinSlot::Clickhouse)).unwrap_err(),
        ] {
            for identifier in [
                "newer clickhousectl",
                "format version 2",
                "upgrade clickhousectl",
            ] {
                assert!(error.message.contains(identifier), "{}", error.message);
            }
        }
        assert_eq!(std::fs::read_to_string(context_path(dir)).unwrap(), NEWER);
    }

    #[test]
    fn a_broken_file_of_this_format_or_no_readable_version_is_still_cleared() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        for broken in [
            r#"{"version": 1, "org": "not an object"}"#,
            r#"{"clickhouse": {"name": "no id"}}"#,
            r#"{"version": 2, "org""#,
        ] {
            std::fs::write(context_path(dir), broken).unwrap();
            assert!(load(dir).is_err(), "{broken}");
            assert!(clear(dir, None).unwrap().0.is_empty(), "{broken}");
            assert!(!context_path(dir).exists(), "{broken}");
        }
    }

    #[test]
    fn pins_apply_only_to_the_api_they_were_set_against() {
        let context = |api_url: Option<&str>| Context {
            api_url: api_url.map(str::to_string),
            clickhouse: Some(PinnedId { id: "ch-1".into() }),
            ..Context::default()
        };
        for (pinned, client) in [
            (Some("https://api.clickhouse.cloud/v1"), API),
            (None, "https://api.clickhouse.cloud/v1/"),
        ] {
            assert_eq!(lookup(&context(pinned), client), PinLookup::Applies);
        }
        assert_eq!(
            lookup(
                &context(None),
                "https://api.control-plane.clickhouse-dev.com"
            ),
            PinLookup::OtherApi {
                pinned_api: "https://api.clickhouse.cloud/v1".into()
            }
        );
        assert_eq!(lookup(&Context::default(), API), PinLookup::Unset);
    }

    fn parse_use(args: &[&str]) -> Result<UseArgs, clap::Error> {
        use clap::Parser;
        let argv = ["chctl", "cloud", "use"]
            .into_iter()
            .chain(args.iter().copied());
        let cli = crate::cli::Cli::try_parse_from(argv)?;
        let crate::cli::Commands::Cloud(cloud) = cli.command else {
            panic!("cloud")
        };
        let crate::cloud::cli::CloudCommands::Use(args) = cloud.command else {
            panic!("use")
        };
        Ok(args)
    }

    #[test]
    fn use_clear_takes_an_optional_slot_and_conflicts_with_service_pins() {
        use clap::error::ErrorKind;
        assert_eq!(parse_use(&["--clear"]).unwrap().clear, Some(None));
        assert_eq!(parse_use(&[]).unwrap().clear, None);
        for slot in [PinSlot::Org, PinSlot::Clickhouse, PinSlot::Postgres] {
            let args = parse_use(&["--clear", slot.flag(), "--json"]).unwrap();
            assert_eq!(args.clear, Some(Some(slot)));
        }
        let both = parse_use(&["--clickhouse", "analytics", "--postgres", "app-db"]).unwrap();
        assert_eq!(both.clickhouse.as_deref(), Some("analytics"));
        assert_eq!(both.postgres.as_deref(), Some("app-db"));
        assert!(!both.pins_no_service());
        for (args, kind) in [
            (&["--clear", "branch"][..], ErrorKind::InvalidValue),
            (
                &["--clear", "--clickhouse", "x"],
                ErrorKind::ArgumentConflict,
            ),
            (
                &["--postgres", "x", "--clear", "org"],
                ErrorKind::ArgumentConflict,
            ),
        ] {
            assert_eq!(parse_use(args).err().unwrap().kind(), kind, "{args:?}");
        }
    }

    #[test]
    fn the_org_pin_hint_names_the_services_being_pinned() {
        let args = UseArgs {
            clickhouse: Some("analytics".into()),
            postgres: None,
            clear: None,
        };
        let other_api = "https://api.control-plane.clickhouse-dev.com/v1";
        for pinned_api in [None, Some(other_api)] {
            let error = org_pin_required(&args, pinned_api);
            assert_eq!(error.kind, crate::cloud::client::CloudErrorKind::Usage);
            assert!(
                error
                    .message
                    .contains("clickhousectl cloud use --org <ID_OR_NAME> --clickhouse analytics"),
                "{}",
                error.message
            );
            assert_eq!(
                error.message.contains(other_api),
                pinned_api.is_some(),
                "{}",
                error.message
            );
        }
    }

    #[cfg(feature = "experimental-claimable")]
    #[test]
    fn pin_org_after_init_overwrites_a_stale_pin_and_its_services() {
        let tmp = tempfile::tempdir().unwrap();
        let dot = tmp.path().join(".clickhouse");

        // Pre-existing stale pins for the same API URL.
        pin(&dot, API, "old-org");
        pin_service(&dot, API, PinSlot::Clickhouse, "old-service");

        save_org_in(&dot, "https://api.clickhouse.cloud/v1", "new-org").unwrap();

        let stored = stored(&dot);
        assert_eq!(stored["org"]["id"], "new-org");
        assert!(stored.get("clickhouse").is_none());
        assert_eq!(stored["api_url"], "https://api.clickhouse.cloud/v1");
    }
}

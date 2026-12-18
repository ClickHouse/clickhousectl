//! `cloud access plan`: resolve intended Cloud commands to their API-key permissions
//! and pick the narrowest caller-assignable roles that cover them.

use super::{is_read_permission, permission_entry};
use crate::cli::Cli;
use crate::cloud::client::{CloudClient, CloudError, Result as CloudResult};
use crate::cloud::context::{self, PinSlot};
use crate::cloud::credentials;
use crate::cloud::grant::{self, AccessGrant, permission_matches};
use crate::cloud::permissions::{self, Declaration, PlanTrigger};
use crate::cloud::selectors;
use clap::{Args, Command};
use clickhouse_cloud_api::meta::operations;
use clickhouse_cloud_api::models::{AssignableRole, RBACPolicyAllowdeny};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{self, Write as _};

const MAX_GROUP_SUGGESTIONS: usize = 8;
const MAX_FUZZY_SUGGESTIONS: usize = 3;
const MAX_SEARCH_NODES: usize = 100_000;
const MAX_TIED_SOLUTIONS: usize = 16;

#[derive(Args)]
pub struct AccessPlanArgs {
    /// Cloud command to plan for (repeatable; prefixes and flags accepted)
    #[arg(
        long = "for",
        required = true,
        value_name = "COMMAND",
        value_parser = clap::builder::NonEmptyStringValueParser::new(),
    )]
    pub commands: Vec<String>,
}

pub(super) async fn run(
    args: AccessPlanArgs,
    url_override: Option<&str>,
    org: Option<String>,
    debug: bool,
    json: bool,
) -> CloudResult<()> {
    // Parse and validate every `--for` command before touching OAuth or the network
    // so typos and non-Cloud commands exit 2 immediately.
    let parsed = parse_commands(&args.commands)?;

    let client = CloudClient::for_access(url_override).await?;
    if debug {
        crate::cloud::print_client_diagnostics(&client);
    }
    let explicit_org = org.is_some();
    let org_id = client.resolve_access_organization_id(org).await?;
    let base_url = client.base_url().to_string();

    let pinned_targets = quiet_pinned_targets(&base_url, &org_id);
    let active_key = active_saved_key(&base_url);

    let resolved = resolve_all_commands(&parsed, &pinned_targets);
    let any_needs_api_key = resolved.iter().any(|cmd| cmd.needs_api_key);
    let needed = collect_needed_permissions(&resolved);

    // When every listed command works on OAuth and no saved API key blocks it
    // (or the saved key's grant already covers the listed reads), skip role discovery.
    if !any_needs_api_key
        && let Some(output) = try_not_needed(&org_id, &resolved, &needed, active_key.as_ref())
    {
        render_output(&output, json)?;
        return Ok(());
    }

    let roles = match client.list_assignable_roles(&org_id).await {
        Ok(roles) => roles,
        Err(error) => return Err(client.explain_pinned_org_error(error).await),
    };

    let output = build_plan(
        &org_id,
        explicit_org,
        &resolved,
        &needed,
        &roles,
        active_key.as_ref(),
    );
    render_output(&output, json)
}

fn render_output(output: &PlanOutput, json: bool) -> CloudResult<()> {
    if json {
        println!("{}", serde_json::to_string_pretty(output)?);
    } else {
        print!("{output}");
    }
    Ok(())
}

/// Active saved project key info (when `.clickhouse/credentials.json` overrides OAuth).
struct ActiveSavedKey {
    grant: Option<AccessGrant>,
}

fn active_saved_key(base_url: &str) -> Option<ActiveSavedKey> {
    let creds = credentials::try_load_credentials().ok()??;
    creds.api_credentials()?;
    // A key pinned to another API URL does not apply here.
    if let Some(saved_url) = creds.api_url.as_deref()
        && saved_url != base_url
    {
        return None;
    }
    let grant = grant::grant_of(&creds).cloned();
    // An expired grant is pre-rejected rather than usable; treat as needing a new key only if requested.
    if let Some(ref g) = grant
        && grant::status_expired(g, jiff::Timestamp::now()).is_some()
    {
        return None;
    }
    Some(ActiveSavedKey { grant })
}

#[derive(Default, Clone, Debug)]
struct PinnedTargets {
    clickhouse: Option<String>,
    postgres: Option<String>,
}

fn quiet_pinned_targets(base_url: &str, org_id: &str) -> PinnedTargets {
    let Ok(root) = crate::init::project_root() else {
        return PinnedTargets::default();
    };
    let Ok(Some(pins)) = context::project_pins(&root.dir, base_url) else {
        return PinnedTargets::default();
    };
    if pins.get(PinSlot::Org) != Some(org_id) {
        return PinnedTargets::default();
    }
    PinnedTargets {
        clickhouse: pins.get(PinSlot::Clickhouse).map(str::to_owned),
        postgres: pins.get(PinSlot::Postgres).map(str::to_owned),
    }
}

// ---------------------------------------------------------------------------
// Command string parsing
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
struct ParsedCommand {
    /// Trimmed input string as passed to `--for`.
    input: String,
    /// Canonical Cloud subcommand path without `cloud ` (e.g. `"clickhouse create"`).
    path: String,
    /// Canonical long flag names (or short flag char) and optional values passed in `--for`.
    flags: Vec<(String, Option<String>)>,
}

fn built_root_command() -> Command {
    let mut root = <Cli as Args>::augment_args(Command::new("clickhousectl"));
    root.build();
    root
}

fn parse_commands(inputs: &[String]) -> CloudResult<Vec<ParsedCommand>> {
    let root = built_root_command();
    let cloud = root
        .find_subcommand("cloud")
        .expect("cloud subcommand must exist");
    let non_cloud_top: Vec<&str> = root
        .get_subcommands()
        .map(Command::get_name)
        .filter(|name| *name != "cloud" && *name != "help")
        .collect();
    let all_cloud_paths = visible_executable_paths(cloud, "");

    let mut parsed = Vec::with_capacity(inputs.len());
    for raw in inputs {
        let cmd = parse_one_command(raw, cloud, &non_cloud_top, &all_cloud_paths)?;
        if !parsed.iter().any(|existing: &ParsedCommand| {
            existing.path == cmd.path && existing.flags == cmd.flags
        }) {
            parsed.push(cmd);
        }
    }
    Ok(parsed)
}

fn parse_one_command(
    raw: &str,
    cloud: &Command,
    non_cloud_top: &[&str],
    all_cloud_paths: &[String],
) -> CloudResult<ParsedCommand> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(CloudError::usage("--for command cannot be empty"));
    }
    let tokens = shlex::split(trimmed).ok_or_else(|| {
        CloudError::usage(format!(
            "invalid command syntax in --for '{trimmed}': unmatched quote"
        ))
    })?;
    if tokens.is_empty() {
        return Err(CloudError::usage("--for command cannot be empty"));
    }

    let mut slice = tokens.as_slice();
    if matches!(
        slice.first().map(String::as_str),
        Some("clickhousectl" | "chctl")
    ) {
        slice = &slice[1..];
    }
    if slice.is_empty() {
        return Err(CloudError::usage(format!(
            "--for '{trimmed}' names only the binary; pass a Cloud command such as `clickhouse create`"
        )));
    }
    if let Some(first) = slice.first().map(String::as_str) {
        if non_cloud_top.contains(&first) {
            return Err(CloudError::usage(format!(
                "'{trimmed}' is not a Cloud command; `cloud access plan` plans permissions only for `cloud` commands"
            )));
        }
        if first == "cloud" {
            slice = &slice[1..];
        }
    }
    if slice.is_empty() {
        return Err(CloudError::usage(
            "`cloud` is a command group; pass an executable Cloud command such as `clickhouse create`",
        ));
    }

    let mut current = cloud;
    let mut path = Vec::new();
    let mut flags = Vec::new();
    let mut i = 0;

    while i < slice.len() {
        let token = &slice[i];
        if token == "--" {
            if current.is_subcommand_required_set() {
                return Err(group_command_error(&path, current));
            }
            break;
        }
        if let Some(rest) = token.strip_prefix("--") {
            let (flag_name, inline_val) = match rest.split_once('=') {
                Some((name, val)) => (name, Some(val)),
                None => (rest, None),
            };
            if flag_name == "help" {
                return Err(CloudError::usage(format!(
                    "--help in --for '{trimmed}' is not an executable command to plan for"
                )));
            }
            let Some(arg) = find_long_arg(current, flag_name) else {
                return Err(unknown_flag_error(current, &path, flag_name, trimmed));
            };
            let canonical = arg.get_long().unwrap_or(flag_name).to_string();
            let value = if let Some(val) = inline_val {
                Some(val.to_string())
            } else if arg.get_action().takes_values() {
                consume_flag_value(arg, current, slice, &mut i)
            } else {
                None
            };
            flags.push((canonical, value));
            i += 1;
            continue;
        }
        if token.starts_with('-') && token.len() > 1 {
            let ch = token.chars().nth(1).unwrap();
            if ch == 'h' {
                return Err(CloudError::usage(format!(
                    "-h in --for '{trimmed}' is not an executable command to plan for"
                )));
            }
            let Some(arg) = find_short_arg(current, ch) else {
                return Err(unknown_short_flag_error(&path, ch, trimmed));
            };
            let canonical = arg
                .get_long()
                .map(str::to_string)
                .unwrap_or_else(|| ch.to_string());
            let value = if token.len() > 2 {
                Some(token[2..].to_string())
            } else if arg.get_action().takes_values() {
                consume_flag_value(arg, current, slice, &mut i)
            } else {
                None
            };
            flags.push((canonical, value));
            i += 1;
            continue;
        }

        if let Some(child) = current
            .find_subcommand(token)
            .filter(|child| child.get_name() != "help" && !child.is_hide_set())
        {
            path.push(child.get_name().to_string());
            current = child;
            i += 1;
            continue;
        }

        let has_visible_children = current
            .get_subcommands()
            .any(|child| child.get_name() != "help" && !child.is_hide_set());
        if current.is_subcommand_required_set() || has_visible_children {
            let mut attempted = path.clone();
            attempted.push(token.clone());
            return Err(unknown_command_error(
                trimmed,
                &attempted.join(" "),
                all_cloud_paths,
            ));
        }
        return Err(CloudError::usage(format!(
            "unexpected argument '{token}' for `cloud {}` in --for '{trimmed}'",
            path.join(" ")
        )));
    }

    if path.is_empty() || current.is_subcommand_required_set() {
        return Err(group_command_error(&path, current));
    }

    let canonical_path = path.join(" ");
    if permissions::declaration(&canonical_path).is_none() {
        return Err(unknown_command_error(
            trimmed,
            &canonical_path,
            all_cloud_paths,
        ));
    }

    Ok(ParsedCommand {
        input: trimmed.to_string(),
        path: canonical_path,
        flags,
    })
}

fn find_long_arg<'a>(command: &'a Command, name: &str) -> Option<&'a clap::Arg> {
    command.get_arguments().find(|arg| {
        arg.get_long() == Some(name)
            || arg
                .get_all_aliases()
                .is_some_and(|aliases| aliases.into_iter().any(|alias| alias == name))
    })
}

fn find_short_arg(command: &Command, ch: char) -> Option<&clap::Arg> {
    command.get_arguments().find(|arg| {
        arg.get_short() == Some(ch)
            || arg
                .get_all_short_aliases()
                .is_some_and(|aliases| aliases.into_iter().any(|alias| alias == ch))
    })
}

fn consume_flag_value(
    arg: &clap::Arg,
    current: &Command,
    slice: &[String],
    index: &mut usize,
) -> Option<String> {
    let next = slice.get(*index + 1)?;
    let optional_value = arg
        .get_num_args()
        .is_some_and(|range| range.min_values() == 0);
    // Optional-value flags (e.g. `--dotenv`, `--clear`) should not swallow a subcommand or another flag.
    if optional_value {
        if next.starts_with('-') || current.find_subcommand(next).is_some() {
            return None;
        }
        *index += 1;
        return Some(next.clone());
    }
    if next.starts_with('-') && !arg.is_allow_hyphen_values_set() {
        return None;
    }
    if next.starts_with("--")
        && let Some(flag_name) = next
            .strip_prefix("--")
            .map(|s| s.split('=').next().unwrap_or(s))
        && find_long_arg(current, flag_name).is_some()
    {
        return None;
    }
    *index += 1;
    Some(next.clone())
}

fn visible_executable_paths(command: &Command, prefix: &str) -> Vec<String> {
    let mut out = Vec::new();
    for child in command.get_subcommands() {
        if child.get_name() == "help" || child.is_hide_set() {
            continue;
        }
        let next = if prefix.is_empty() {
            child.get_name().to_string()
        } else {
            format!("{prefix} {}", child.get_name())
        };
        if !child.is_subcommand_required_set() {
            out.push(next.clone());
        }
        out.extend(visible_executable_paths(child, &next));
    }
    out
}

fn group_command_error(path: &[String], current: &Command) -> CloudError {
    let prefix = path.join(" ");
    let leaves = visible_executable_paths(current, &prefix);
    let shown: Vec<_> = leaves
        .iter()
        .take(MAX_GROUP_SUGGESTIONS)
        .map(|p| format!("`cloud {p}`"))
        .collect();
    let suffix = if leaves.len() > MAX_GROUP_SUGGESTIONS {
        format!(", ... ({} total)", leaves.len())
    } else {
        String::new()
    };
    let group = if prefix.is_empty() {
        "cloud".to_string()
    } else {
        format!("cloud {prefix}")
    };
    CloudError::usage(format!(
        "`{group}` is a command group, not an executable command; pass a subcommand such as {}{suffix}",
        shown.join(", ")
    ))
}

fn unknown_command_error(raw: &str, attempted: &str, all_paths: &[String]) -> CloudError {
    let mut scored: Vec<(f64, &str)> = all_paths
        .iter()
        .map(|candidate| {
            let mut score = strsim::jaro_winkler(attempted, candidate);
            if candidate.contains(attempted) || attempted.contains(candidate.as_str()) {
                score = score.max(0.85);
            }
            (score, candidate.as_str())
        })
        .filter(|(score, _)| *score >= 0.72)
        .collect();
    scored.sort_by(|(a, a_path), (b, b_path)| b.total_cmp(a).then_with(|| a_path.cmp(b_path)));
    let suggestions: Vec<_> = scored
        .into_iter()
        .take(MAX_FUZZY_SUGGESTIONS)
        .map(|(_, path)| format!("`cloud {path}`"))
        .collect();
    if suggestions.is_empty() {
        CloudError::usage(format!(
            "unknown Cloud command '{raw}'; use `clickhousectl search <words>` to find commands"
        ))
    } else {
        CloudError::usage(format!(
            "unknown Cloud command '{raw}'; did you mean {}?",
            suggestions.join(", ")
        ))
    }
}

fn unknown_flag_error(
    command: &Command,
    path: &[String],
    flag_name: &str,
    raw: &str,
) -> CloudError {
    let cmd_label = if path.is_empty() {
        "cloud".to_string()
    } else {
        format!("cloud {}", path.join(" "))
    };
    let mut best: Option<(f64, &str)> = None;
    for arg in command.get_arguments() {
        if arg.is_hide_set() {
            continue;
        }
        let Some(long) = arg.get_long() else {
            continue;
        };
        let score = strsim::jaro_winkler(flag_name, long);
        if score >= 0.75 && best.is_none_or(|(prev, _)| score > prev) {
            best = Some((score, long));
        }
    }
    match best {
        Some((_, suggestion)) => CloudError::usage(format!(
            "unknown flag '--{flag_name}' on `{cmd_label}` in --for '{raw}'; did you mean `--{suggestion}`?"
        )),
        None => CloudError::usage(format!(
            "unknown flag '--{flag_name}' on `{cmd_label}` in --for '{raw}'"
        )),
    }
}

fn unknown_short_flag_error(path: &[String], ch: char, raw: &str) -> CloudError {
    let cmd_label = if path.is_empty() {
        "cloud".to_string()
    } else {
        format!("cloud {}", path.join(" "))
    };
    CloudError::usage(format!(
        "unknown flag '-{ch}' on `{cmd_label}` in --for '{raw}'"
    ))
}

// ---------------------------------------------------------------------------
// Command -> permission resolution
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
struct ConditionalNeed {
    when: String,
    permission: String,
    included: bool,
    /// Requires org-wide scope (e.g. `clickhouse create --deletion-protection` needs `service:delete` on `instance/*`).
    requires_org_wide: bool,
}

#[derive(Debug, Clone)]
struct ResolvedCommand {
    input: String,
    path: String,
    required: Vec<String>,
    conditional: Vec<ConditionalNeed>,
    oauth_only: bool,
    needs_api_key: bool,
    notes: Vec<String>,
    /// Target resource pattern for this command if explicitly given or pinned (e.g. `instance/<uuid>`).
    target_resource: Option<String>,
}

fn flag_present(flags: &[(String, Option<String>)], name: &str) -> bool {
    flags.iter().any(|(flag, _)| flag == name)
}

fn flag_is_active(flags: &[(String, Option<String>)], name: &str) -> bool {
    flags.iter().any(|(flag, value)| {
        flag == name
            && !value
                .as_deref()
                .is_some_and(|v| v.eq_ignore_ascii_case("false"))
    })
}

fn flag_value<'a>(flags: &'a [(String, Option<String>)], name: &str) -> Option<&'a str> {
    flags
        .iter()
        .rev()
        .find(|(flag, _)| flag == name)
        .and_then(|(_, value)| value.as_deref())
}

fn is_hex_24(value: &str) -> bool {
    value.len() == 24 && value.bytes().all(|b| b.is_ascii_hexdigit())
}

fn is_resource_id(path: &str, flag: &str, value: &str) -> bool {
    if path.starts_with("clickstack ") && flag != "org" && flag != "clickhouse" {
        is_hex_24(value)
    } else {
        selectors::is_uuid(value)
    }
}

fn flag_passed_as_name(path: &str, flags: &[(String, Option<String>)], flag: &str) -> bool {
    flags.iter().any(|(name, value)| {
        name == flag
            && match value.as_deref() {
                Some(val) => !is_resource_id(path, flag, val),
                None => true,
            }
    })
}

fn is_api_key_only_path(path: &str) -> bool {
    path.starts_with("clickstack ")
        || path == "org notifications"
        || path.starts_with("org byoc ")
        || path.starts_with("member notification-settings ")
}

/// Whether `declaration` requires an API key (write, API-key-only read, or `clickhouse query` for SQL writes).
fn command_needs_api_key(declaration: &Declaration) -> bool {
    if declaration.oauth_only {
        return false;
    }
    if declaration.required.is_empty()
        && declaration.conditional.is_empty()
        && declaration.authorization.is_some()
    {
        return false;
    }
    if declaration.path == "clickhouse query" || is_api_key_only_path(declaration.path) {
        return true;
    }
    declaration.required.iter().any(|op| op.method != "GET")
}

fn resolve_all_commands(parsed: &[ParsedCommand], pinned: &PinnedTargets) -> Vec<ResolvedCommand> {
    parsed
        .iter()
        .map(|cmd| resolve_one_command(cmd, pinned))
        .collect()
}

fn resolve_one_command(cmd: &ParsedCommand, pinned: &PinnedTargets) -> ResolvedCommand {
    let declaration = permissions::declaration(&cmd.path)
        .expect("validated command must have a permission declaration");

    if declaration.oauth_only {
        let auth = declaration.authorization.unwrap_or("OAuth only.");
        return ResolvedCommand {
            input: cmd.input.clone(),
            path: cmd.path.clone(),
            required: Vec::new(),
            conditional: Vec::new(),
            oauth_only: true,
            needs_api_key: false,
            notes: vec![format!(
                "`cloud {}`: {auth} Cannot run while a saved API key is active (clear with `cloud auth logout --api-keys`).",
                cmd.path
            )],
            target_resource: None,
        };
    }

    let is_non_api = declaration.required.is_empty()
        && declaration.conditional.is_empty()
        && declaration.authorization.is_some();
    if is_non_api {
        let first_line = declaration
            .authorization
            .unwrap_or_default()
            .lines()
            .next()
            .unwrap_or_default()
            .trim();
        return ResolvedCommand {
            input: cmd.input.clone(),
            path: cmd.path.clone(),
            required: Vec::new(),
            conditional: Vec::new(),
            oauth_only: false,
            needs_api_key: false,
            notes: vec![format!(
                "`cloud {}`: needs no API key ({first_line})",
                cmd.path
            )],
            target_resource: None,
        };
    }

    let required_set = permissions::permission_set(declaration.required);
    let required: Vec<String> = required_set.iter().map(|p| (*p).to_string()).collect();

    // Merge conditional permissions by permission name, preserving label order and OR-ing inclusion.
    let mut cond_map: BTreeMap<&'static str, (Vec<String>, bool, bool)> = BTreeMap::new();
    for group in declaration.groups().filter(|g| g.rendered()) {
        let included = match group.plan_trigger() {
            PlanTrigger::Always => true,
            PlanTrigger::WhenFlag(flag) => flag_is_active(&cmd.flags, flag),
            PlanTrigger::WhenAnyFlag(flags) => flags.iter().any(|f| flag_is_active(&cmd.flags, f)),
            PlanTrigger::UnlessFlag(flag) => !flag_is_active(&cmd.flags, flag),
            PlanTrigger::WhenName(flag) => flag_passed_as_name(&cmd.path, &cmd.flags, flag),
        };
        let label = group.label();
        for perm in permissions::permission_set(group.operations).difference(&required_set) {
            let entry = cond_map
                .entry(*perm)
                .or_insert_with(|| (Vec::new(), false, false));
            if !entry.0.contains(&label) {
                entry.0.push(label.clone());
            }
            entry.1 |= included;
        }
    }

    let mut notes = Vec::new();
    let deletion_protection_included = match cmd.path.as_str() {
        "clickhouse create" if flag_is_active(&cmd.flags, "deletion-protection") => {
            let entry = cond_map
                .entry("control-plane:service:delete")
                .or_insert_with(|| (Vec::new(), false, true));
            entry.0.push("With --deletion-protection".to_string());
            entry.1 = true;
            entry.2 = true;
            true
        }
        "clickhouse update" if flag_present(&cmd.flags, "deletion-protection") => {
            let entry = cond_map
                .entry("control-plane:service:delete")
                .or_insert_with(|| (Vec::new(), false, false));
            entry.0.push("With --deletion-protection".to_string());
            entry.1 = true;
            true
        }
        _ => false,
    };

    if let Some(auth) = declaration.authorization {
        // Avoid repeating the --deletion-protection reminder when the flag was already passed and planned.
        if !(deletion_protection_included && auth.contains("--deletion-protection")) {
            notes.push(format!("`cloud {}`: {auth}", cmd.path));
        }
    }

    let conditional: Vec<ConditionalNeed> = cond_map
        .into_iter()
        .map(
            |(perm, (labels, included, requires_org_wide))| ConditionalNeed {
                when: labels.join(" or "),
                permission: perm.to_string(),
                included,
                requires_org_wide,
            },
        )
        .collect();

    let target_resource = resolve_target_resource(cmd, pinned);

    ResolvedCommand {
        input: cmd.input.clone(),
        path: cmd.path.clone(),
        required,
        conditional,
        oauth_only: false,
        needs_api_key: command_needs_api_key(declaration),
        notes,
        target_resource,
    }
}

fn resolve_target_resource(cmd: &ParsedCommand, pinned: &PinnedTargets) -> Option<String> {
    if let Some(val) = flag_value(&cmd.flags, "clickhouse") {
        if selectors::is_uuid(val) {
            return Some(format!("instance/{val}"));
        }
        return None;
    }
    if let Some(val) = flag_value(&cmd.flags, "postgres") {
        if selectors::is_uuid(val) {
            return Some(format!("postgres/{val}"));
        }
        return None;
    }
    if cmd.path.starts_with("postgres ") {
        return pinned
            .postgres
            .as_deref()
            .map(|id| format!("postgres/{id}"));
    }
    // Service-scoped ClickHouse domains inherit the pinned clickhouse service if any.
    let uses_clickhouse = matches!(
        cmd.path.split(' ').next(),
        Some(
            "clickhouse"
                | "backup"
                | "clickpipe"
                | "clickstack"
                | "query-api-endpoint"
                | "saved-query"
                | "udf"
        )
    ) && cmd.path != "clickhouse create"
        && cmd.path != "clickhouse list";
    if uses_clickhouse {
        return pinned
            .clickhouse
            .as_deref()
            .map(|id| format!("instance/{id}"));
    }
    None
}

#[derive(Debug, Clone)]
struct NeededPermission {
    permission: String,
    commands: Vec<String>,
    /// Known target resources from every command requiring this permission (`None` if any command has no specific target or needs org-wide scope).
    targets: Option<BTreeSet<String>>,
}

fn collect_needed_permissions(resolved: &[ResolvedCommand]) -> Vec<NeededPermission> {
    let mut map: BTreeMap<String, (Vec<String>, Option<BTreeSet<String>>)> = BTreeMap::new();

    let mut add = |perm: &str, cmd: &ResolvedCommand, force_org_wide: bool| {
        let entry = map
            .entry(perm.to_string())
            .or_insert_with(|| (Vec::new(), Some(BTreeSet::new())));
        let label = format!("cloud {}", cmd.path);
        if !entry.0.contains(&label) {
            entry.0.push(label);
        }
        if force_org_wide {
            entry.1 = None;
        } else if let Some(ref mut set) = entry.1 {
            match &cmd.target_resource {
                Some(target) => {
                    set.insert(target.clone());
                }
                None => {
                    entry.1 = None;
                }
            }
        }
    };

    for cmd in resolved {
        for perm in &cmd.required {
            add(perm, cmd, false);
        }
        for cond in &cmd.conditional {
            if cond.included {
                add(&cond.permission, cmd, cond.requires_org_wide);
            }
        }
    }

    map.into_iter()
        .map(|(permission, (commands, targets))| NeededPermission {
            permission,
            commands,
            targets: targets.filter(|set| !set.is_empty()),
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Read-only / not-needed short-circuit
// ---------------------------------------------------------------------------

fn try_not_needed(
    org_id: &str,
    resolved: &[ResolvedCommand],
    needed: &[NeededPermission],
    active_key: Option<&ActiveSavedKey>,
) -> Option<PlanOutput> {
    let mut notes = collect_command_notes(resolved);
    match active_key {
        None => {
            if resolved.iter().all(|c| c.oauth_only) {
                notes.push(
                    "No access request needed: OAuth is required for all listed commands."
                        .to_string(),
                );
            } else {
                notes.push(
                    "No access request needed: all listed commands work with your read-only OAuth login."
                        .to_string(),
                );
            }
            Some(PlanOutput {
                organization_id: org_id.to_string(),
                status: PlanStatus::NotNeeded,
                command: None,
                requested_role_ids: Vec::new(),
                roles: Vec::new(),
                candidates: Vec::new(),
                commands: resolved.iter().map(CommandSummary::from_resolved).collect(),
                uncovered: Vec::new(),
                notes,
            })
        }
        Some(ActiveSavedKey { grant: Some(grant) })
            if needed
                .iter()
                .all(|need| grant.allows(&need.permission) == Some(true)) =>
        {
            notes.push(format!(
                "No access request needed: the active project API key ({}) already covers all listed commands.",
                grant.roles_phrase()
            ));
            Some(PlanOutput {
                organization_id: org_id.to_string(),
                status: PlanStatus::NotNeeded,
                command: None,
                requested_role_ids: Vec::new(),
                roles: Vec::new(),
                candidates: Vec::new(),
                commands: resolved.iter().map(CommandSummary::from_resolved).collect(),
                uncovered: Vec::new(),
                notes,
            })
        }
        // Saved API key exists and lacks (or has unknown coverage for) a listed read command:
        // fall through to plan roles, and remind the caller they can clear the key to use OAuth.
        Some(_) => None,
    }
}

fn collect_command_notes(resolved: &[ResolvedCommand]) -> Vec<String> {
    let mut notes = Vec::new();
    for cmd in resolved {
        for note in &cmd.notes {
            if !notes.contains(note) {
                notes.push(note.clone());
            }
        }
    }
    notes
}

// ---------------------------------------------------------------------------
// Role analysis & exact minimum-cost set cover
// ---------------------------------------------------------------------------

struct RoleProfile<'a> {
    id: String,
    name: String,
    /// Needed-permission indices cleanly allowed (org-wide/wildcard or covering all known targets) with no DENY.
    full_allow: Vec<bool>,
    /// Needed-permission indices allowed only on specific resource(s) (or with a partial DENY).
    scoped_allow: Vec<bool>,
    /// Needed-permission indices touched by a resource-specific DENY (caveat when included in any role set).
    partial_deny: Vec<bool>,
    /// True if this role has a wildcard/org/target DENY on ANY needed permission (cannot be used in any set).
    disqualified: bool,
    /// Concrete extra write permissions (expanded against the known universe, excluding `needed`).
    extra_writes: BTreeSet<String>,
    /// Concrete extra read permissions (expanded against the known universe, excluding `needed`).
    extra_reads: BTreeSet<String>,
    /// Wildcard breadth penalty so concrete roles always beat wildcards like `*` or `control-plane:service:*`.
    wildcard_penalty: usize,
    /// Raw extra write strings (or wildcards) for concise human/JSON display.
    extra_write_labels: Vec<String>,
    /// Distinct ALLOW resource scopes (`on`).
    on: Vec<String>,
    /// Distinct DENY summary entries (short family:perm labels).
    denied: Vec<String>,
    /// Original role reference for post-cover permission queries.
    raw: &'a AssignableRole,
}

fn build_permission_universe(
    roles: &[AssignableRole],
    needed: &[NeededPermission],
) -> BTreeSet<String> {
    let mut universe = BTreeSet::new();
    for op in operations::ALL {
        for perm in op.required_permissions {
            universe.insert((*perm).to_string());
        }
    }
    for need in needed {
        universe.insert(need.permission.clone());
    }
    for role in roles {
        for policy in role.policies.iter().flatten() {
            for perm in policy.permissions.iter().flatten() {
                if !perm.contains('*') {
                    universe.insert(perm.clone());
                }
            }
        }
    }
    universe
}

fn is_unscoped_resource(resource: &str, org_id: &str) -> bool {
    resource == "*"
        || resource.ends_with("/*")
        || resource
            .strip_prefix("organization/")
            .is_some_and(|id| id == org_id)
}

fn resource_covers_target(resource: &str, target: &str, org_id: &str) -> bool {
    if resource == "*" {
        return true;
    }
    if resource == target {
        return true;
    }
    if let Some(prefix) = resource.strip_suffix('*')
        && target.starts_with(prefix)
    {
        return true;
    }
    target.starts_with("organization/") && is_unscoped_resource(resource, org_id)
}

fn resources_cover_need(resources: &[String], need: &NeededPermission, org_id: &str) -> bool {
    if resources.iter().any(|r| is_unscoped_resource(r, org_id)) {
        return true;
    }
    let Some(targets) = &need.targets else {
        return false;
    };
    targets.iter().all(|target| {
        resources
            .iter()
            .any(|r| resource_covers_target(r, target, org_id))
    })
}

fn resources_deny_need_unconditionally(
    resources: &[String],
    need: &NeededPermission,
    org_id: &str,
) -> bool {
    if resources.iter().any(|r| is_unscoped_resource(r, org_id)) {
        return true;
    }
    if let Some(targets) = &need.targets
        && targets.iter().any(|target| {
            resources
                .iter()
                .any(|r| resource_covers_target(r, target, org_id))
        })
    {
        return true;
    }
    false
}

fn wildcard_weight(pattern: &str) -> usize {
    if pattern == "*" {
        10_000
    } else if pattern == "control-plane:*" {
        200
    } else if pattern.starts_with("control-plane:") && pattern.ends_with(":*") {
        40
    } else if pattern.ends_with('*') {
        20
    } else {
        0
    }
}

fn profile_role<'a>(
    role: &'a AssignableRole,
    needed: &[NeededPermission],
    needed_set: &BTreeSet<&str>,
    universe: &BTreeSet<String>,
    org_id: &str,
) -> RoleProfile<'a> {
    let k = needed.len();
    let mut full_allow = vec![false; k];
    let mut scoped_allow = vec![false; k];
    let mut partial_deny = vec![false; k];
    let mut disqualified = false;
    let mut extra_writes = BTreeSet::new();
    let mut extra_reads = BTreeSet::new();
    let mut extra_write_labels = Vec::new();
    let mut wildcard_penalty = 0usize;
    let mut on = Vec::new();
    let mut denied = Vec::new();

    for policy in role.policies.iter().flatten() {
        let perms = policy.permissions.as_deref().unwrap_or(&[]);
        let resources = policy.resources.as_deref().unwrap_or(&[]);
        let role_v2 = policy
            .tags
            .as_ref()
            .and_then(|tags| tags.role_v2.as_ref())
            .map(ToString::to_string);

        match &policy.allow_deny {
            Some(RBACPolicyAllowdeny::ALLOW) => {
                for resource in resources {
                    if !on.contains(resource) {
                        on.push(resource.clone());
                    }
                }
                for perm in perms {
                    if perm.ends_with('*') {
                        wildcard_penalty = wildcard_penalty.saturating_add(wildcard_weight(perm));
                        if !extra_write_labels.contains(perm) {
                            extra_write_labels.push(perm.clone());
                        }
                        for candidate in universe {
                            if !needed_set.contains(candidate.as_str())
                                && permission_matches(perm, candidate)
                            {
                                if is_read_permission(candidate) {
                                    extra_reads.insert(candidate.clone());
                                } else {
                                    extra_writes.insert(candidate.clone());
                                }
                            }
                        }
                    } else if !needed_set.contains(perm.as_str()) {
                        if is_read_permission(perm) {
                            extra_reads.insert(perm.clone());
                        } else {
                            extra_writes.insert(perm.clone());
                            let label = match role_v2.as_deref() {
                                Some(tag) => format!("{perm} ({tag})"),
                                None => perm.clone(),
                            };
                            if !extra_write_labels.contains(&label) {
                                extra_write_labels.push(label);
                            }
                        }
                    }

                    for (idx, need) in needed.iter().enumerate() {
                        if permission_matches(perm, &need.permission) && !resources.is_empty() {
                            if resources_cover_need(resources, need, org_id) {
                                full_allow[idx] = true;
                            } else {
                                scoped_allow[idx] = true;
                            }
                        }
                    }
                }
            }
            Some(RBACPolicyAllowdeny::DENY) => {
                for perm in perms {
                    let (family, entry) = permission_entry(perm, role_v2.as_deref());
                    let label = format!("{family}:{entry}");
                    if !denied.contains(&label) {
                        denied.push(label);
                    }
                    for (idx, need) in needed.iter().enumerate() {
                        if permission_matches(perm, &need.permission) {
                            if resources_deny_need_unconditionally(resources, need, org_id) {
                                disqualified = true;
                            } else if !resources.is_empty() {
                                partial_deny[idx] = true;
                            }
                        }
                    }
                }
            }
            _ => {}
        }
    }

    // If a permission has both full_allow and partial_deny on this role, downgrade to scoped_allow.
    for idx in 0..k {
        if partial_deny[idx] && full_allow[idx] {
            full_allow[idx] = false;
            scoped_allow[idx] = true;
        }
    }

    RoleProfile {
        id: role.id.clone().unwrap_or_default(),
        name: role.name.clone().unwrap_or_default(),
        full_allow,
        scoped_allow,
        partial_deny,
        disqualified,
        extra_writes,
        extra_reads,
        wildcard_penalty,
        extra_write_labels,
        on,
        denied,
        raw: role,
    }
}

impl RoleProfile<'_> {
    fn covers_any(&self) -> bool {
        self.full_allow.iter().any(|&v| v) || self.scoped_allow.iter().any(|&v| v)
    }

    fn covers(&self, idx: usize) -> bool {
        self.full_allow[idx] || self.scoped_allow[idx]
    }

    fn allows_permission(&self, permission: &str) -> bool {
        let mut allowed = false;
        for policy in self.raw.policies.iter().flatten() {
            let perms = policy.permissions.as_deref().unwrap_or(&[]);
            match &policy.allow_deny {
                Some(RBACPolicyAllowdeny::ALLOW)
                    if perms.iter().any(|p| permission_matches(p, permission)) =>
                {
                    allowed = true;
                }
                Some(RBACPolicyAllowdeny::DENY)
                    if perms.iter().any(|p| permission_matches(p, permission)) =>
                {
                    return false;
                }
                _ => {}
            }
        }
        allowed
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct CoverCost {
    /// Needed permissions not cleanly covered (only scoped ALLOW or touched by a partial DENY).
    caveats: usize,
    /// Extra write permissions granted + wildcard breadth penalties.
    extra_writes: usize,
    /// Extra read permissions granted.
    extra_reads: usize,
    /// Number of roles in the request.
    role_count: usize,
}

fn evaluate_subset(chosen: &[usize], profiles: &[RoleProfile<'_>], k: usize) -> CoverCost {
    let mut caveats = 0;
    for idx in 0..k {
        let any_partial_deny = chosen.iter().any(|&r| profiles[r].partial_deny[idx]);
        let any_full_allow = chosen.iter().any(|&r| profiles[r].full_allow[idx]);
        if any_partial_deny || !any_full_allow {
            caveats += 1;
        }
    }
    let mut extra_writes = BTreeSet::new();
    let mut extra_reads = BTreeSet::new();
    let mut wildcard_penalty = 0usize;
    for &r in chosen {
        for p in &profiles[r].extra_writes {
            extra_writes.insert(p.as_str());
        }
        for p in &profiles[r].extra_reads {
            extra_reads.insert(p.as_str());
        }
        wildcard_penalty = wildcard_penalty.saturating_add(profiles[r].wildcard_penalty);
    }
    CoverCost {
        caveats,
        extra_writes: extra_writes.len().saturating_add(wildcard_penalty),
        extra_reads: extra_reads.len(),
        role_count: chosen.len(),
    }
}

/// Remove strictly dominated candidates while keeping distinct resource scopes (`on`)
/// and non-subset extra permission sets so multi-role overlaps and scope ambiguity stay exact.
fn prune_dominated(indices: Vec<usize>, profiles: &[RoleProfile<'_>]) -> Vec<usize> {
    let mut kept = Vec::new();
    for &idx in &indices {
        let candidate = &profiles[idx];
        let dominated = indices.iter().any(|&other_idx| {
            if other_idx == idx {
                return false;
            }
            let other = &profiles[other_idx];
            if other.full_allow != candidate.full_allow
                || other.scoped_allow != candidate.scoped_allow
                || other.partial_deny != candidate.partial_deny
                || other.on != candidate.on
            {
                return false;
            }
            if other.wildcard_penalty > candidate.wildcard_penalty
                || !other.extra_writes.is_subset(&candidate.extra_writes)
                || !other.extra_reads.is_subset(&candidate.extra_reads)
            {
                return false;
            }
            let strictly_narrower = other.wildcard_penalty < candidate.wildcard_penalty
                || other.extra_writes.len() < candidate.extra_writes.len()
                || other.extra_reads.len() < candidate.extra_reads.len();
            let identical_and_earlier = other.wildcard_penalty == candidate.wildcard_penalty
                && other.extra_writes == candidate.extra_writes
                && other.extra_reads == candidate.extra_reads
                && (other.name.as_str(), other.id.as_str())
                    < (candidate.name.as_str(), candidate.id.as_str());
            strictly_narrower || identical_and_earlier
        });
        if !dominated {
            kept.push(idx);
        }
    }
    kept
}

struct SearchState<'a> {
    profiles: &'a [RoleProfile<'a>],
    candidates: &'a [usize],
    k: usize,
    /// When true, only `full_allow` counts as covering a permission.
    require_full: bool,
    best_cost: Option<CoverCost>,
    best_solutions: Vec<Vec<usize>>,
    nodes: usize,
    exhausted: bool,
}

impl SearchState<'_> {
    fn covers(&self, role_idx: usize, perm_idx: usize) -> bool {
        if self.require_full {
            self.profiles[role_idx].full_allow[perm_idx]
        } else {
            self.profiles[role_idx].covers(perm_idx)
        }
    }

    fn search(&mut self, chosen: &mut Vec<usize>, covered: &mut [bool]) {
        if self.nodes >= MAX_SEARCH_NODES {
            self.exhausted = true;
            return;
        }
        self.nodes += 1;

        // Lower-bound pruning: caveats, extra writes, extra reads, and role count only grow monotonically.
        if let Some(best) = self.best_cost {
            let partial = evaluate_partial_lower_bound(chosen, self.profiles, covered);
            if partial > best {
                return;
            }
        }

        // Pick the uncovered permission covered by the fewest candidate roles (most-constrained first).
        let mut next_perm: Option<(usize, usize)> = None;
        for (idx, &is_covered) in covered.iter().enumerate() {
            if is_covered {
                continue;
            }
            let count = self
                .candidates
                .iter()
                .filter(|&&r| self.covers(r, idx))
                .count();
            if count == 0 {
                return;
            }
            if next_perm.is_none_or(|(_, best_count)| count < best_count) {
                next_perm = Some((idx, count));
            }
        }

        let Some((perm_idx, _)) = next_perm else {
            let cost = evaluate_subset(chosen, self.profiles, self.k);
            match self.best_cost {
                None => {
                    self.best_cost = Some(cost);
                    self.best_solutions.clear();
                    self.best_solutions.push(chosen.clone());
                }
                Some(best) if cost < best => {
                    self.best_cost = Some(cost);
                    self.best_solutions.clear();
                    self.best_solutions.push(chosen.clone());
                }
                Some(best) if cost == best => {
                    let mut normalized = chosen.clone();
                    normalized.sort_unstable();
                    if self.best_solutions.len() < MAX_TIED_SOLUTIONS
                        && !self.best_solutions.iter().any(|existing| {
                            let mut ex = existing.clone();
                            ex.sort_unstable();
                            ex == normalized
                        })
                    {
                        self.best_solutions.push(chosen.clone());
                    }
                }
                Some(_) => {}
            }
            return;
        };

        // Try candidates covering `perm_idx`, narrowest first so branch-and-bound prunes early.
        let mut options: Vec<usize> = self
            .candidates
            .iter()
            .copied()
            .filter(|&r| self.covers(r, perm_idx) && !chosen.contains(&r))
            .collect();
        options.sort_by(|&a, &b| {
            let pa = &self.profiles[a];
            let pb = &self.profiles[b];
            (!pa.full_allow[perm_idx])
                .cmp(&(!pb.full_allow[perm_idx]))
                .then_with(|| {
                    (pa.extra_writes.len() + pa.wildcard_penalty)
                        .cmp(&(pb.extra_writes.len() + pb.wildcard_penalty))
                })
                .then_with(|| pa.extra_reads.len().cmp(&pb.extra_reads.len()))
                .then_with(|| pa.name.cmp(&pb.name))
                .then_with(|| pa.id.cmp(&pb.id))
        });

        for role_idx in options {
            let mut newly_covered = Vec::new();
            for (idx, cov) in covered.iter_mut().enumerate() {
                if !*cov && self.covers(role_idx, idx) {
                    *cov = true;
                    newly_covered.push(idx);
                }
            }
            chosen.push(role_idx);
            self.search(chosen, covered);
            chosen.pop();
            for idx in newly_covered {
                covered[idx] = false;
            }
            if self.exhausted {
                return;
            }
        }
    }
}

fn evaluate_partial_lower_bound(
    chosen: &[usize],
    profiles: &[RoleProfile<'_>],
    covered: &[bool],
) -> CoverCost {
    let mut caveats = 0;
    for (idx, &is_covered) in covered.iter().enumerate() {
        // Any partial deny already in `chosen` permanently adds a caveat on `idx`.
        if chosen.iter().any(|&r| profiles[r].partial_deny[idx]) {
            caveats += 1;
        } else if is_covered && !chosen.iter().any(|&r| profiles[r].full_allow[idx]) {
            // Might still be upgraded to full_allow by a later role, so do not count in lower bound.
        }
    }
    let mut extra_writes = BTreeSet::new();
    let mut extra_reads = BTreeSet::new();
    let mut wildcard_penalty = 0usize;
    for &r in chosen {
        for p in &profiles[r].extra_writes {
            extra_writes.insert(p.as_str());
        }
        for p in &profiles[r].extra_reads {
            extra_reads.insert(p.as_str());
        }
        wildcard_penalty = wildcard_penalty.saturating_add(profiles[r].wildcard_penalty);
    }
    let remaining = covered.iter().filter(|&&c| !c).count();
    CoverCost {
        caveats,
        extra_writes: extra_writes.len().saturating_add(wildcard_penalty),
        extra_reads: extra_reads.len(),
        role_count: chosen.len() + usize::from(remaining > 0),
    }
}

fn greedy_cover(
    candidates: &[usize],
    profiles: &[RoleProfile<'_>],
    k: usize,
) -> Option<Vec<usize>> {
    let mut covered = vec![false; k];
    let mut chosen = Vec::new();
    while covered.iter().any(|&c| !c) {
        let best = candidates
            .iter()
            .copied()
            .filter(|r| !chosen.contains(r))
            .filter(|&r| (0..k).any(|idx| !covered[idx] && profiles[r].covers(idx)))
            .min_by(|&a, &b| {
                let score = |r: usize| {
                    let newly_full = (0..k)
                        .filter(|&i| !covered[i] && profiles[r].full_allow[i])
                        .count();
                    let newly_any = (0..k)
                        .filter(|&i| !covered[i] && profiles[r].covers(i))
                        .count();
                    let newly_scoped = newly_any.saturating_sub(newly_full);
                    let writes = profiles[r].extra_writes.len() + profiles[r].wildcard_penalty;
                    (
                        newly_scoped,
                        writes,
                        profiles[r].extra_reads.len(),
                        std::cmp::Reverse(newly_any),
                        profiles[r].name.as_str(),
                        profiles[r].id.as_str(),
                    )
                };
                score(a).cmp(&score(b))
            })?;
        chosen.push(best);
        for (idx, cov) in covered.iter_mut().enumerate() {
            if profiles[best].covers(idx) {
                *cov = true;
            }
        }
    }
    Some(chosen)
}

fn sort_role_set(indices: &mut [usize], profiles: &[RoleProfile<'_>]) {
    indices.sort_by(|&a, &b| {
        profiles[a]
            .name
            .cmp(&profiles[b].name)
            .then_with(|| profiles[a].id.cmp(&profiles[b].id))
    });
}

fn build_request_command(role_ids: &[String], org_id: &str, explicit_org: bool) -> String {
    let mut parts = vec!["clickhousectl cloud access request".to_string()];
    if explicit_org {
        parts.push(format!("--org {org_id}"));
    }
    if !role_ids.is_empty() {
        let perms = role_ids
            .iter()
            .map(|id| format!("role:{id}"))
            .collect::<Vec<_>>()
            .join(",");
        parts.push(format!("--perms {perms}"));
    }
    parts.push("--purpose \"<what, why; max 200 chars>\"".to_string());
    parts.join(" ")
}

fn build_plan(
    org_id: &str,
    explicit_org: bool,
    resolved: &[ResolvedCommand],
    needed: &[NeededPermission],
    assignable_roles: &[AssignableRole],
    active_key: Option<&ActiveSavedKey>,
) -> PlanOutput {
    let mut notes = collect_command_notes(resolved);
    let any_needs_api_key = resolved.iter().any(|cmd| cmd.needs_api_key);
    if !any_needs_api_key && active_key.is_some() {
        notes.push(
            "All listed commands also work under OAuth; clear the active project key with `cloud auth logout --api-keys`, or request a wider key below."
                .to_string(),
        );
    }

    let undeclared_api_key_cmds: Vec<&str> = resolved
        .iter()
        .filter(|cmd| {
            cmd.needs_api_key
                && cmd.required.is_empty()
                && !cmd.conditional.iter().any(|c| c.included)
        })
        .map(|cmd| cmd.path.as_str())
        .collect();

    let commands: Vec<CommandSummary> =
        resolved.iter().map(CommandSummary::from_resolved).collect();

    if needed.is_empty() {
        if any_needs_api_key {
            for path in &undeclared_api_key_cmds {
                notes.push(format!(
                    "`cloud {path}`: requires an API key, but the Cloud API declares no named permission for it; inspect `cloud access roles` to propose a role, or omit `--perms` so the approver chooses in the browser."
                ));
            }
            return PlanOutput {
                organization_id: org_id.to_string(),
                status: PlanStatus::Ready,
                command: Some(build_request_command(&[], org_id, explicit_org)),
                requested_role_ids: Vec::new(),
                roles: Vec::new(),
                candidates: Vec::new(),
                commands,
                uncovered: Vec::new(),
                notes,
            };
        }
        // Read-only commands with no named permissions (e.g. only `clickhouse list` under a saved key).
        if resolved.iter().any(|c| c.path == "clickhouse list") {
            notes.push(
                "`cloud clickhouse list` declares no named OpenAPI permission, but returns an empty list if the key lacks control-plane:service:view."
                    .to_string(),
            );
        }
        return PlanOutput {
            organization_id: org_id.to_string(),
            status: PlanStatus::NotNeeded,
            command: None,
            requested_role_ids: Vec::new(),
            roles: Vec::new(),
            candidates: Vec::new(),
            commands,
            uncovered: Vec::new(),
            notes,
        };
    }

    for path in &undeclared_api_key_cmds {
        notes.push(format!(
            "`cloud {path}`: requires an API key, but the Cloud API declares no named permission for it; verify the selected roles cover it or inspect `cloud access roles`."
        ));
    }

    let needed_set: BTreeSet<&str> = needed.iter().map(|n| n.permission.as_str()).collect();
    let universe = build_permission_universe(assignable_roles, needed);
    let profiles: Vec<RoleProfile<'_>> = assignable_roles
        .iter()
        .map(|role| profile_role(role, needed, &needed_set, &universe, org_id))
        .collect();

    let candidates: Vec<usize> = profiles
        .iter()
        .enumerate()
        .filter(|(_, p)| !p.disqualified && p.covers_any())
        .map(|(i, _)| i)
        .collect();

    // Check which needed permissions cannot be covered by any non-disqualified role.
    let uncovered: Vec<UncoveredPermission> = needed
        .iter()
        .enumerate()
        .filter(|(idx, _)| !candidates.iter().any(|&r| profiles[r].covers(*idx)))
        .map(|(_, need)| UncoveredPermission {
            permission: need.permission.clone(),
            commands: need.commands.clone(),
        })
        .collect();

    if !uncovered.is_empty() {
        return PlanOutput {
            organization_id: org_id.to_string(),
            status: PlanStatus::Uncovered,
            command: None,
            requested_role_ids: Vec::new(),
            roles: Vec::new(),
            candidates: Vec::new(),
            commands,
            uncovered,
            notes,
        };
    }

    let pruned = prune_dominated(candidates, &profiles);

    // Phase 1: try an exact zero-caveat cover using only full_allow roles with no partial DENY.
    let tier1_candidates: Vec<usize> = pruned
        .iter()
        .copied()
        .filter(|&r| {
            profiles[r].full_allow.iter().any(|&v| v)
                && !profiles[r].partial_deny.iter().any(|&d| d)
        })
        .collect();
    let tier1_feasible = (0..needed.len()).all(|idx| {
        tier1_candidates
            .iter()
            .any(|&r| profiles[r].full_allow[idx])
    });

    let mut chosen_buf = Vec::new();
    let mut covered_buf = vec![false; needed.len()];
    let mut state = if tier1_feasible {
        let mut s = SearchState {
            profiles: &profiles,
            candidates: &tier1_candidates,
            k: needed.len(),
            require_full: true,
            best_cost: None,
            best_solutions: Vec::new(),
            nodes: 0,
            exhausted: false,
        };
        s.search(&mut chosen_buf, &mut covered_buf);
        s
    } else {
        SearchState {
            profiles: &profiles,
            candidates: &pruned,
            k: needed.len(),
            require_full: false,
            best_cost: None,
            best_solutions: Vec::new(),
            nodes: 0,
            exhausted: false,
        }
    };
    if state.best_solutions.is_empty() {
        chosen_buf.clear();
        covered_buf.fill(false);
        state = SearchState {
            profiles: &profiles,
            candidates: &pruned,
            k: needed.len(),
            require_full: false,
            best_cost: None,
            best_solutions: Vec::new(),
            nodes: 0,
            exhausted: false,
        };
        state.search(&mut chosen_buf, &mut covered_buf);
    }

    let mut solutions = if state.best_solutions.is_empty() {
        greedy_cover(&pruned, &profiles, needed.len())
            .into_iter()
            .collect()
    } else {
        state.best_solutions
    };
    for sol in &mut solutions {
        sort_role_set(sol, &profiles);
    }
    solutions.sort_by(|a, b| {
        let key = |sol: &[usize]| {
            sol.iter()
                .map(|&r| (profiles[r].name.as_str(), profiles[r].id.as_str()))
                .collect::<Vec<_>>()
        };
        key(a).cmp(&key(b))
    });
    solutions.dedup();

    let best_cost = state
        .best_cost
        .unwrap_or_else(|| evaluate_subset(&solutions[0], &profiles, needed.len()));

    // When only resource-scoped / partially-denied roles can cover the task AND multiple tied
    // solutions have different resource scopes (`on`), avoid guessing (e.g. Dev vs Prod).
    if best_cost.caveats > 0 && solutions.len() > 1 {
        let distinct_scopes: BTreeSet<Vec<Vec<String>>> = solutions
            .iter()
            .map(|sol| sol.iter().map(|&r| profiles[r].on.clone()).collect())
            .collect();
        if distinct_scopes.len() > 1 {
            let candidates: Vec<CandidateOption> = solutions
                .iter()
                .map(|sol| {
                    let role_ids: Vec<String> =
                        sol.iter().map(|&r| profiles[r].id.clone()).collect();
                    CandidateOption {
                        command: build_request_command(&role_ids, org_id, explicit_org),
                        roles: sol
                            .iter()
                            .map(|&r| PlannedRole::from_profile(&profiles[r], needed))
                            .collect(),
                    }
                })
                .collect();
            notes.push(
                "Only resource-scoped roles cover these permissions, with multiple matching scopes. Pick the option matching your target resource (or pass `--clickhouse <UUID>` / `--postgres <UUID>` in `--for`)."
                    .to_string(),
            );
            return PlanOutput {
                organization_id: org_id.to_string(),
                status: PlanStatus::Ambiguous,
                command: None,
                requested_role_ids: Vec::new(),
                roles: Vec::new(),
                candidates,
                commands,
                uncovered: Vec::new(),
                notes,
            };
        }
    }

    let winner = &solutions[0];
    let role_ids: Vec<String> = winner.iter().map(|&r| profiles[r].id.clone()).collect();
    let planned_roles: Vec<PlannedRole> = winner
        .iter()
        .map(|&r| PlannedRole::from_profile(&profiles[r], needed))
        .collect();

    // Surface caveats when the unique best cover relies on resource-scoped or partially-denied roles.
    if best_cost.caveats > 0 {
        for &r in winner {
            let p = &profiles[r];
            let has_scoped = (0..needed.len()).any(|i| !p.full_allow[i] && p.scoped_allow[i]);
            if has_scoped && !p.on.is_empty() {
                notes.push(format!(
                    "Role '{}' ({}) is resource-scoped ({}); verify it covers your target resource.",
                    p.name,
                    p.id,
                    p.on.join(", ")
                ));
            }
            if p.partial_deny.iter().any(|&d| d) && !p.denied.is_empty() {
                notes.push(format!(
                    "Role '{}' ({}) has DENY policies ({}); verify your target resource is not excluded.",
                    p.name,
                    p.id,
                    p.denied.join(", ")
                ));
            }
        }
    }

    let selected_allows = |permission: &str| {
        let allowed = winner
            .iter()
            .any(|&r| profiles[r].allows_permission(permission));
        let denied = winner.iter().any(|&r| {
            profiles[r].raw.policies.iter().flatten().any(|pol| {
                matches!(pol.allow_deny, Some(RBACPolicyAllowdeny::DENY))
                    && pol
                        .permissions
                        .iter()
                        .flatten()
                        .any(|p| permission_matches(p, permission))
            })
        });
        allowed && !denied
    };

    // Warn if `clickhouse list` is included in the task but the selected roles lack `service:view`.
    if resolved.iter().any(|c| c.path == "clickhouse list")
        && !selected_allows("control-plane:service:view")
    {
        notes.push(
            "`cloud clickhouse list`: selected roles lack control-plane:service:view; an empty list may mean no access."
                .to_string(),
        );
    }

    // Note unpassed flag/name conditionals ONLY when the selected roles do not already cover them.
    for cmd in resolved {
        for cond in &cmd.conditional {
            if !cond.included && !selected_allows(&cond.permission) {
                let note = format!(
                    "`cloud {}` ({}): also needs {} (include the flag in `--for` if needed).",
                    cmd.path, cond.when, cond.permission
                );
                if !notes.contains(&note) {
                    notes.push(note);
                }
            }
        }
    }

    let command = build_request_command(&role_ids, org_id, explicit_org);

    PlanOutput {
        organization_id: org_id.to_string(),
        status: PlanStatus::Ready,
        command: Some(command),
        requested_role_ids: role_ids,
        roles: planned_roles,
        candidates: Vec::new(),
        commands,
        uncovered: Vec::new(),
        notes,
    }
}

// ---------------------------------------------------------------------------
// Output types & rendering (human + JSON)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum PlanStatus {
    Ready,
    NotNeeded,
    Uncovered,
    Ambiguous,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct PlanOutput {
    organization_id: String,
    status: PlanStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    command: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    requested_role_ids: Vec<String>,
    roles: Vec<PlannedRole>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    candidates: Vec<CandidateOption>,
    commands: Vec<CommandSummary>,
    uncovered: Vec<UncoveredPermission>,
    notes: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct PlannedRole {
    id: String,
    name: String,
    covers: Vec<String>,
    extra_writes: Vec<String>,
    on: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    denied: Vec<String>,
}

impl PlannedRole {
    fn from_profile(profile: &RoleProfile<'_>, needed: &[NeededPermission]) -> Self {
        let covers = needed
            .iter()
            .enumerate()
            .filter(|(idx, _)| profile.covers(*idx))
            .map(|(_, need)| need.permission.clone())
            .collect();
        Self {
            id: profile.id.clone(),
            name: profile.name.clone(),
            covers,
            extra_writes: profile.extra_write_labels.clone(),
            on: profile.on.clone(),
            denied: profile.denied.clone(),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct CandidateOption {
    command: String,
    roles: Vec<PlannedRole>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct CommandSummary {
    command: String,
    input: String,
    required: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    conditional: Vec<ConditionalSummary>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    oauth_only: bool,
}

impl CommandSummary {
    fn from_resolved(cmd: &ResolvedCommand) -> Self {
        Self {
            command: format!("cloud {}", cmd.path),
            input: cmd.input.clone(),
            required: cmd.required.clone(),
            conditional: cmd
                .conditional
                .iter()
                .map(|c| ConditionalSummary {
                    when: c.when.clone(),
                    permission: c.permission.clone(),
                    included: c.included,
                })
                .collect(),
            oauth_only: cmd.oauth_only,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ConditionalSummary {
    when: String,
    permission: String,
    included: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct UncoveredPermission {
    permission: String,
    commands: Vec<String>,
}

fn short_permission(perm: &str) -> &str {
    perm.strip_prefix("control-plane:").unwrap_or(perm)
}

fn write_role_block(out: &mut String, role: &PlannedRole, indent: &str) {
    let _ = writeln!(out, "{indent}{}  {}", role.name, role.id);
    let covers: Vec<_> = role.covers.iter().map(|p| short_permission(p)).collect();
    let _ = writeln!(out, "{indent}  covers        {}", covers.join(", "));
    if role.extra_writes.is_empty() {
        let _ = writeln!(out, "{indent}  extra writes  none");
    } else {
        let extras: Vec<_> = role
            .extra_writes
            .iter()
            .map(|p| short_permission(p))
            .collect();
        let _ = writeln!(out, "{indent}  extra writes  {}", extras.join(", "));
    }
    if !role.on.is_empty() {
        let _ = writeln!(out, "{indent}  on            {}", role.on.join(", "));
    }
    if !role.denied.is_empty() {
        let _ = writeln!(out, "{indent}  denied        {}", role.denied.join(", "));
    }
}

impl fmt::Display for PlanOutput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut out = format!("Organization: {}\n", self.organization_id);
        match self.status {
            PlanStatus::Ready => {
                if let Some(command) = &self.command {
                    let _ = writeln!(out, "\nRun:\n  {command}");
                }
                if !self.roles.is_empty() {
                    let _ = writeln!(out, "\nRoles ({}):", self.roles.len());
                    for role in &self.roles {
                        write_role_block(&mut out, role, "  ");
                    }
                }
            }
            PlanStatus::NotNeeded => {
                let _ = writeln!(out, "\nNo access request needed.");
            }
            PlanStatus::Uncovered => {
                let _ = writeln!(
                    out,
                    "\nCannot plan a full access request: your assignable roles do not cover every required permission."
                );
                let _ = writeln!(out, "\nUncovered permissions:");
                for item in &self.uncovered {
                    let _ = writeln!(
                        out,
                        "  {}  (needed by: {})",
                        item.permission,
                        item.commands.join(", ")
                    );
                }
                let _ = writeln!(
                    out,
                    "\nInspect available roles with `clickhousectl cloud access roles`, or ask an organization administrator for a role covering those permissions."
                );
            }
            PlanStatus::Ambiguous => {
                let _ = writeln!(
                    out,
                    "\nMultiple resource-scoped role options match; pick the one for your target resource:"
                );
                for (index, option) in self.candidates.iter().enumerate() {
                    let _ = writeln!(out, "\nOption {}:", index + 1);
                    for role in &option.roles {
                        write_role_block(&mut out, role, "  ");
                    }
                    let _ = writeln!(out, "  Run:\n    {}", option.command);
                }
            }
        }
        if !self.notes.is_empty() {
            let _ = writeln!(out, "\nNotes:");
            for note in &self.notes {
                let _ = writeln!(out, "  - {note}");
            }
        }
        f.write_str(&out)
    }
}

// ---------------------------------------------------------------------------
// Unit tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::Commands;
    use clap::Parser;

    fn roles_from(value: serde_json::Value) -> Vec<AssignableRole> {
        serde_json::from_value(value).unwrap()
    }

    const ORG: &str = "11111111-2222-4333-8444-555555555555";
    const ROLE_SERVICE_MANAGER: &str = "00000000-0000-4000-8000-000000000001";
    const ROLE_VIEWER: &str = "00000000-0000-4000-8000-000000000002";
    const ROLE_CLICKPIPES: &str = "00000000-0000-4000-8000-000000000003";
    const ROLE_QUERY_ENDPOINTS: &str = "00000000-0000-4000-8000-000000000004";
    const ROLE_SERVICE_ADMIN: &str = "00000000-0000-4000-8000-000000000005";
    const ROLE_SUPER_ADMIN: &str = "00000000-0000-4000-8000-000000000006";

    fn standard_roles() -> Vec<AssignableRole> {
        roles_from(serde_json::json!([
            {
                "id": ROLE_SUPER_ADMIN,
                "name": "Super Admin",
                "type": "system",
                "policies": [
                    {"allowDeny": "ALLOW", "permissions": ["*"], "resources": ["*"]}
                ]
            },
            {
                "id": ROLE_SERVICE_ADMIN,
                "name": "Service Admin",
                "type": "system",
                "policies": [
                    {"allowDeny": "ALLOW", "permissions": ["control-plane:service:*", "control-plane:organization:create-service"], "resources": ["instance/*", "organization/*"]}
                ]
            },
            {
                "id": ROLE_SERVICE_MANAGER,
                "name": "Service Manager",
                "type": "custom",
                "policies": [
                    {"allowDeny": "ALLOW", "permissions": ["control-plane:organization:create-service", "control-plane:service:manage", "control-plane:service:view"], "resources": ["instance/*", "organization/*"]}
                ]
            },
            {
                "id": ROLE_VIEWER,
                "name": "Viewer",
                "type": "system",
                "policies": [
                    {"allowDeny": "ALLOW", "permissions": ["control-plane:service:view"], "resources": ["instance/*"]}
                ]
            },
            {
                "id": ROLE_CLICKPIPES,
                "name": "ClickPipes Manager",
                "type": "custom",
                "policies": [
                    {"allowDeny": "ALLOW", "permissions": ["control-plane:service:manage-clickpipes", "sql-console:database:access"], "resources": ["instance/*"]}
                ]
            },
            {
                "id": ROLE_QUERY_ENDPOINTS,
                "name": "Query Endpoint Manager",
                "type": "custom",
                "policies": [
                    {"allowDeny": "ALLOW", "permissions": ["control-plane:service:manage-query-api-endpoints", "control-plane:service:view-query-api-endpoints"], "resources": ["instance/*"]}
                ]
            }
        ]))
    }

    fn run_plan(inputs: &[&str], roles: &[AssignableRole], explicit_org: bool) -> PlanOutput {
        run_plan_with_pins(inputs, roles, explicit_org, &PinnedTargets::default(), None)
    }

    fn run_plan_with_pins(
        inputs: &[&str],
        roles: &[AssignableRole],
        explicit_org: bool,
        pins: &PinnedTargets,
        active_key: Option<&ActiveSavedKey>,
    ) -> PlanOutput {
        let strings: Vec<String> = inputs.iter().map(|s| (*s).to_string()).collect();
        let parsed = parse_commands(&strings).unwrap();
        let resolved = resolve_all_commands(&parsed, pins);
        let needed = collect_needed_permissions(&resolved);
        if !resolved.iter().any(|c| c.needs_api_key)
            && let Some(out) = try_not_needed(ORG, &resolved, &needed, active_key)
        {
            return out;
        }
        build_plan(ORG, explicit_org, &resolved, &needed, roles, active_key)
    }

    #[test]
    fn parses_prefixes_aliases_global_flags_and_command_flags() {
        let parsed = parse_commands(&[
            "clickhouse create --wait".into(),
            "cloud ch delete --force --clickhouse my-svc".into(),
            "clickhousectl cloud service update --deletion-protection=true".into(),
            "chctl cloud --org acme pg update --size m7i.large --wait".into(),
            "cloud clickhouse query -q 'SELECT 1'".into(),
            "clickhouse client -- --query 'SELECT 1'".into(),
        ])
        .unwrap();

        assert_eq!(parsed[0].path, "clickhouse create");
        assert_eq!(parsed[0].flags, [("wait".to_string(), None)]);

        assert_eq!(parsed[1].path, "clickhouse delete");
        assert_eq!(
            parsed[1].flags,
            [
                ("force".to_string(), None),
                ("clickhouse".to_string(), Some("my-svc".to_string())),
            ]
        );

        assert_eq!(parsed[2].path, "clickhouse update");
        assert_eq!(
            parsed[2].flags,
            [("deletion-protection".to_string(), Some("true".to_string()))]
        );

        assert_eq!(parsed[3].path, "postgres update");
        assert_eq!(
            parsed[3].flags,
            [
                ("org".to_string(), Some("acme".to_string())),
                ("size".to_string(), Some("m7i.large".to_string())),
                ("wait".to_string(), None),
            ]
        );

        assert_eq!(parsed[4].path, "clickhouse query");
        assert_eq!(
            parsed[4].flags,
            [("query".to_string(), Some("SELECT 1".to_string()))]
        );

        assert_eq!(parsed[5].path, "clickhouse client");
        assert!(parsed[5].flags.is_empty());
    }

    #[test]
    fn rejects_empty_malformed_non_cloud_group_and_unknown_inputs_as_usage() {
        for bad in [
            "",
            "   ",
            "clickhouse 'unclosed",
            "clickhousectl",
            "cloud",
            "local clickhouse start",
            "search ip allow",
            "clickhouse",
            "cloud clickstack",
            "clickhouse deploy",
            "clickhouse create --waite",
            "clickhouse create --help",
            "clickhouse create -h",
            "clickhouse create unexpected-positional",
        ] {
            let err = parse_commands(&[bad.to_string()]).unwrap_err();
            assert_eq!(
                err.kind,
                crate::cloud::client::CloudErrorKind::Usage,
                "{bad:?}: {err}"
            );
        }

        // Typo and group errors name actionable suggestions.
        let typo = parse_commands(&["clickhouse crete".into()]).unwrap_err();
        assert!(typo.message.contains("clickhouse create"), "{typo}");
        let flag_typo = parse_commands(&["clickhouse create --waite".into()]).unwrap_err();
        assert!(flag_typo.message.contains("--wait"), "{flag_typo}");
        let group = parse_commands(&["clickstack".into()]).unwrap_err();
        assert!(group.message.contains("cloud clickstack"), "{group}");
    }

    #[test]
    fn smart_conditionals_respect_passed_flags_name_lookups_and_special_rules() {
        let empty = PinnedTargets::default();

        // Plain `clickhouse create` omits `--wait`, BYOC profile (`organization:view`), and `--deletion-protection`.
        let plain = resolve_all_commands(
            &parse_commands(&["clickhouse create".into()]).unwrap(),
            &empty,
        );
        let needed_plain: Vec<_> = collect_needed_permissions(&plain)
            .into_iter()
            .map(|n| n.permission)
            .collect();
        assert_eq!(
            needed_plain,
            [
                "control-plane:organization:create-service",
                "control-plane:service:manage",
            ]
        );

        // Passing `--wait`, `--byoc-id`, and `--deletion-protection` activates each conditional.
        let full = resolve_all_commands(
            &parse_commands(&[
                "clickhouse create --wait --byoc-id b-1 --deletion-protection".into(),
            ])
            .unwrap(),
            &empty,
        );
        let needed_full: Vec<_> = collect_needed_permissions(&full)
            .into_iter()
            .map(|n| n.permission)
            .collect();
        assert_eq!(
            needed_full,
            [
                "control-plane:organization:create-service",
                "control-plane:organization:view",
                "control-plane:service:delete",
                "control-plane:service:manage",
                "control-plane:service:view",
            ]
        );

        // `clickhouse query` includes `first use` and `service ID` by default.
        let query = resolve_all_commands(
            &parse_commands(&["clickhouse query".into()]).unwrap(),
            &empty,
        );
        let needed_query: Vec<_> = collect_needed_permissions(&query)
            .into_iter()
            .map(|n| n.permission)
            .collect();
        assert!(needed_query.contains(&"control-plane:service:view".to_string()));
        assert!(
            needed_query.contains(&"control-plane:service:manage-query-api-endpoints".to_string())
        );

        // `udf attach` omits `--wake` and `--wait` conditionals unless those flags are passed.
        let attach_plain =
            resolve_all_commands(&parse_commands(&["udf attach".into()]).unwrap(), &empty);
        let attach_plain_perms: Vec<_> = collect_needed_permissions(&attach_plain)
            .into_iter()
            .map(|n| n.permission)
            .collect();
        assert_eq!(
            attach_plain_perms,
            ["control-plane:organization:manage-udfs"]
        );

        let attach_full = resolve_all_commands(
            &parse_commands(&["udf attach --wake --wait".into()]).unwrap(),
            &empty,
        );
        let attach_full_perms: Vec<_> = collect_needed_permissions(&attach_full)
            .into_iter()
            .map(|n| n.permission)
            .collect();
        assert_eq!(
            attach_full_perms,
            [
                "control-plane:organization:manage-udfs",
                "control-plane:organization:view-udfs",
                "control-plane:service:view",
            ]
        );

        // Name lookup triggers for a name, not a UUID.
        let by_name = resolve_all_commands(
            &parse_commands(&["query-api-endpoint update --endpoint my-ep".into()]).unwrap(),
            &empty,
        );
        assert!(
            collect_needed_permissions(&by_name)
                .iter()
                .any(|n| n.permission == "control-plane:service:view-query-api-endpoints")
        );
        let by_id = resolve_all_commands(
            &parse_commands(&[
                "query-api-endpoint update --endpoint 11111111-2222-4333-8444-555555555555".into(),
            ])
            .unwrap(),
            &empty,
        );
        assert!(
            !collect_needed_permissions(&by_id)
                .iter()
                .any(|n| n.permission == "control-plane:service:view-query-api-endpoints")
        );
    }

    #[test]
    fn picks_narrowest_multi_role_combination_over_broad_and_wildcard_roles() {
        let plan = run_plan(
            &[
                "clickhouse create --wait",
                "clickpipe create kafka",
                "clickhouse query",
            ],
            &standard_roles(),
            false,
        );
        assert_eq!(plan.status, PlanStatus::Ready);
        let ids: BTreeSet<&str> = plan.requested_role_ids.iter().map(String::as_str).collect();
        assert_eq!(
            ids,
            BTreeSet::from([ROLE_SERVICE_MANAGER, ROLE_CLICKPIPES, ROLE_QUERY_ENDPOINTS])
        );

        // Emitted command must parse cleanly through clap.
        let cmd = plan.command.as_deref().unwrap();
        let argv = shlex::split(cmd).unwrap();
        let parsed = Cli::try_parse_from(&argv).unwrap();
        let Commands::Cloud(cloud) = parsed.command else {
            panic!("expected cloud command");
        };
        assert_eq!(cloud.org, None);

        // With explicit --org, the emitted command carries --org <org_id>.
        let with_org = run_plan(&["clickhouse create"], &standard_roles(), true);
        let cmd_with_org = with_org.command.as_deref().unwrap();
        let argv = shlex::split(cmd_with_org).unwrap();
        let Commands::Cloud(cloud) = Cli::try_parse_from(&argv).unwrap().command else {
            panic!("expected cloud command");
        };
        assert_eq!(cloud.org.as_deref(), Some(ORG));
    }

    #[test]
    fn disqualifies_roles_that_deny_any_needed_permission() {
        let roles = roles_from(serde_json::json!([
            {
                "id": ROLE_SERVICE_MANAGER,
                "name": "Service Manager (denies clickpipes)",
                "type": "custom",
                "policies": [
                    {"allowDeny": "ALLOW", "permissions": ["control-plane:service:manage"], "resources": ["instance/*"]},
                    {"allowDeny": "DENY", "permissions": ["control-plane:service:manage-clickpipes"], "resources": ["instance/*"]}
                ]
            },
            {
                "id": ROLE_CLICKPIPES,
                "name": "ClickPipes Manager",
                "type": "custom",
                "policies": [
                    {"allowDeny": "ALLOW", "permissions": ["control-plane:service:manage-clickpipes"], "resources": ["instance/*"]}
                ]
            },
            {
                "id": ROLE_SERVICE_ADMIN,
                "name": "Service Admin",
                "type": "system",
                "policies": [
                    {"allowDeny": "ALLOW", "permissions": ["control-plane:service:manage", "control-plane:service:manage-clickpipes", "control-plane:service:delete"], "resources": ["instance/*"]}
                ]
            }
        ]));

        // Because ROLE_SERVICE_MANAGER denies manage-clickpipes, combining it with ROLE_CLICKPIPES
        // would fail at runtime; the solver must fall back to ROLE_SERVICE_ADMIN.
        let plan = run_plan(
            &["clickhouse reset-password", "clickpipe list"],
            &roles,
            false,
        );
        assert_eq!(plan.status, PlanStatus::Ready);
        assert_eq!(plan.requested_role_ids, [ROLE_SERVICE_ADMIN]);
    }

    #[test]
    fn reports_uncovered_permissions_without_emitting_a_command() {
        let roles = roles_from(serde_json::json!([
            {
                "id": ROLE_VIEWER,
                "name": "Viewer",
                "type": "system",
                "policies": [
                    {"allowDeny": "ALLOW", "permissions": ["control-plane:service:view"], "resources": ["instance/*"]}
                ]
            }
        ]));
        let plan = run_plan(&["clickhouse create", "org update"], &roles, false);
        assert_eq!(plan.status, PlanStatus::Uncovered);
        assert!(plan.command.is_none());
        let missing: Vec<&str> = plan
            .uncovered
            .iter()
            .map(|u| u.permission.as_str())
            .collect();
        assert_eq!(
            missing,
            [
                "control-plane:organization:create-service",
                "control-plane:organization:manage",
                "control-plane:service:manage",
            ]
        );
        let human = plan.to_string();
        for perm in missing {
            assert!(human.contains(perm), "{human}");
        }
    }

    #[test]
    fn distinguishes_ambiguous_scoped_roles_from_pinned_or_explicit_target_match() {
        const DEV_SVC: &str = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
        const PROD_SVC: &str = "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb";
        const DEV_ROLE: &str = "10000000-0000-4000-8000-000000000001";
        const PROD_ROLE: &str = "10000000-0000-4000-8000-000000000002";

        let roles = roles_from(serde_json::json!([
            {
                "id": DEV_ROLE,
                "name": "Dev Manager",
                "type": "custom",
                "policies": [
                    {"allowDeny": "ALLOW", "permissions": ["control-plane:service:manage"], "resources": [format!("instance/{DEV_SVC}")]}
                ]
            },
            {
                "id": PROD_ROLE,
                "name": "Prod Manager",
                "type": "custom",
                "policies": [
                    {"allowDeny": "ALLOW", "permissions": ["control-plane:service:manage"], "resources": [format!("instance/{PROD_SVC}")]}
                ]
            }
        ]));

        // Without a known service ID, the planner refuses to guess between Dev and Prod.
        let ambiguous = run_plan(&["clickhouse reset-password"], &roles, false);
        assert_eq!(ambiguous.status, PlanStatus::Ambiguous);
        assert!(ambiguous.command.is_none());
        assert_eq!(ambiguous.candidates.len(), 2);

        // Passing `--clickhouse <UUID>` resolves cleanly to Dev Manager.
        let targeted = run_plan(
            &[&format!("clickhouse reset-password --clickhouse {DEV_SVC}")],
            &roles,
            false,
        );
        assert_eq!(targeted.status, PlanStatus::Ready);
        assert_eq!(targeted.requested_role_ids, [DEV_ROLE]);

        // A project pin also resolves cleanly to Prod Manager.
        let pinned = run_plan_with_pins(
            &["clickhouse reset-password"],
            &roles,
            false,
            &PinnedTargets {
                clickhouse: Some(PROD_SVC.to_string()),
                postgres: None,
            },
            None,
        );
        assert_eq!(pinned.status, PlanStatus::Ready);
        assert_eq!(pinned.requested_role_ids, [PROD_ROLE]);
    }

    #[test]
    fn read_only_commands_and_oauth_only_commands_report_not_needed_when_on_oauth() {
        let plan = run_plan(
            &["clickhouse list", "clickhouse get"],
            &standard_roles(),
            false,
        );
        assert_eq!(plan.status, PlanStatus::NotNeeded);
        assert!(plan.command.is_none());
        assert!(plan.roles.is_empty());

        // `postgres query` is OAuth-only.
        let pg = run_plan(&["postgres query"], &standard_roles(), false);
        assert_eq!(pg.status, PlanStatus::NotNeeded);
        assert!(pg.commands[0].oauth_only);

        // API-key-only reads (`clickstack`) still require a key.
        let cs = run_plan(&["clickstack source list"], &standard_roles(), false);
        assert_eq!(cs.status, PlanStatus::Ready);
        assert!(cs.command.is_some());

        // Under a saved key lacking `service:view`, `clickhouse get` plans a role and notes OAuth fallback.
        let narrow_key = ActiveSavedKey {
            grant: Some(AccessGrant {
                api_key: "k".into(),
                key_id: "kid".into(),
                organization_id: ORG.into(),
                request_id: "req".into(),
                expires_at: None,
                roles: vec![crate::cloud::grant::GrantedRole {
                    id: ROLE_CLICKPIPES.into(),
                    name: Some("ClickPipes Manager".into()),
                    policies: Some(vec![crate::cloud::grant::GrantPolicy {
                        effect: "ALLOW".into(),
                        permissions: vec!["control-plane:service:manage-clickpipes".into()],
                        resources: vec!["instance/*".into()],
                    }]),
                }],
            }),
        };
        let under_narrow = run_plan_with_pins(
            &["clickhouse get"],
            &standard_roles(),
            false,
            &PinnedTargets::default(),
            Some(&narrow_key),
        );
        assert_eq!(under_narrow.status, PlanStatus::Ready);
        assert_eq!(under_narrow.requested_role_ids, [ROLE_VIEWER]);
        assert!(
            under_narrow
                .notes
                .iter()
                .any(|n| n.contains("cloud auth logout --api-keys"))
        );
    }

    #[test]
    fn notes_unpassed_flag_conditionals_only_when_not_already_covered() {
        // `clickhouse create` without `--wait`: a create-only role lacks `service:view` (`With --wait`)
        // and `organization:view` (`Dynamic BYOC profile`).
        let create_only = "00000000-0000-4000-8000-000000000010";
        let roles = roles_from(serde_json::json!([
            {
                "id": create_only,
                "name": "Service Creator",
                "type": "custom",
                "policies": [
                    {"allowDeny": "ALLOW", "permissions": ["control-plane:organization:create-service", "control-plane:service:manage"], "resources": ["instance/*", "organization/*"]}
                ]
            }
        ]));
        let plan = run_plan(&["clickhouse create"], &roles, false);
        assert_eq!(plan.status, PlanStatus::Ready);
        assert!(
            plan.notes
                .iter()
                .any(|n| n.contains("With --wait") && n.contains("control-plane:service:view")),
            "{:?}",
            plan.notes
        );

        // When the selected role already grants `service:view`, `With --wait` is not noisy in notes.
        let plan_with_view = run_plan(&["clickhouse create"], &standard_roles(), false);
        assert_eq!(plan_with_view.status, PlanStatus::Ready);
        assert!(
            !plan_with_view
                .notes
                .iter()
                .any(|n| n.contains("With --wait")),
            "{:?}",
            plan_with_view.notes
        );
    }

    #[test]
    fn api_key_commands_with_no_declared_permissions_still_emit_a_request_command() {
        for cmd in [
            "clickhouse start",
            "clickhouse stop",
            "clickhouse wake",
            "org notifications",
        ] {
            let plan = run_plan(&[cmd], &standard_roles(), false);
            assert_eq!(plan.status, PlanStatus::Ready, "{cmd}");
            let emitted = plan.command.as_deref().unwrap();
            assert!(!emitted.contains("--perms"), "{cmd}: {emitted}");
            let argv = shlex::split(emitted).unwrap();
            Cli::try_parse_from(&argv).unwrap();
            assert!(
                plan.notes
                    .iter()
                    .any(|n| n.contains("declares no named permission")),
                "{cmd}: {:?}",
                plan.notes
            );
        }
    }

    #[test]
    fn every_command_needing_an_api_key_resolves_permissions_or_has_empty_openapi_permissions() {
        let empty = PinnedTargets::default();
        for decl in permissions::all_declarations() {
            if !command_needs_api_key(decl) {
                continue;
            }
            let parsed = ParsedCommand {
                input: decl.path.to_string(),
                path: decl.path.to_string(),
                flags: Vec::new(),
            };
            let resolved = resolve_one_command(&parsed, &empty);
            let needed = collect_needed_permissions(&[resolved]);
            let openapi_empty = !decl.required.is_empty()
                && decl
                    .required
                    .iter()
                    .all(|op| op.required_permissions.is_empty());
            assert!(
                !needed.is_empty() || openapi_empty,
                "cloud {} needs an API key but resolved 0 permissions despite non-empty OpenAPI permissions",
                decl.path
            );
        }
    }

    #[test]
    fn command_needs_api_key_matches_cloud_write_and_api_key_only_classification() {
        let cases: &[(&[&str], &str)] = &[
            (&["auth", "status"], "auth status"),
            (&["use", "--org", "acme"], "use"),
            (
                &["access", "plan", "--for", "clickhouse list"],
                "access plan",
            ),
            (&["access", "roles"], "access roles"),
            (&["access", "request", "--purpose", "why"], "access request"),
            (&["org", "list"], "org list"),
            (&["org", "get"], "org get"),
            (&["org", "notifications"], "org notifications"),
            (&["org", "byoc", "get", "--byoc", "b-1"], "org byoc get"),
            (&["org", "update", "--new-name", "x"], "org update"),
            (&["clickhouse", "list"], "clickhouse list"),
            (
                &["clickhouse", "get", "--clickhouse", "s"],
                "clickhouse get",
            ),
            (
                &["clickhouse", "start", "--clickhouse", "s"],
                "clickhouse start",
            ),
            (
                &["clickhouse", "create", "--name", "s"],
                "clickhouse create",
            ),
            (
                &["clickhouse", "query", "--query", "SELECT 1"],
                "clickhouse query",
            ),
            (&["postgres", "list"], "postgres list"),
            (
                &["postgres", "query", "--query", "SELECT 1"],
                "postgres query",
            ),
            (
                &["postgres", "delete", "--postgres", "p"],
                "postgres delete",
            ),
            (&["clickpipe", "list"], "clickpipe list"),
            (
                &["clickpipe", "delete", "--clickpipe", "p"],
                "clickpipe delete",
            ),
            (&["clickstack", "source", "list"], "clickstack source list"),
            (
                &["clickstack", "alert", "delete", "--alert", "a"],
                "clickstack alert delete",
            ),
            (&["backup", "list"], "backup list"),
            (
                &["backup", "bucket", "delete", "--clickhouse", "s"],
                "backup bucket delete",
            ),
            (&["udf", "list"], "udf list"),
            (&["udf", "delete", "--udf", "f"], "udf delete"),
            (&["query-api-endpoint", "list"], "query-api-endpoint list"),
            (
                &["query-api-endpoint", "delete", "--endpoint", "e"],
                "query-api-endpoint delete",
            ),
            (&["saved-query", "list"], "saved-query list"),
            (
                &["saved-query", "delete", "--saved-query", "q"],
                "saved-query delete",
            ),
            (&["key", "list"], "key list"),
            (&["key", "create", "--name", "k"], "key create"),
            (&["member", "list"], "member list"),
            (
                &["member", "notification-settings", "list", "--user-id", "u"],
                "member notification-settings list",
            ),
            (&["invitation", "list"], "invitation list"),
            (&["activity", "list"], "activity list"),
        ];
        for (argv, path) in cases {
            let mut full = vec!["chctl", "cloud"];
            full.extend_from_slice(argv);
            let Commands::Cloud(cloud) = Cli::try_parse_from(&full).unwrap().command else {
                panic!("expected cloud command");
            };
            let expected = cloud.command.is_write_command()
                || cloud.command.is_api_key_only()
                || *path == "clickhouse query";
            let decl = permissions::declaration(path).unwrap();
            assert_eq!(command_needs_api_key(decl), expected, "{path}");
        }
    }

    #[test]
    fn prefers_zero_caveat_multi_role_cover_over_scoped_role_masking() {
        const ROLE_MIXED: &str = "20000000-0000-4000-8000-000000000001";
        const ROLE_FULL_MANAGE: &str = "20000000-0000-4000-8000-000000000002";
        let roles = roles_from(serde_json::json!([
            {
                "id": ROLE_MIXED,
                "name": "Org Creator + Dev Manager",
                "type": "custom",
                "policies": [
                    {"allowDeny": "ALLOW", "permissions": ["control-plane:organization:create-service"], "resources": ["organization/*"]},
                    {"allowDeny": "ALLOW", "permissions": ["control-plane:service:manage"], "resources": ["instance/dev-only"]}
                ]
            },
            {
                "id": ROLE_FULL_MANAGE,
                "name": "All Services Manager",
                "type": "custom",
                "policies": [
                    {"allowDeny": "ALLOW", "permissions": ["control-plane:service:manage"], "resources": ["instance/*"]}
                ]
            }
        ]));
        // `ROLE_MIXED` covers `service:manage` only on `instance/dev-only`, so the solver
        // must add `ROLE_FULL_MANAGE` for a zero-caveat cover.
        let plan = run_plan(&["clickhouse create"], &roles, false);
        assert_eq!(plan.status, PlanStatus::Ready);
        let ids: BTreeSet<&str> = plan.requested_role_ids.iter().map(String::as_str).collect();
        assert_eq!(ids, BTreeSet::from([ROLE_MIXED, ROLE_FULL_MANAGE]));
    }

    #[test]
    fn plan_flag_parses_repeated_values_and_requires_at_least_one() {
        let err = Cli::try_parse_from(["chctl", "cloud", "access", "plan"])
            .err()
            .unwrap();
        assert_eq!(err.kind(), clap::error::ErrorKind::MissingRequiredArgument);

        let cli = Cli::try_parse_from([
            "chctl",
            "cloud",
            "access",
            "plan",
            "--for",
            "clickhouse create --wait",
            "--for",
            "clickhouse query",
        ])
        .unwrap();
        let Commands::Cloud(cloud) = cli.command else {
            panic!("expected cloud command");
        };
        let crate::cloud::cli::CloudCommands::Access {
            command: super::super::AccessCommands::Plan(args),
        } = cloud.command
        else {
            panic!("expected access plan");
        };
        assert_eq!(
            args.commands,
            ["clickhouse create --wait", "clickhouse query"]
        );
    }
}

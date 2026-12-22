//! Per-command Cloud API permission declarations rendered into clap help.
//!
//! Validated against the clap command tree and OpenAPI catalog, not the Rust
//! call graph; handler changes still require manual call-path review.

use clap::Command;
use clickhouse_cloud_api::meta::{OperationMetadata, operations};
use std::collections::{BTreeMap, BTreeSet};

pub(super) type Operations = &'static [&'static OperationMetadata];

/// The GET that tells a missing service from a missing subresource when a
/// request under a service answers 404 (see `CloudClient::request_on_service`
/// and `CloudClient::request_in_service`).
pub(super) const CONFIRM_SERVICE: Conditional =
    Conditional::new("If the request answers 404", &[&operations::INSTANCE_GET]);

/// The service list a `--clickhouse <NAME>` lookup needs (an ID or the pin needs none).
pub(super) const CLICKHOUSE_BY_NAME: Conditional =
    Conditional::name_lookup("clickhouse", &[&operations::INSTANCE_GET_LIST]);

/// The service list a `--postgres <NAME>` lookup needs (an ID or the pin needs none).
pub(super) const POSTGRES_BY_NAME: Conditional =
    Conditional::name_lookup("postgres", &[&operations::POSTGRES_SERVICE_GET_LIST]);

/// Calls organization resolution can add: the list behind an `--org <NAME>` lookup (an ID
/// or the pin needs none), and the one that tells a stale pin from a real refusal.
const ORGANIZATION: [Conditional; 2] = [
    Conditional::name_lookup("org", &[&operations::ORGANIZATION_GET_LIST]),
    Conditional::tolerated(
        "If the request is refused under the pinned organization",
        &[&operations::ORGANIZATION_GET_LIST],
    ),
];

#[derive(Clone, Copy, Debug)]
enum FlagCondition {
    /// The call happens whenever the flag is passed.
    Passed,
    /// The call resolves a name given to a unified `--<flag> <ID_OR_NAME>` selector.
    Name,
}

/// How `cloud access plan` decides whether a conditional permission group applies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PlanTrigger {
    /// Included by default when planning for the command.
    Always,
    /// Included only when `--<flag>` is passed in `--for`.
    WhenFlag(&'static str),
    /// Included only when at least one of these `--<flag>` flags is passed in `--for`.
    WhenAnyFlag(&'static [&'static str]),
    /// Included by default unless `--<flag>` is passed in `--for`.
    UnlessFlag(&'static str),
    /// Included only when `--<flag>` is passed in `--for` with a non-ID (name) value.
    WhenName(&'static str),
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Conditional {
    pub condition: &'static str,
    pub operations: Operations,
    flag: Option<(&'static str, FlagCondition)>,
    plan_trigger: PlanTrigger,
    rendered: bool,
}

impl Conditional {
    pub const fn new(condition: &'static str, operations: Operations) -> Self {
        Self {
            condition,
            operations,
            flag: None,
            plan_trigger: PlanTrigger::Always,
            rendered: true,
        }
    }

    /// Conditional call validated against an actual `--<flag>` on the owning command.
    pub const fn flag(flag: &'static str, operations: Operations) -> Self {
        Self {
            condition: flag,
            operations,
            flag: Some((flag, FlagCondition::Passed)),
            plan_trigger: PlanTrigger::WhenFlag(flag),
            rendered: true,
        }
    }

    /// Name lookup behind an `--<flag> <ID_OR_NAME>` selector on the owning command:
    /// rendered "When --<flag> is a name", since an ID needs no lookup.
    pub const fn name_lookup(flag: &'static str, operations: Operations) -> Self {
        Self {
            condition: flag,
            operations,
            flag: Some((flag, FlagCondition::Name)),
            plan_trigger: PlanTrigger::WhenName(flag),
            rendered: true,
        }
    }

    /// Best-effort call whose refusal the command tolerates: validated, not rendered as a need.
    pub const fn tolerated(condition: &'static str, operations: Operations) -> Self {
        Self {
            condition,
            operations,
            flag: None,
            plan_trigger: PlanTrigger::Always,
            rendered: false,
        }
    }

    /// Override how `cloud access plan` triggers this conditional without changing its help label.
    pub const fn when_any_flag(mut self, flags: &'static [&'static str]) -> Self {
        self.plan_trigger = PlanTrigger::WhenAnyFlag(flags);
        self
    }

    /// Trigger this conditional in `cloud access plan` unless `--<flag>` is passed.
    pub const fn unless_flag(mut self, flag: &'static str) -> Self {
        self.plan_trigger = PlanTrigger::UnlessFlag(flag);
        self
    }

    /// Trigger this conditional in `cloud access plan` only when `--<flag>` is passed as a name.
    pub const fn when_name(mut self, flag: &'static str) -> Self {
        self.plan_trigger = PlanTrigger::WhenName(flag);
        self
    }

    pub(super) fn label(&self) -> String {
        match self.flag {
            None => self.condition.to_owned(),
            Some((flag, FlagCondition::Passed)) => format!("With --{flag}"),
            Some((flag, FlagCondition::Name)) => format!("When --{flag} is a name"),
        }
    }

    pub(super) const fn rendered(&self) -> bool {
        self.rendered
    }

    pub(super) const fn plan_trigger(&self) -> PlanTrigger {
        self.plan_trigger
    }

    fn validated_flags(&self) -> Vec<&'static str> {
        let mut flags = Vec::new();
        if let Some((flag, _)) = self.flag {
            flags.push(flag);
        }
        match self.plan_trigger {
            PlanTrigger::Always => {}
            PlanTrigger::WhenFlag(flag)
            | PlanTrigger::UnlessFlag(flag)
            | PlanTrigger::WhenName(flag) => {
                if !flags.contains(&flag) {
                    flags.push(flag);
                }
            }
            PlanTrigger::WhenAnyFlag(list) => {
                for flag in list {
                    if !flags.contains(flag) {
                        flags.push(*flag);
                    }
                }
            }
        }
        flags
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Declaration {
    pub path: &'static str,
    pub required: Operations,
    pub conditional: &'static [Conditional],
    pub authorization: Option<&'static str>,
    /// The command acts in an organization, so resolving it can add [`ORGANIZATION`] calls.
    pub organization: bool,
    /// The handler sends no API key (it rejects them, or calls without
    /// credentials), so API-key permission lines would never apply. Unlike
    /// `non_api`, operations stay declared.
    pub oauth_only: bool,
}

impl Declaration {
    pub const fn api(path: &'static str, required: Operations) -> Self {
        Self {
            path,
            required,
            conditional: &[],
            authorization: None,
            organization: true,
            oauth_only: false,
        }
    }

    pub const fn non_api(path: &'static str, purpose: &'static str) -> Self {
        Self {
            path,
            required: &[],
            conditional: &[],
            authorization: Some(purpose),
            organization: false,
            oauth_only: false,
        }
    }

    /// Keeps operations declared and validated, but renders only the authorization line (no `API key` lines).
    pub const fn oauth_only(mut self, authorization: &'static str) -> Self {
        self.authorization = Some(authorization);
        self.oauth_only = true;
        self
    }

    /// For a command that calls the API without credentials: its calls stay
    /// declared and validated, but help renders only the authorization line.
    #[cfg_attr(not(feature = "experimental-claimable"), allow(dead_code))]
    pub const fn unauthenticated(self, authorization: &'static str) -> Self {
        self.unscoped().oauth_only(authorization)
    }

    pub const fn when(mut self, conditional: &'static [Conditional]) -> Self {
        self.conditional = conditional;
        self
    }

    pub const fn authorization(mut self, authorization: &'static str) -> Self {
        self.authorization = Some(authorization);
        self
    }

    pub const fn unscoped(mut self) -> Self {
        self.organization = false;
        self
    }

    pub(super) fn groups(&self) -> impl Iterator<Item = Conditional> + '_ {
        self.conditional.iter().copied().chain(
            self.organization
                .then_some(ORGANIZATION)
                .into_iter()
                .flatten(),
        )
    }
}

pub(super) fn declaration(path: &str) -> Option<&'static Declaration> {
    declarations().find(|declaration| declaration.path == path)
}

#[cfg(test)]
pub(super) fn all_declarations() -> impl Iterator<Item = &'static Declaration> {
    declarations()
}

fn declarations() -> impl Iterator<Item = &'static Declaration> {
    [
        super::access::PERMISSIONS,
        super::activity::PERMISSIONS,
        super::api_keys::PERMISSIONS,
        super::auth::PERMISSIONS,
        super::backups::PERMISSIONS,
        #[cfg(feature = "experimental-claimable")]
        super::claim::PERMISSIONS,
        super::clickpipe_endpoints::PERMISSIONS,
        super::clickpipes::PERMISSIONS,
        super::clickstack::PERMISSIONS,
        super::context::PERMISSIONS,
        #[cfg(feature = "experimental-claimable")]
        super::init::PERMISSIONS,
        super::organizations::PERMISSIONS,
        super::postgres::PERMISSIONS,
        super::query_api_endpoints::PERMISSIONS,
        super::saved_queries::PERMISSIONS,
        super::services::PERMISSIONS,
        super::udfs::PERMISSIONS,
    ]
    .into_iter()
    .flatten()
}

pub(super) fn permission_set(operations: Operations) -> BTreeSet<&'static str> {
    operations
        .iter()
        .flat_map(|op| op.required_permissions.iter().copied())
        .collect()
}

fn permission_lines(declaration: &Declaration) -> Vec<String> {
    if declaration.oauth_only {
        return declaration
            .authorization
            .map(|authorization| format!("  Authorization: {authorization}"))
            .into_iter()
            .collect();
    }
    let required = permission_set(declaration.required);
    let mut lines: Vec<_> = required
        .iter()
        .map(|permission| format!("  API key permission: {permission}"))
        .collect();
    if required.is_empty() && !declaration.required.is_empty() {
        lines.push("  API key: valid key; no additional named permissions declared.".into());
    }
    for (permission, conditions) in conditional_permissions(declaration, &required) {
        lines.push(format!(
            "  API key ({}): {permission}",
            conditions.join(" or ")
        ));
    }
    if let Some(authorization) = declaration.authorization {
        lines.push(format!("  Authorization: {authorization}"));
    }
    lines
}

fn conditional_permissions(
    declaration: &Declaration,
    required: &BTreeSet<&'static str>,
) -> BTreeMap<&'static str, Vec<String>> {
    let mut conditional = BTreeMap::<_, Vec<_>>::new();
    for group in declaration.groups().filter(|group| group.rendered) {
        for permission in permission_set(group.operations).difference(required) {
            let conditions = conditional.entry(*permission).or_default();
            let label = group.label();
            if !conditions.contains(&label) {
                conditions.push(label);
            }
        }
    }
    conditional
}

#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct DeclaredNeeds {
    pub required: Vec<&'static str>,
    /// `(condition labels joined with " or ", permission)`.
    pub conditional: Vec<(String, &'static str)>,
}

impl DeclaredNeeds {
    pub fn is_empty(&self) -> bool {
        self.required.is_empty() && self.conditional.is_empty()
    }

    pub fn render(&self) -> String {
        self.required
            .iter()
            .map(|permission| permission.to_string())
            .chain(
                self.conditional
                    .iter()
                    .map(|(label, permission)| format!("({label}): {permission}")),
            )
            .collect::<Vec<_>>()
            .join(", ")
    }
}

pub(crate) fn declared_needs(path: &str) -> Option<DeclaredNeeds> {
    let declaration = declarations().find(|declaration| declaration.path == path)?;
    let required = permission_set(declaration.required);
    let conditional = conditional_permissions(declaration, &required)
        .into_iter()
        .map(|(permission, labels)| (labels.join(" or "), permission))
        .collect();
    Some(DeclaredNeeds {
        required: required.into_iter().collect(),
        conditional,
    })
}

/// Active cloud subcommand path (without `cloud `), set once after parsing for error hints.
static RUNNING_COMMAND: std::sync::OnceLock<String> = std::sync::OnceLock::new();

pub(crate) fn set_running_command(path: String) {
    let _ = RUNNING_COMMAND.set(path);
}

pub(crate) fn running_command() -> Option<&'static str> {
    RUNNING_COMMAND.get().map(String::as_str)
}

fn validate_declaration(declaration: &Declaration) -> Result<(), String> {
    if declaration.path.trim().is_empty() {
        return Err("empty permission declaration path".into());
    }
    if declaration
        .authorization
        .is_some_and(|reason| reason.trim().is_empty())
    {
        return Err(format!(
            "{}: empty authorization explanation",
            declaration.path
        ));
    }
    if declaration.required.is_empty()
        && declaration.conditional.is_empty()
        && declaration.authorization.is_none()
    {
        return Err(format!(
            "{}: declare operations or explain non-OpenAPI authorization",
            declaration.path
        ));
    }
    for group in declaration.groups() {
        if group.condition.trim().is_empty() || group.operations.is_empty() {
            return Err(format!(
                "{}: empty conditional operation group",
                declaration.path
            ));
        }
    }
    for operation in declaration.required.iter().copied().chain(
        declaration
            .groups()
            .flat_map(|group| group.operations.iter().copied()),
    ) {
        let Some(known) = operations::by_operation_id(operation.operation_id) else {
            return Err(format!(
                "{}: unknown operation {}",
                declaration.path, operation.operation_id
            ));
        };
        if known != operation {
            return Err(format!(
                "{}: stale operation {}",
                declaration.path, operation.operation_id
            ));
        }
    }
    Ok(())
}

fn decorate_tree(
    command: &mut Command,
    path: &str,
    declarations: &mut BTreeMap<&str, &Declaration>,
) -> Result<(), String> {
    // clap's Subcommand derive marks pure grouping commands as requiring a
    // subcommand. Optional-subcommand commands can execute their own handler.
    let executable = !path.is_empty() && !command.is_subcommand_required_set();
    if executable {
        let declaration = declarations
            .remove(path)
            .ok_or_else(|| format!("cloud {path}: missing permission declaration"))?;
        for group in declaration.conditional {
            for flag in group.validated_flags() {
                if flag != "org"
                    && !command
                        .get_arguments()
                        .any(|argument| argument.get_long() == Some(flag))
                {
                    return Err(format!(
                        "cloud {path}: conditional permission references missing --{flag}"
                    ));
                }
            }
        }
        let mut context = command
            .get_after_help()
            .map(ToString::to_string)
            .unwrap_or_else(|| "CONTEXT FOR AGENTS:".into());
        for line in permission_lines(declaration) {
            context.push('\n');
            context.push_str(&line);
        }
        *command = std::mem::take(command).after_help(context);
    }
    for child in command.get_subcommands_mut() {
        let child_path = if path.is_empty() {
            child.get_name().to_owned()
        } else {
            format!("{path} {}", child.get_name())
        };
        decorate_tree(child, &child_path, declarations)?;
    }
    Ok(())
}

fn decorate_with<'a>(
    mut command: Command,
    bindings: impl IntoIterator<Item = &'a Declaration>,
) -> Result<Command, String> {
    let mut registry = BTreeMap::new();
    for declaration in bindings {
        validate_declaration(declaration)?;
        if registry.insert(declaration.path, declaration).is_some() {
            return Err(format!(
                "{}: duplicate permission declaration",
                declaration.path
            ));
        }
    }
    let cloud = command
        .find_subcommand_mut("cloud")
        .ok_or("missing cloud command")?;
    decorate_tree(cloud, "", &mut registry)?;
    if !registry.is_empty() {
        return Err(format!(
            "permission declarations without an executable command: {}",
            registry.keys().copied().collect::<Vec<_>>().join(", ")
        ));
    }
    Ok(command)
}

pub(crate) fn decorate(command: Command) -> Command {
    decorate_with(command, declarations())
        .expect("every cloud command must declare its permission requirements")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::Cli;
    use clap::{Args, CommandFactory, Parser};

    fn raw_command() -> Command {
        <Cli as Args>::augment_args(Command::new("clickhousectl"))
    }

    #[test]
    fn every_executable_cloud_command_has_exactly_one_valid_declaration() {
        decorate_with(raw_command(), declarations()).unwrap();
        decorate_with(
            <Cli as Args>::augment_args_for_update(Command::new("clickhousectl")),
            declarations(),
        )
        .unwrap();
    }

    #[test]
    fn undeclared_new_commands_and_stale_duplicate_or_empty_declarations_fail_closed() {
        let mut command = raw_command();
        *command.find_subcommand_mut("cloud").unwrap() = command
            .find_subcommand("cloud")
            .unwrap()
            .clone()
            .subcommand(Command::new("new-command"));
        assert!(
            decorate_with(command, declarations())
                .unwrap_err()
                .contains("new-command")
        );
        const STALE: Declaration =
            Declaration::api("removed-command", &[&operations::INSTANCE_GET]);
        assert!(
            decorate_with(raw_command(), declarations().chain([&STALE]))
                .unwrap_err()
                .contains("removed-command")
        );
        let duplicate = declarations().next().unwrap();
        let error = decorate_with(raw_command(), declarations().chain([duplicate])).unwrap_err();
        assert!(
            error.starts_with(&format!("{}: ", duplicate.path)),
            "{error}"
        );
        assert!(validate_declaration(&Declaration::api("empty", &[])).is_err());
        assert!(validate_declaration(&Declaration::non_api("empty", " ")).is_err());
    }

    #[test]
    fn permission_union_is_sorted_and_deduplicated_and_conditions_keep_their_scope() {
        const DECLARATION: Declaration = Declaration::api(
            "sample",
            &[&operations::INSTANCE_GET, &operations::INSTANCE_GET],
        )
        .when(&[Conditional::new(
            "With --force",
            &[&operations::INSTANCE_GET, &operations::INSTANCE_DELETE],
        )])
        .unscoped();
        assert_eq!(
            permission_set(DECLARATION.required),
            operations::INSTANCE_GET
                .required_permissions
                .iter()
                .copied()
                .collect()
        );
        let required = permission_set(DECLARATION.required);
        let additional: BTreeSet<_> = permission_set(DECLARATION.conditional[0].operations)
            .difference(&required)
            .copied()
            .collect();
        let lines = permission_lines(&DECLARATION);
        assert_eq!(lines.len(), required.len() + additional.len());
        for permission in additional {
            assert!(
                lines
                    .iter()
                    .any(|line| line.contains(DECLARATION.conditional[0].condition)
                        && line.ends_with(permission))
            );
        }
    }

    #[test]
    fn one_permission_retains_every_alternative_condition() {
        const DECLARATION: Declaration = Declaration::api("sample", &[])
            .when(&[
                Conditional::new("setup", &[&operations::INSTANCE_GET]),
                Conditional::new("diagnosis", &[&operations::INSTANCE_GET]),
                Conditional::new("setup", &[&operations::INSTANCE_GET]),
            ])
            .unscoped();
        let lines = permission_lines(&DECLARATION);
        assert_eq!(
            lines.len(),
            operations::INSTANCE_GET.required_permissions.len()
        );
        for permission in operations::INSTANCE_GET.required_permissions {
            let line = lines
                .iter()
                .find(|line| line.ends_with(permission))
                .unwrap();
            assert_eq!(line.matches("setup").count(), 1);
            assert_eq!(line.matches("diagnosis").count(), 1);
        }
    }

    #[test]
    fn flag_conditions_and_operation_catalog_references_are_validated() {
        const MISSING_FLAG: Declaration =
            Declaration::api("clickhouse get", &[&operations::INSTANCE_GET]).when(&[
                Conditional::flag("missing", &[&operations::INSTANCE_GET_LIST]),
            ]);
        let registry = declarations()
            .filter(|declaration| declaration.path != "clickhouse get")
            .chain([&MISSING_FLAG]);
        assert!(
            decorate_with(raw_command(), registry)
                .unwrap_err()
                .contains("--missing")
        );
        const UNKNOWN: OperationMetadata = {
            let mut metadata = operations::INSTANCE_GET;
            metadata.operation_id = "unknown";
            metadata
        };
        const STALE: OperationMetadata = {
            let mut metadata = operations::INSTANCE_GET;
            metadata.required_permissions = &[];
            metadata
        };
        assert!(validate_declaration(&Declaration::api("sample", &[&UNKNOWN])).is_err());
        assert!(validate_declaration(&Declaration::api("sample", &[&STALE])).is_err());
    }

    /// A `--<flag> <ID_OR_NAME>` selector lists its resource for a name, so the
    /// command declares that lookup (`--org` is covered by `Declaration::organization`).
    #[test]
    fn every_id_or_name_selector_declares_its_name_lookup() {
        fn walk(command: &Command, path: &str, missing: &mut Vec<String>) {
            if let Some(declaration) = declarations().find(|declaration| declaration.path == path) {
                let selectors = command.get_arguments().filter(|arg| {
                    arg.get_long() != Some("org")
                        && arg
                            .get_value_names()
                            .is_some_and(|names| names.iter().any(|name| name == "ID_OR_NAME"))
                });
                for arg in selectors {
                    let flag = arg.get_long().unwrap();
                    if !declaration
                        .conditional
                        .iter()
                        .any(|group| group.flag.is_some_and(|(declared, _)| declared == flag))
                    {
                        missing.push(format!("cloud {path} --{flag}"));
                    }
                }
            }
            for child in command.get_subcommands() {
                let child_path = match path {
                    "" => child.get_name().to_string(),
                    _ => format!("{path} {}", child.get_name()),
                };
                walk(child, &child_path, missing);
            }
        }
        let mut command = Cli::command();
        command.build();
        let mut missing = Vec::new();
        walk(command.find_subcommand("cloud").unwrap(), "", &mut missing);
        assert!(missing.is_empty(), "{missing:#?}");
    }

    #[test]
    fn name_lookups_read_as_a_condition_on_the_unified_flag_and_must_exist() {
        assert_eq!(CLICKHOUSE_BY_NAME.label(), "When --clickhouse is a name");
        assert_eq!(POSTGRES_BY_NAME.label(), "When --postgres is a name");
        const SAMPLE: Declaration = Declaration::api("sample", &[])
            .when(&[Conditional::name_lookup(
                "clickhouse",
                &[&operations::INSTANCE_GET],
            )])
            .unscoped();
        let lines = permission_lines(&SAMPLE);
        assert!(!lines.is_empty());
        assert!(
            lines
                .iter()
                .all(|line| line.contains("(When --clickhouse is a name)")),
            "{lines:?}"
        );
        const MISSING: Declaration = Declaration::api("org get", &[&operations::ORGANIZATION_GET])
            .when(&[CLICKHOUSE_BY_NAME]);
        let registry = declarations()
            .filter(|declaration| declaration.path != "org get")
            .chain([&MISSING]);
        assert!(
            decorate_with(raw_command(), registry)
                .unwrap_err()
                .contains("--clickhouse")
        );
    }

    #[test]
    fn decoration_preserves_context_and_leaves_pure_groups_and_local_help_unchanged() {
        fn compare(before: &Command, after: &Command, path: &str) {
            let declared = declarations().any(|item| format!("cloud {}", item.path) == path);
            let original = before.get_after_help().map(ToString::to_string);
            let decorated = after.get_after_help().map(ToString::to_string);
            if declared {
                if let Some(original) = original {
                    assert!(decorated.as_ref().unwrap().starts_with(&original), "{path}");
                }
            } else {
                assert_eq!(original, decorated, "{path}");
            }
            for child in before.get_subcommands() {
                let next = if path.is_empty() {
                    child.get_name().to_owned()
                } else {
                    format!("{path} {}", child.get_name())
                };
                compare(
                    child,
                    after.find_subcommand(child.get_name()).unwrap(),
                    &next,
                );
            }
        }
        compare(&raw_command(), &Cli::command(), "");
    }

    #[test]
    fn parser_and_command_factory_use_the_same_permission_help() {
        let error = Cli::try_parse_from(["chctl", "cloud", "clickhouse", "get", "--help"])
            .err()
            .unwrap();
        assert_eq!(error.kind(), clap::error::ErrorKind::DisplayHelp);
        let mut command = Cli::command();
        command.build();
        let leaf = command
            .find_subcommand_mut("cloud")
            .unwrap()
            .find_subcommand_mut("clickhouse")
            .unwrap()
            .find_subcommand_mut("get")
            .unwrap();
        for permission in operations::INSTANCE_GET.required_permissions {
            assert!(error.to_string().contains(permission));
            assert!(leaf.render_help().to_string().contains(permission));
            assert!(leaf.render_long_help().to_string().contains(permission));
        }
    }

    #[test]
    fn inherited_empty_requirements_are_distinct_from_non_api_commands() {
        const EMPTY: OperationMetadata = {
            let mut metadata = operations::ORGANIZATION_GET_LIST;
            metadata.required_permissions = &[];
            metadata
        };
        let api = Declaration::api("org list", &[&EMPTY]).unscoped();
        let local = Declaration::non_api(
            "auth logout",
            "Local credential removal; no Cloud API call.",
        );
        assert!(api.authorization.is_none());
        assert!(!api.required.is_empty());
        assert!(local.required.is_empty());
        assert!(local.authorization.is_some());
        assert!(!permission_lines(&api).is_empty());
        assert!(!permission_lines(&local).is_empty());
    }

    #[test]
    fn tolerated_calls_stay_declared_but_are_never_rendered() {
        const DECLARATION: Declaration = Declaration::api("sample", &[])
            .when(&[Conditional::tolerated(
                "best effort",
                &[&operations::INSTANCE_GET],
            )])
            .unscoped();
        validate_declaration(&DECLARATION).unwrap();
        assert!(permission_lines(&DECLARATION).is_empty());
    }

    #[test]
    fn declared_needs_match_the_rendered_help() {
        let needs = declared_needs("clickhouse update").unwrap();
        assert_eq!(needs.required, vec!["control-plane:service:manage"]);
        assert_eq!(
            needs.conditional,
            vec![(
                "Removing IPs/endpoints/tags".to_string(),
                "control-plane:service:view"
            )]
        );
        assert_eq!(
            needs.render(),
            "control-plane:service:manage, (Removing IPs/endpoints/tags): control-plane:service:view"
        );
        assert!(declared_needs("clickhouse list").unwrap().is_empty());
        assert!(declared_needs("no such command").is_none());
        let query = declared_needs("clickhouse query").unwrap();
        assert!(query.required.is_empty());
        assert!(
            !query
                .conditional
                .iter()
                .any(|(_, permission)| *permission == "control-plane:organization:view-api-keys")
        );
        assert!(
            query
                .render()
                .contains("(first use): control-plane:service:manage-query-api-endpoints")
        );
    }

    fn is_api_key_line(line: &str) -> bool {
        line.trim_start().starts_with("API key")
    }

    #[test]
    fn oauth_only_declarations_keep_operations_but_render_no_api_key_lines() {
        const DECLARATION: Declaration = Declaration::api("sample", &[&operations::INSTANCE_GET])
            .when(&[Conditional::new(
                "With --name",
                &[&operations::INSTANCE_GET_LIST],
            )])
            .oauth_only("OAuth only.");
        validate_declaration(&DECLARATION).unwrap();
        assert!(!DECLARATION.required.is_empty());
        assert!(DECLARATION.groups().count() > DECLARATION.conditional.len());
        let lines = permission_lines(&DECLARATION);
        assert_eq!(lines.len(), 1);
        assert!(lines[0].trim_start().starts_with("Authorization:"));
        assert!(!lines.iter().any(|line| is_api_key_line(line)));
    }

    #[test]
    fn postgres_query_help_has_authorization_but_no_api_key_lines() {
        let mut command = Cli::command();
        command.build();
        let leaf = command
            .find_subcommand_mut("cloud")
            .unwrap()
            .find_subcommand_mut("postgres")
            .unwrap()
            .find_subcommand_mut("query")
            .unwrap();
        for help in [
            leaf.render_help().to_string(),
            leaf.render_long_help().to_string(),
        ] {
            assert!(
                help.lines()
                    .any(|line| line.trim_start().starts_with("Authorization:")),
                "{help}"
            );
            assert!(!help.lines().any(is_api_key_line), "{help}");
        }
    }
}

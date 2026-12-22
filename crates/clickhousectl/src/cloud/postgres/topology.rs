use super::config::{load_json_file, load_pg_config_file};
#[cfg(doc)]
use super::lifecycle::postgres_state_change;
use super::lifecycle::{
    build_postgres_update_request, merge_response_tags, postgres_create_ip_access_list,
    postgres_now, postgres_promote_next, postgres_subject, render_postgres_connection_guidance,
    render_postgres_service, settle_new_postgres_service,
};
use crate::cloud::client::{CloudClient, CloudError, Result as CloudResult};
use crate::cloud::output::{json_with_next, or_absent};
use crate::cloud::shared::{parse_tags, resolve_org_id};
use crate::cloud::wait::{Completion, WaitArgs};
use clickhouse_cloud_api::models::{
    PgBouncerConfig, PostgresIpAccessListEntry, PostgresIpAccessListEntryResponse,
    PostgresIpAccessListPatch, PostgresIpAccessListRuleReference, PostgresService,
    PostgresServiceReadReplicaRequest, PostgresServiceRestoreRequest,
    PostgresServiceSetStateCommand, ResourceTagsV1,
};
use std::path::Path;

/// Returns `None` if the source omitted its rule list or any rule's address/ports,
/// because copying a partial list would silently weaken access restrictions.
fn postgres_entries_from_rules(
    rules: Option<&[PostgresIpAccessListEntryResponse]>,
) -> Option<Vec<PostgresIpAccessListEntry>> {
    rules?
        .iter()
        .map(|rule| {
            Some(PostgresIpAccessListEntry {
                description: rule.description.clone(),
                id: None,
                port_range: rule.port_range.clone()?,
                source: rule.source.clone()?,
            })
        })
        .collect()
}

fn plan_postgres_restored_access_rules(
    current: &[PostgresIpAccessListEntryResponse],
    desired: &[PostgresIpAccessListEntry],
) -> CloudResult<Option<PostgresIpAccessListPatch>> {
    type Key<'a> = (Option<&'a str>, Option<&'a str>, &'a str);
    fn current_key(rule: &PostgresIpAccessListEntryResponse) -> Key<'_> {
        (
            rule.source.as_deref(),
            rule.port_range.as_deref(),
            rule.description.as_deref().unwrap_or(""),
        )
    }
    fn desired_key(rule: &PostgresIpAccessListEntry) -> Key<'_> {
        (
            Some(rule.source.as_str()),
            Some(rule.port_range.as_str()),
            rule.description.as_deref().unwrap_or(""),
        )
    }
    let mut remove = Vec::new();
    for rule in current {
        if desired.iter().any(|d| desired_key(d) == current_key(rule)) {
            continue;
        }
        let id = rule.id.clone().ok_or_else(|| {
            CloudError::new(
                "the API returned an access rule without an ID, so it cannot be removed",
            )
        })?;
        remove.push(PostgresIpAccessListRuleReference { id });
    }
    let add: Vec<_> = desired
        .iter()
        .filter(|d| {
            !current
                .iter()
                .any(|rule| current_key(rule) == desired_key(d))
        })
        .cloned()
        .collect();
    Ok(
        (!add.is_empty() || !remove.is_empty())
            .then_some(PostgresIpAccessListPatch { add, remove }),
    )
}

pub struct PostgresReadReplicaOptions<'a> {
    pub name: &'a str,
    pub tags: &'a [String],
    pub pg_config_file: Option<&'a Path>,
    pub pg_bouncer_config_file: Option<&'a Path>,
}

pub struct PostgresRestoreOptions<'a> {
    pub name: &'a str,
    pub restore_target: &'a str,
    pub tags: &'a [String],
    pub pg_config_file: Option<&'a Path>,
    pub pg_bouncer_config_file: Option<&'a Path>,
    pub ip_allow: &'a [PostgresIpAccessListEntry],
    pub block_public_access: bool,
}

pub async fn postgres_read_replica_create(
    client: &CloudClient,
    postgres_id: &str,
    opts: PostgresReadReplicaOptions<'_>,
    wait: WaitArgs,
    json: bool,
) -> CloudResult<()> {
    let waiter = wait.waiter(json);
    let tags = parse_tags(opts.tags)?;
    let pg_config = opts.pg_config_file.map(load_pg_config_file).transpose()?;
    let pg_bouncer_config = opts
        .pg_bouncer_config_file
        .map(|path| load_json_file::<PgBouncerConfig>("--pg-bouncer-config-file", path))
        .transpose()?;

    let req = PostgresServiceReadReplicaRequest {
        name: opts.name.to_string(),
        tags,
        pg_config,
        pg_bouncer_config,
    };

    let org_id = resolve_org_id(client).await?;
    let svc = client
        .create_postgres_read_replica(&org_id, postgres_id, &req)
        .await?;

    if !json {
        println!("Read replica created");
        println!();
        render_postgres_service(&svc);
        render_postgres_connection_guidance(&svc);
    }
    settle_new_postgres_service(
        client,
        &org_id,
        &waiter,
        svc,
        ("read-replica create", "the creation"),
        json,
    )
    .await
}

pub async fn postgres_restore(
    client: &CloudClient,
    postgres_id: &str,
    opts: PostgresRestoreOptions<'_>,
    wait: WaitArgs,
    json: bool,
) -> CloudResult<()> {
    let waiter = wait.waiter(json);
    let tags = parse_tags(opts.tags)?;
    let pg_config = opts.pg_config_file.map(load_pg_config_file).transpose()?;
    let pg_bouncer_config = opts
        .pg_bouncer_config_file
        .map(|path| load_json_file::<PgBouncerConfig>("--pg-bouncer-config-file", path))
        .transpose()?;
    let restore_target = crate::cloud::shared::parse_rfc3339(opts.restore_target)
        .map_err(|e| CloudError::usage(format!("invalid restore-target: {}", e)))?;

    let org_id = resolve_org_id(client).await?;

    // The restore endpoint takes no access rules and allows all addresses on
    // 5432 and 6432, so the rules are applied afterwards. Read the source's
    // first, so a source whose rules cannot be copied creates nothing.
    let desired = match postgres_create_ip_access_list(opts.ip_allow, opts.block_public_access) {
        Some(rules) => rules,
        None => {
            let source = client.get_postgres_service(&org_id, postgres_id).await?;
            postgres_entries_from_rules(source.ip_access_list.as_deref()).ok_or_else(|| {
                CloudError::new(format!(
                    "the API did not return complete access rules for source {postgres_id}, so \
                     they cannot be copied and nothing was restored; pass --ip-allow or \
                     --block-public-access to set the restored service's rules"
                ))
            })?
        }
    };

    let req = PostgresServiceRestoreRequest {
        name: opts.name.to_string(),
        restore_target,
        tags: tags.clone(),
        pg_config,
        pg_bouncer_config,
    };
    let svc = client
        .restore_postgres_service(&org_id, postgres_id, &req)
        .await?;

    let svc = apply_restored_access_rules(client, &org_id, svc, &desired, tags).await?;

    if !json {
        println!("Postgres service restore initiated");
        println!();
        render_postgres_service(&svc);
        render_postgres_connection_guidance(&svc);
    }
    settle_new_postgres_service(
        client,
        &org_id,
        &waiter,
        svc,
        ("restore", "the restore"),
        json,
    )
    .await
}

async fn apply_restored_access_rules(
    client: &CloudClient,
    org_id: &str,
    svc: PostgresService,
    desired: &[PostgresIpAccessListEntry],
    requested_tags: Option<Vec<ResourceTagsV1>>,
) -> CloudResult<PostgresService> {
    let Some(restored_id) = svc.id.as_ref().map(ToString::to_string) else {
        return Err(CloudError::new(
            "the restore was accepted, but the API returned no service ID, so its access \
             rules were not applied; find the new service with `cloud postgres list` and \
             set its rules with `cloud postgres update --remove-ip-allow`",
        ));
    };
    let unapplied = |error: CloudError| CloudError {
        message: format!(
            "restored service {restored_id} was created, but its access rules were not fully \
             applied and it may allow all addresses on 5432 and 6432: {}. Read its rules with \
             `cloud postgres get --postgres {restored_id}` and fix them with \
             `cloud postgres update --postgres {restored_id} --remove-ip-allow <RULE_ID>`",
            error.message
        ),
        ..error
    };

    // Sparse restore responses omit fields; the PATCH needs the rule IDs, and
    // the complete tag set because the API clears tags a PATCH omits.
    let current = if svc.ip_access_list.is_some() && svc.tags.is_some() {
        svc.clone()
    } else {
        client
            .get_postgres_service(org_id, &restored_id)
            .await
            .map_err(unapplied)?
    };
    let rules = current.ip_access_list.as_deref().ok_or_else(|| {
        unapplied(CloudError::new(
            "the API did not return the restored service's access rules",
        ))
    })?;
    let Some(patch) = plan_postgres_restored_access_rules(rules, desired).map_err(unapplied)?
    else {
        return Ok(svc);
    };
    let tags = match current.tags {
        Some(tags) => merge_response_tags(Some(tags), &[], &[]).map_err(unapplied)?,
        None => requested_tags.unwrap_or_default(),
    };
    let req =
        build_postgres_update_request(None, None, None, None, None, None, Some(tags), Some(patch));
    let patched = client
        .patch_postgres_service(org_id, &restored_id, &req)
        .await
        .map_err(unapplied)?;
    if patched.ip_access_list.is_some() {
        return Ok(patched);
    }
    client
        .get_postgres_service(org_id, &restored_id)
        .await
        .map_err(|error| CloudError {
            message: format!(
                "access rules were applied to restored service {restored_id}, but reading it \
                 back failed: {}. Check it with `cloud postgres get --postgres {restored_id}`",
                error.message
            ),
            ..error
        })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PostgresRoleCommand {
    Promote,
    Switchover,
}

impl PostgresRoleCommand {
    fn api_command(self) -> PostgresServiceSetStateCommand {
        match self {
            Self::Promote => PostgresServiceSetStateCommand::Promote,
            Self::Switchover => PostgresServiceSetStateCommand::Switchover,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Promote => "promote",
            Self::Switchover => "switchover",
        }
    }
}

fn role_change_notes(cmd: PostgresRoleCommand, postgres_id: &str) -> Vec<String> {
    match cmd {
        PostgresRoleCommand::Promote => vec![format!(
            "Promotion is asynchronous. Postgres service {postgres_id} becomes an independent \
             primary and its source remains primary; poll `clickhousectl cloud postgres get \
             --postgres {postgres_id} --json` until isPrimary is true."
        )],
        PostgresRoleCommand::Switchover => vec![format!(
            "Switchover is asynchronous and may wait for the maintenance window. Postgres service \
             {postgres_id} moves to its standby, or to a newly provisioned server if it has none, \
             and the old server is removed. Service state, isPrimary and readiness do not confirm \
             completion; monitor client connectivity separately."
        )],
    }
}

pub async fn postgres_role_change(
    client: &CloudClient,
    postgres_id: &str,
    cmd: PostgresRoleCommand,
    wait: WaitArgs,
    json: bool,
) -> CloudResult<()> {
    let org_id = resolve_org_id(client).await?;
    let waiter = wait.waiter(json);
    let svc = client
        .set_postgres_service_state(&org_id, postgres_id, cmd.api_command())
        .await?;

    // With --wait the promote note's poll is run, not printed.
    if !waiter.requested() {
        for note in role_change_notes(cmd, postgres_id) {
            eprintln!("{note}");
        }
    }

    let print = |svc: PostgresService, next| -> CloudResult<()> {
        if json {
            println!("{}", json_with_next(&svc, next)?);
        } else {
            println!("{} accepted", cmd.label());
            println!();
            render_postgres_service(&svc);
        }
        Ok(())
    };
    // Switchover gets no `next` (and no --wait): nothing `postgres get`
    // returns confirms it (see `role_change_notes`).
    if cmd == PostgresRoleCommand::Switchover {
        return print(svc, None);
    }
    let completion = Completion::new(
        postgres_subject(postgres_id, "promote", "the promotion"),
        postgres_promote_next(&org_id, postgres_id),
        || client.get_postgres_service(&org_id, postgres_id),
    );
    waiter
        .settle(svc, completion)
        .await
        .print(|svc, next| match next {
            None if !json => {
                let primary = or_absent(svc.is_primary);
                println!("{}", postgres_now(&svc, "isPrimary", &primary));
                println!();
                render_postgres_service(&svc);
                Ok(())
            }
            next => print(svc, next),
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cloud::postgres::lifecycle::tests::access_rule;

    fn response_rule(
        id: Option<&str>,
        source: Option<&str>,
        port_range: Option<&str>,
        description: Option<&str>,
    ) -> PostgresIpAccessListEntryResponse {
        PostgresIpAccessListEntryResponse {
            description: description.map(str::to_string),
            id: id.map(str::to_string),
            port_range: port_range.map(str::to_string),
            source: source.map(str::to_string),
        }
    }

    #[test]
    fn postgres_entries_from_rules_copies_complete_rules_without_ids() {
        let rules = vec![
            response_rule(Some("r1"), Some("203.0.113.0/24"), Some("5432"), None),
            response_rule(
                Some("r2"),
                Some("198.51.100.7/32"),
                Some("6432"),
                Some("pooler"),
            ),
        ];
        assert_eq!(
            postgres_entries_from_rules(Some(&rules)),
            Some(vec![
                access_rule("203.0.113.0/24", "5432", None),
                access_rule("198.51.100.7/32", "6432", Some("pooler")),
            ])
        );
        assert_eq!(postgres_entries_from_rules(Some(&[])), Some(Vec::new()));
    }

    #[test]
    fn postgres_entries_from_rules_refuses_incomplete_rules() {
        assert_eq!(postgres_entries_from_rules(None), None);
        for rule in [
            response_rule(Some("r1"), None, Some("5432"), None),
            response_rule(Some("r1"), Some("203.0.113.0/24"), None, None),
        ] {
            assert_eq!(postgres_entries_from_rules(Some(&[rule])), None);
        }
    }

    #[test]
    fn plan_postgres_restored_access_rules_replaces_unmatched_rules() {
        let current = vec![
            response_rule(Some("d1"), Some("0.0.0.0/0"), Some("5432"), None),
            response_rule(Some("d2"), Some("0.0.0.0/0"), Some("6432"), None),
        ];
        let desired = vec![
            access_rule("0.0.0.0/0", "6432", Some("")),
            access_rule("203.0.113.0/24", "5432", Some("office")),
        ];
        let patch = plan_postgres_restored_access_rules(&current, &desired)
            .unwrap()
            .unwrap();
        assert_eq!(
            patch.remove,
            vec![PostgresIpAccessListRuleReference { id: "d1".into() }]
        );
        assert_eq!(
            patch.add,
            vec![access_rule("203.0.113.0/24", "5432", Some("office"))]
        );

        let blocked = plan_postgres_restored_access_rules(&current, &[])
            .unwrap()
            .unwrap();
        assert!(blocked.add.is_empty());
        assert_eq!(blocked.remove.len(), 2);
    }

    #[test]
    fn plan_postgres_restored_access_rules_skips_matching_rules() {
        let current = vec![response_rule(
            Some("d1"),
            Some("0.0.0.0/0"),
            Some("5432"),
            None,
        )];
        let desired = vec![access_rule("0.0.0.0/0", "5432", None)];
        assert_eq!(
            plan_postgres_restored_access_rules(&current, &desired).unwrap(),
            None
        );
        assert_eq!(plan_postgres_restored_access_rules(&[], &[]).unwrap(), None);
    }

    #[test]
    fn plan_postgres_restored_access_rules_refuses_a_rule_without_an_id() {
        let current = vec![response_rule(None, Some("0.0.0.0/0"), Some("5432"), None)];
        assert!(plan_postgres_restored_access_rules(&current, &[]).is_err());
    }
}

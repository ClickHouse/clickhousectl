mod byoc;
mod cli;
mod client;
mod members;
mod org;
mod roles;
mod warehouses;

use super::permissions::{Conditional, Declaration as Permission};
use clickhouse_cloud_api::meta::operations as op;

/// `org get`, whose `byocConfig` a `--byoc <NAME>` lookup reads.
const BYOC_BY_NAME: Conditional = Conditional::name_lookup("byoc", &[&op::ORGANIZATION_GET]);
/// The role list a `--role <NAME>` lookup reads.
const ROLE_BY_NAME: Conditional =
    Conditional::name_lookup("role", &[&op::ORGANIZATION_ROLES_GET_LIST]);
/// The warehouse list a `--warehouse <NAME>` lookup reads.
const WAREHOUSE_BY_NAME: Conditional =
    Conditional::name_lookup("warehouse", &[&op::WAREHOUSE_GET_LIST]);

pub(super) const PERMISSIONS: &[Permission] = &[
    Permission::api("org list", &[&op::ORGANIZATION_GET_LIST]).unscoped(),
    Permission::api("org get", &[&op::ORGANIZATION_GET]),
    Permission::api("org balance", &[&op::CREDIT_BALANCES_GET]),
    Permission::api("org update", &[&op::ORGANIZATION_UPDATE]),
    Permission::api("org prometheus", &[&op::ORGANIZATION_PROMETHEUS_GET]),
    Permission::api(
        "org prometheus discovery",
        &[&op::ORGANIZATION_PROMETHEUS_DISCOVERY_GET],
    ),
    Permission::api("org notifications", &[&op::NOTIFICATION_GET_LIST]),
    Permission::api("org usage", &[&op::USAGE_COST_GET]),
    Permission::api("org inference-usage", &[&op::INFERENCE_USAGE_COST_GET]),
    Permission::api(
        "org observability-usage",
        &[&op::OBSERVABILITY_USAGE_COST_GET],
    ),
    Permission::api("org quota list", &[&op::ORGANIZATION_QUOTAS_GET_LIST]),
    Permission::api("org quota get", &[&op::ORGANIZATION_QUOTA_GET]),
    Permission::api(
        "org notification-types",
        &[&op::NOTIFICATION_TYPES_GET_LIST],
    ),
    Permission::api("org byoc get", &[&op::ORGANIZATION_BYOC_INFRASTRUCTURE_GET])
        .when(&[BYOC_BY_NAME]),
    Permission::api(
        "org byoc progress",
        &[&op::ORGANIZATION_BYOC_INFRASTRUCTURE_PROGRESS_GET],
    )
    .when(&[BYOC_BY_NAME]),
    Permission::api(
        "org byoc private-endpoint-config",
        &[&op::ORGANIZATION_BYOC_INFRASTRUCTURE_PRIVATE_ENDPOINT_CONFIG_GET],
    )
    .when(&[BYOC_BY_NAME]),
    Permission::api(
        "org byoc tags",
        &[&op::ORGANIZATION_BYOC_INFRASTRUCTURE_TAGS_GET],
    )
    .when(&[BYOC_BY_NAME]),
    Permission::api(
        "org byoc validate",
        &[&op::ORGANIZATION_BYOC_INFRASTRUCTURE_VALIDATE],
    ),
    Permission::api(
        "org byoc create",
        &[&op::ORGANIZATION_BYOC_INFRASTRUCTURE_CREATE],
    ),
    Permission::api(
        "org byoc update",
        &[&op::ORGANIZATION_BYOC_INFRASTRUCTURE_UPDATE],
    )
    .when(&[BYOC_BY_NAME]),
    Permission::api(
        "org byoc delete",
        &[&op::ORGANIZATION_BYOC_INFRASTRUCTURE_DELETE],
    )
    .when(&[BYOC_BY_NAME]),
    Permission::api(
        "org byoc enrollment-token",
        &[&op::ORGANIZATION_BYOC_INFRASTRUCTURE_ENROLLMENT_TOKEN_CREATE],
    )
    .when(&[BYOC_BY_NAME]),
    Permission::api(
        "org byoc access get",
        &[&op::ORGANIZATION_BYOC_INFRASTRUCTURE_CUSTOMER_AUTHORIZED_ACCESS_GET],
    )
    .when(&[BYOC_BY_NAME]),
    Permission::api(
        "org byoc access update",
        &[&op::ORGANIZATION_BYOC_INFRASTRUCTURE_CUSTOMER_AUTHORIZED_ACCESS_UPDATE],
    )
    .when(&[BYOC_BY_NAME]),
    Permission::api("org role list", &[&op::ORGANIZATION_ROLES_GET_LIST]),
    Permission::api("org role get", &[&op::ORGANIZATION_ROLE_GET]).when(&[ROLE_BY_NAME]),
    Permission::api("org role create", &[&op::ORGANIZATION_ROLE_POST]),
    Permission::api("org role update", &[&op::ORGANIZATION_ROLE_PATCH]).when(&[ROLE_BY_NAME]),
    Permission::api("org role delete", &[&op::ORGANIZATION_ROLE_DELETE]).when(&[ROLE_BY_NAME]),
    Permission::api(
        "org preview list",
        &[&op::ORGANIZATION_PUBLIC_PREVIEWS_GET_LIST],
    ),
    Permission::api(
        "org preview update",
        &[&op::ORGANIZATION_PUBLIC_PREVIEW_PATCH],
    ),
    Permission::api("org warehouse list", &[&op::WAREHOUSE_GET_LIST]),
    Permission::api("org warehouse get", &[&op::WAREHOUSE_GET]).when(&[WAREHOUSE_BY_NAME]),
    Permission::api("org warehouse update", &[&op::WAREHOUSE_UPDATE]).when(&[WAREHOUSE_BY_NAME]),
    Permission::api("member list", &[&op::MEMBER_GET_LIST]),
    Permission::api("member get", &[&op::MEMBER_GET])
        .when(&[Conditional::flag("email", &[&op::MEMBER_GET_LIST])]),
    Permission::api("member update", &[&op::MEMBER_UPDATE])
        .when(&[Conditional::flag("email", &[&op::MEMBER_GET_LIST])]),
    Permission::api("member remove", &[&op::MEMBER_DELETE])
        .when(&[Conditional::flag("email", &[&op::MEMBER_GET_LIST])]),
    Permission::api(
        "member notification-settings list",
        &[&op::MEMBER_NOTIFICATION_SETTINGS_GET_LIST],
    )
    .when(&[Conditional::flag("email", &[&op::MEMBER_GET_LIST])]),
    Permission::api(
        "member notification-settings update",
        &[&op::MEMBER_NOTIFICATION_SETTINGS_UPDATE],
    )
    .when(&[Conditional::flag("email", &[&op::MEMBER_GET_LIST])]),
    Permission::api("invitation list", &[&op::INVITATION_GET_LIST]),
    Permission::api("invitation create", &[&op::INVITATION_CREATE]),
    Permission::api("invitation get", &[&op::INVITATION_GET])
        .when(&[Conditional::flag("email", &[&op::INVITATION_GET_LIST])]),
    Permission::api("invitation delete", &[&op::INVITATION_DELETE])
        .when(&[Conditional::flag("email", &[&op::INVITATION_GET_LIST])]),
];

pub use cli::{
    ByocAccessCommands, ByocCommands, InvitationCommands, MemberCommands,
    NotificationSettingsCommands, OrgCommands, PreviewCommands, PrometheusCommands, QuotaCommands,
    RoleCommands, WarehouseCommands,
};

use crate::cloud::client::{CloudClient, Result as CloudResult};
use crate::cloud::shared::resolve_org_id;
use byoc::{
    build_byoc_access_update_request, build_byoc_create_request,
    build_byoc_enrollment_token_request, build_byoc_update_request, build_byoc_validate_request,
    byoc_access_get, byoc_access_update, byoc_create, byoc_delete, byoc_enrollment_token, byoc_get,
    byoc_private_endpoint_config, byoc_progress, byoc_tags, byoc_update, byoc_validate,
};
use members::{
    build_notification_settings_update_request, invitation_create, invitation_delete,
    invitation_get, invitation_list, member_get, member_list, member_remove, member_update,
    notification_settings_list, notification_settings_update,
};
use org::{
    OrgUpdateOptions, org_balance, org_get, org_inference_usage, org_list, org_notification_types,
    org_notifications, org_observability_usage, org_prometheus, org_prometheus_discovery,
    org_update, org_usage, preview_list, preview_update, quota_get, quota_list,
};
use roles::{
    build_role_create_request, build_role_update_request, role_create, role_delete, role_get,
    role_list, role_update,
};
use warehouses::{build_warehouse_update_request, warehouse_get, warehouse_list, warehouse_update};

pub async fn run_org(client: &CloudClient, command: OrgCommands, json: bool) -> CloudResult<()> {
    match command {
        OrgCommands::List(page) => org_list(client, page, json).await,
        OrgCommands::Get => {
            let org_id = resolve_org_id(client).await?;
            org_get(client, &org_id, json).await
        }
        OrgCommands::Quota { command } => run_quota(client, command, json).await,
        OrgCommands::Balance => org_balance(client, json).await,
        OrgCommands::Notifications(args) => org_notifications(client, args, json).await,
        OrgCommands::NotificationTypes => org_notification_types(client, json).await,
        OrgCommands::Byoc { command } => run_byoc(client, command, json).await,
        OrgCommands::Role { command } => run_role(client, command, json).await,
        OrgCommands::Preview { command } => match command {
            PreviewCommands::List => preview_list(client, json).await,
            PreviewCommands::Update {
                preview_id,
                enabled,
            } => preview_update(client, &preview_id, enabled, json).await,
        },
        OrgCommands::Warehouse { command } => run_warehouse(client, command, json).await,
        OrgCommands::Update {
            name,
            remove_private_endpoint,
            enable_core_dumps,
            is_pci_enabled,
        } => {
            let options = OrgUpdateOptions {
                name,
                remove_private_endpoints: remove_private_endpoint,
                enable_core_dumps,
                is_pci_enabled,
            };
            org_update(client, options, json).await
        }
        OrgCommands::Prometheus {
            command,
            filtered_metrics,
        } => match command {
            Some(PrometheusCommands::Discovery { service_type }) => {
                org_prometheus_discovery(client, filtered_metrics, service_type, json).await
            }
            None => org_prometheus(client, filtered_metrics, json).await,
        },
        OrgCommands::Usage {
            from_date,
            to_date,
            filter,
        } => org_usage(client, &from_date, &to_date, &filter, json).await,
        OrgCommands::InferenceUsage { from_date, to_date } => {
            org_inference_usage(client, &from_date, &to_date, json).await
        }
        OrgCommands::ObservabilityUsage { from_date, to_date } => {
            org_observability_usage(client, &from_date, &to_date, json).await
        }
    }
}

async fn run_role(client: &CloudClient, command: RoleCommands, json: bool) -> CloudResult<()> {
    match command {
        RoleCommands::List(page) => role_list(client, page, json).await,
        RoleCommands::Get { role } => role_get(client, &role.resolve(client).await?, json).await,
        RoleCommands::Create { config_file } => {
            let request = build_role_create_request(&config_file)?;
            role_create(client, request, json).await
        }
        RoleCommands::Update { role, config_file } => {
            let request = build_role_update_request(&config_file)?;
            role_update(client, &role.resolve(client).await?, request, json).await
        }
        RoleCommands::Delete { role } => {
            role_delete(client, &role.resolve(client).await?, json).await
        }
    }
}

async fn run_byoc(client: &CloudClient, command: ByocCommands, json: bool) -> CloudResult<()> {
    match command {
        ByocCommands::Get { byoc } => byoc_get(client, &byoc.resolve(client).await?, json).await,
        ByocCommands::Progress { byoc } => {
            byoc_progress(client, &byoc.resolve(client).await?, json).await
        }
        ByocCommands::PrivateEndpointConfig { byoc } => {
            byoc_private_endpoint_config(client, &byoc.resolve(client).await?, json).await
        }
        ByocCommands::Tags { byoc } => byoc_tags(client, &byoc.resolve(client).await?, json).await,
        ByocCommands::Validate { infrastructure } => {
            let request = build_byoc_validate_request(&infrastructure)?;
            byoc_validate(client, request, json).await
        }
        ByocCommands::Create {
            infrastructure,
            display_name,
        } => {
            let request = build_byoc_create_request(&infrastructure, display_name.as_deref())?;
            byoc_create(client, request, json).await
        }
        ByocCommands::Update { byoc, changes } => {
            let request = build_byoc_update_request(&changes)?;
            byoc_update(client, &byoc.resolve(client).await?, request, json).await
        }
        ByocCommands::Delete { byoc } => {
            byoc_delete(client, &byoc.resolve(client).await?, json).await
        }
        ByocCommands::EnrollmentToken { byoc, ttl_seconds } => {
            let request = build_byoc_enrollment_token_request(ttl_seconds);
            byoc_enrollment_token(client, &byoc.resolve(client).await?, request, json).await
        }
        ByocCommands::Access { command } => run_byoc_access(client, command, json).await,
    }
}

async fn run_byoc_access(
    client: &CloudClient,
    command: ByocAccessCommands,
    json: bool,
) -> CloudResult<()> {
    match command {
        ByocAccessCommands::Get { byoc } => {
            byoc_access_get(client, &byoc.resolve(client).await?, json).await
        }
        ByocAccessCommands::Update { byoc, access } => {
            // Validate before any lookup, so a bad flag combination sends nothing.
            let request = build_byoc_access_update_request(&access)?;
            byoc_access_update(client, &byoc.resolve(client).await?, request, json).await
        }
    }
}

async fn run_quota(client: &CloudClient, command: QuotaCommands, json: bool) -> CloudResult<()> {
    match command {
        QuotaCommands::List => quota_list(client, json).await,
        QuotaCommands::Get { quota } => quota_get(client, &quota, json).await,
    }
}

async fn run_warehouse(
    client: &CloudClient,
    command: WarehouseCommands,
    json: bool,
) -> CloudResult<()> {
    match command {
        WarehouseCommands::List => warehouse_list(client, json).await,
        WarehouseCommands::Get { target } => warehouse_get(client, &target, json).await,
        WarehouseCommands::Update { target, new_name } => {
            let request = build_warehouse_update_request(new_name);
            warehouse_update(client, &target, &request, json).await
        }
    }
}

pub async fn run_member(
    client: &CloudClient,
    command: MemberCommands,
    json: bool,
) -> CloudResult<()> {
    match command {
        MemberCommands::List => member_list(client, json).await,
        MemberCommands::Get { member } => {
            member_get(client, &member.resolve(client).await?, json).await
        }
        MemberCommands::Update {
            member,
            role_id,
            clear_roles,
        } => {
            member_update(
                client,
                &member.resolve(client).await?,
                &role_id,
                clear_roles,
                json,
            )
            .await
        }
        MemberCommands::Remove { member } => {
            member_remove(client, &member.resolve(client).await?, json).await
        }
        MemberCommands::NotificationSettings { command } => match command {
            NotificationSettingsCommands::List { member, page } => {
                notification_settings_list(client, &member.resolve(client).await?, page, json).await
            }
            NotificationSettingsCommands::Update { member, changes } => {
                let request = build_notification_settings_update_request(&changes)?;
                notification_settings_update(client, &member.resolve(client).await?, request, json)
                    .await
            }
        },
    }
}

pub async fn run_invitation(
    client: &CloudClient,
    command: InvitationCommands,
    json: bool,
) -> CloudResult<()> {
    match command {
        InvitationCommands::List => invitation_list(client, json).await,
        InvitationCommands::Create { email, role_id } => {
            invitation_create(client, &email, &role_id, json).await
        }
        InvitationCommands::Get { invitation } => {
            invitation_get(client, &invitation.resolve(client).await?, json).await
        }
        InvitationCommands::Delete { invitation } => {
            invitation_delete(client, &invitation.resolve(client).await?, json).await
        }
    }
}

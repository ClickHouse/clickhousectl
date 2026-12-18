mod cli;
mod client;
mod endpoints;
mod jwt_provider;
mod lifecycle;
mod native_client;
mod query;
mod query_advisor;
pub mod query_key;
mod scaling_schedule;
mod schema_advisor;
mod settings;
mod upgrade_window;

use super::permissions::{
    CLICKHOUSE_BY_NAME, CONFIRM_SERVICE, Conditional, Declaration as Permission,
};
use clickhouse_cloud_api::meta::operations as op;

pub(super) const PERMISSIONS: &[Permission] = &[
    Permission::api("clickhouse list", &[&op::INSTANCE_GET_LIST]),
    Permission::api("clickhouse get", &[&op::INSTANCE_GET])
        .when(&[CLICKHOUSE_BY_NAME]),
    Permission::api("clickhouse dotenv", &[&op::INSTANCE_GET])
        .when(&[CLICKHOUSE_BY_NAME]),
    Permission::api("clickhouse profile list", &[&op::SERVICE_PROFILES_LIST]),
    Permission::api(
        "clickhouse settings list",
        &[&op::SERVICE_CLICKHOUSE_SETTINGS_LIST_GET],
    )
    .when(&[CLICKHOUSE_BY_NAME]),
    Permission::api(
        "clickhouse settings get",
        &[&op::SERVICE_CLICKHOUSE_SETTING_GET],
    )
    .when(&[CLICKHOUSE_BY_NAME]),
    Permission::api(
        "clickhouse settings schema",
        &[&op::SERVICE_CLICKHOUSE_SETTINGS_SCHEMA_GET],
    )
    .when(&[CLICKHOUSE_BY_NAME]),
    Permission::api(
        "clickhouse settings set",
        &[&op::SERVICE_CLICKHOUSE_SETTINGS_UPDATE],
    )
    .when(&[CLICKHOUSE_BY_NAME]),
    Permission::api(
        "clickhouse settings unset",
        &[&op::SERVICE_CLICKHOUSE_SETTING_DELETE],
    )
    .when(&[CLICKHOUSE_BY_NAME]),
    Permission::api("clickhouse scaling-schedule get", &[&op::SCALING_SCHEDULE_GET]).when(&[
        CLICKHOUSE_BY_NAME,
        CONFIRM_SERVICE,
    ]),
    Permission::api(
        "clickhouse scaling-schedule set",
        &[&op::SCALING_SCHEDULE_UPSERT],
    )
    .when(&[
        CLICKHOUSE_BY_NAME,
        CONFIRM_SERVICE,
    ]),
    Permission::api(
        "clickhouse scaling-schedule delete",
        &[&op::SCALING_SCHEDULE_DELETE],
    )
    .when(&[
        CLICKHOUSE_BY_NAME,
        CONFIRM_SERVICE,
    ]),
    Permission::api("clickhouse start", &[&op::INSTANCE_STATE_UPDATE]).when(&[
        CLICKHOUSE_BY_NAME,
        Conditional::flag("wait", &[&op::INSTANCE_GET]),
    ]),
    Permission::api("clickhouse wake", &[&op::INSTANCE_STATE_UPDATE]).when(&[
        CLICKHOUSE_BY_NAME,
        Conditional::flag("wait", &[&op::INSTANCE_GET]),
    ]),
    Permission::api("clickhouse stop", &[&op::INSTANCE_STATE_UPDATE]).when(&[
        CLICKHOUSE_BY_NAME,
        Conditional::flag("wait", &[&op::INSTANCE_GET]),
    ]),
    Permission::api("clickhouse scale", &[&op::INSTANCE_REPLICA_SCALING_UPDATE])
        .when(&[CLICKHOUSE_BY_NAME]),
    Permission::api("clickhouse reset-password", &[&op::INSTANCE_PASSWORD_UPDATE])
        .when(&[CLICKHOUSE_BY_NAME]),
    Permission::api(
        "clickhouse query-endpoint get",
        &[&op::INSTANCE_QUERY_ENDPOINT_GET],
    )
    .when(&[
        CLICKHOUSE_BY_NAME,
        CONFIRM_SERVICE,
    ]),
    Permission::api(
        "clickhouse query-endpoint create",
        &[
            &op::INSTANCE_QUERY_ENDPOINT_GET,
            &op::INSTANCE_QUERY_ENDPOINT_UPSERT,
        ],
    )
    .when(&[
        CLICKHOUSE_BY_NAME,
        CONFIRM_SERVICE,
    ]),
    Permission::api(
        "clickhouse query-endpoint delete",
        &[&op::INSTANCE_QUERY_ENDPOINT_DELETE],
    )
    .when(&[
        CLICKHOUSE_BY_NAME,
        CONFIRM_SERVICE,
    ]),
    Permission::api(
        "clickhouse private-endpoint create",
        &[&op::INSTANCE_PRIVATE_ENDPOINT_CREATE],
    )
    .when(&[CLICKHOUSE_BY_NAME]),
    Permission::api(
        "clickhouse private-endpoint get-config",
        &[&op::INSTANCE_PRIVATE_ENDPOINT_CONFIG_GET],
    )
    .when(&[
        CLICKHOUSE_BY_NAME,
        CONFIRM_SERVICE,
    ]),
    Permission::api("clickhouse upgrade-window get", &[&op::UPGRADE_WINDOW_GET]).when(&[
        CLICKHOUSE_BY_NAME,
        CONFIRM_SERVICE,
    ]),
    Permission::api("clickhouse upgrade-window set", &[&op::UPGRADE_WINDOW_UPDATE]).when(&[
        CLICKHOUSE_BY_NAME,
        CONFIRM_SERVICE,
    ]),
    Permission::api(
        "clickhouse upgrade-window delete",
        &[&op::UPGRADE_WINDOW_DELETE],
    )
    .when(&[
        CLICKHOUSE_BY_NAME,
        CONFIRM_SERVICE,
    ]),
    Permission::api(
        "clickhouse replica-aware-routing get",
        &[&op::REPLICA_AWARE_ROUTING_GET],
    )
    .when(&[
        CLICKHOUSE_BY_NAME,
        CONFIRM_SERVICE,
    ]),
    Permission::api(
        "clickhouse replica-aware-routing update",
        &[&op::REPLICA_AWARE_ROUTING_UPDATE],
    )
    .when(&[
        CLICKHOUSE_BY_NAME,
        CONFIRM_SERVICE,
    ]),
    Permission::api("clickhouse jwt-provider list", &[&op::JWT_PROVIDER_GET_LIST])
        .when(&[CLICKHOUSE_BY_NAME]),
    Permission::api("clickhouse jwt-provider get", &[&op::JWT_PROVIDER_GET])
        .when(&[CLICKHOUSE_BY_NAME]),
    Permission::api("clickhouse jwt-provider create", &[&op::JWT_PROVIDER_CREATE])
        .when(&[CLICKHOUSE_BY_NAME]),
    Permission::api("clickhouse jwt-provider update", &[&op::JWT_PROVIDER_UPDATE])
        .when(&[CLICKHOUSE_BY_NAME]),
    Permission::api("clickhouse jwt-provider delete", &[&op::JWT_PROVIDER_DELETE])
        .when(&[CLICKHOUSE_BY_NAME]),
    Permission::api(
        "clickhouse query-advisor list",
        &[&op::QUERY_ADVISOR_LIST_RECOMMENDATIONS],
    )
    .when(&[CLICKHOUSE_BY_NAME, CONFIRM_SERVICE]),
    Permission::api(
        "clickhouse query-advisor get",
        &[&op::QUERY_ADVISOR_GET_RECOMMENDATION],
    )
    .when(&[CLICKHOUSE_BY_NAME, CONFIRM_SERVICE]),
    Permission::api(
        "clickhouse query-advisor dismiss",
        &[&op::QUERY_ADVISOR_RECOMMENDATION_STATUS_UPDATE],
    )
    .when(&[CLICKHOUSE_BY_NAME, CONFIRM_SERVICE]),
    Permission::api(
        "clickhouse schema-advisor recommendation list",
        &[&op::SCHEMA_ADVISOR_LIST_TABLE_RECOMMENDATIONS],
    )
    .when(&[CLICKHOUSE_BY_NAME, CONFIRM_SERVICE]),
    Permission::api(
        "clickhouse schema-advisor recommendation get",
        &[&op::SCHEMA_ADVISOR_GET_TABLE_RECOMMENDATION],
    )
    .when(&[CLICKHOUSE_BY_NAME, CONFIRM_SERVICE]),
    Permission::api(
        "clickhouse schema-advisor recommendation dismiss",
        &[&op::SCHEMA_ADVISOR_RECOMMENDATION_STATUS_UPDATE],
    )
    .when(&[CLICKHOUSE_BY_NAME, CONFIRM_SERVICE]),
    Permission::api(
        "clickhouse schema-advisor recommendation generate-plan",
        &[&op::SCHEMA_ADVISOR_GENERATE_PLAN_FROM_RECOMMENDATION],
    )
    .when(&[
        CLICKHOUSE_BY_NAME,
        CONFIRM_SERVICE,
        Conditional::flag("wait", &[&op::SCHEMA_ADVISOR_GET_PLAN]),
    ]),
    Permission::api(
        "clickhouse schema-advisor plan list",
        &[&op::SCHEMA_ADVISOR_LIST_PLANS],
    )
    .when(&[CLICKHOUSE_BY_NAME, CONFIRM_SERVICE]),
    Permission::api(
        "clickhouse schema-advisor plan get",
        &[&op::SCHEMA_ADVISOR_GET_PLAN],
    )
    .when(&[CLICKHOUSE_BY_NAME, CONFIRM_SERVICE]),
    Permission::api(
        "clickhouse schema-advisor plan generate",
        &[&op::SCHEMA_ADVISOR_GENERATE_PLAN],
    )
    .when(&[
        CLICKHOUSE_BY_NAME,
        CONFIRM_SERVICE,
        Conditional::flag("wait", &[&op::SCHEMA_ADVISOR_GET_PLAN]),
    ]),
    Permission::api(
        "clickhouse schema-advisor plan approve",
        &[&op::SCHEMA_ADVISOR_PLAN_STATUS_UPDATE],
    )
    .when(&[CLICKHOUSE_BY_NAME, CONFIRM_SERVICE]),
    Permission::api(
        "clickhouse schema-advisor plan dismiss",
        &[&op::SCHEMA_ADVISOR_PLAN_STATUS_UPDATE],
    )
    .when(&[CLICKHOUSE_BY_NAME, CONFIRM_SERVICE]),
    Permission::api(
        "clickhouse schema-advisor benchmark list",
        &[&op::SCHEMA_ADVISOR_LIST_BENCHMARKS],
    )
    .when(&[CLICKHOUSE_BY_NAME, CONFIRM_SERVICE]),
    Permission::api(
        "clickhouse schema-advisor benchmark get",
        &[&op::SCHEMA_ADVISOR_GET_BENCHMARK],
    )
    .when(&[CLICKHOUSE_BY_NAME, CONFIRM_SERVICE]),
    Permission::api(
        "clickhouse schema-advisor benchmark start",
        &[&op::SCHEMA_ADVISOR_START_BENCHMARK],
    )
    .when(&[
        CLICKHOUSE_BY_NAME,
        CONFIRM_SERVICE,
        Conditional::flag("wait", &[&op::SCHEMA_ADVISOR_GET_BENCHMARK]),
    ]),
    Permission::api(
        "clickhouse schema-advisor benchmark cancel",
        &[&op::SCHEMA_ADVISOR_UPDATE_BENCHMARK_STATUS],
    )
    .when(&[CLICKHOUSE_BY_NAME, CONFIRM_SERVICE]),
    Permission::api(
        "clickhouse schema-advisor promotion get",
        &[&op::SCHEMA_ADVISOR_GET_PROMOTION],
    )
    .when(&[CLICKHOUSE_BY_NAME, CONFIRM_SERVICE]),
    Permission::api(
        "clickhouse schema-advisor promotion start",
        &[&op::SCHEMA_ADVISOR_START_PROMOTION],
    )
    .when(&[
        CLICKHOUSE_BY_NAME,
        CONFIRM_SERVICE,
        Conditional::flag("wait", &[&op::SCHEMA_ADVISOR_GET_PROMOTION]),
    ]),
    Permission::api(
        "clickhouse schema-advisor promotion cancel",
        &[&op::SCHEMA_ADVISOR_PROMOTION_STATUS_UPDATE],
    )
    .when(&[CLICKHOUSE_BY_NAME, CONFIRM_SERVICE]),
    Permission::api(
        "clickhouse schema-advisor finalization get",
        &[&op::SCHEMA_ADVISOR_GET_FINALIZATION],
    )
    .when(&[CLICKHOUSE_BY_NAME, CONFIRM_SERVICE]),
    Permission::api(
        "clickhouse schema-advisor finalization apply",
        &[&op::SCHEMA_ADVISOR_FINALIZATION_STATUS_UPDATE],
    )
    .when(&[CLICKHOUSE_BY_NAME, CONFIRM_SERVICE]),
    Permission::api(
        "clickhouse schema-advisor finalization materialize",
        &[&op::SCHEMA_ADVISOR_FINALIZATION_STATUS_UPDATE],
    )
    .when(&[CLICKHOUSE_BY_NAME, CONFIRM_SERVICE]),
    Permission::api(
        "clickhouse schema-advisor finalization cleanup",
        &[&op::SCHEMA_ADVISOR_FINALIZATION_STATUS_UPDATE],
    )
    .when(&[CLICKHOUSE_BY_NAME, CONFIRM_SERVICE]),
    Permission::api("clickhouse prometheus", &[&op::INSTANCE_PROMETHEUS_GET])
        .when(&[CLICKHOUSE_BY_NAME]),
    Permission::api("clickhouse create", &[&op::INSTANCE_CREATE])
        .when(&[
            Conditional::new("Dynamic BYOC profile", &[&op::SERVICE_PROFILES_LIST])
                .when_any_flag(&["byoc-id", "profile"]),
            Conditional::flag("wait", &[&op::INSTANCE_GET]),
        ])
        .authorization(
            "--deletion-protection also needs control-plane:service:delete on every service in \
             the organization.",
        ),
    Permission::api("clickhouse delete", &[&op::INSTANCE_DELETE]).when(&[
        CLICKHOUSE_BY_NAME,
        Conditional::flag("force", &[&op::INSTANCE_GET, &op::INSTANCE_STATE_UPDATE]),
        Conditional::flag("wait", &[&op::INSTANCE_GET]),
        Conditional::new("Diagnosing a rejected delete", &[&op::INSTANCE_GET]),
    ]),
    Permission::api("clickhouse update", &[&op::INSTANCE_UPDATE])
        .when(&[
            CLICKHOUSE_BY_NAME,
            Conditional::new("Removing IPs/endpoints/tags", &[&op::INSTANCE_GET]),
        ])
        .authorization(
            "Changing --deletion-protection also needs control-plane:service:delete on the service.",
        ),
    SERVICE_QUERY,
    Permission::api("clickhouse client", &[])
        .when(&[
            Conditional::new("service ID", &[&op::INSTANCE_GET]),
            CLICKHOUSE_BY_NAME,
        ])
        .authorization("SQL runs as the Cloud user who signs in through the browser."),
];

// `OPENAPI_KEY_GET` is tolerated rather than required because failed key lookups
// simply retain existing bindings instead of blocking first-use binding.
const SERVICE_QUERY: Permission = Permission::api("clickhouse query", &[])
    .when(&[
        Conditional::new("service ID", &[&op::INSTANCE_GET]),
        CLICKHOUSE_BY_NAME,
        Conditional::new(
            "first use",
            &[
                &op::WHOAMI_GET,
                &op::INSTANCE_QUERY_ENDPOINT_GET,
                &op::INSTANCE_QUERY_ENDPOINT_UPSERT,
            ],
        ),
        Conditional::tolerated(
            "Pruning bindings of deleted keys on first use",
            &[&op::OPENAPI_KEY_GET],
        ),
    ])
    .authorization(
        "SQL runs with the endpoint's role (`sql_console_admin` if the CLI creates it). \
         OAuth: read-only SQL.",
    );

pub(crate) use native_client::service_client;

pub use cli::{
    JwtProviderCommands, PrivateEndpointCommands, QueryAdvisorCommands, QueryEndpointCommands,
    ReplicaAwareRoutingCommands, ScalingScheduleCommands, SchemaAdvisorBenchmarkCommands,
    SchemaAdvisorCommands, SchemaAdvisorFinalizationCommands, SchemaAdvisorPlanCommands,
    SchemaAdvisorPromotionCommands, SchemaAdvisorRecommendationCommands, ServiceCommands,
    ServiceProfileCommands, ServiceSettingsCommands, UpgradeWindowCommands,
};

use crate::cloud::client::{CloudClient, Result as CloudResult};
use endpoints::{
    QueryEndpointCreateOptions, private_endpoint_create, private_endpoint_get_config,
    query_endpoint_create, query_endpoint_delete, query_endpoint_get,
};
use jwt_provider::{
    JwtProviderConfig, jwt_provider_create, jwt_provider_delete, jwt_provider_get,
    jwt_provider_list, jwt_provider_update,
};
use lifecycle::{
    CreateServiceOptions, ServiceResetPasswordOptions, ServiceScaleOptions, ServiceUpdateOptions,
    read_backup_encryption_config, service_create, service_delete, service_dotenv, service_get,
    service_list, service_prometheus, service_reset_password, service_scale, service_start,
    service_stop, service_update, service_wake,
};
use query::{ServiceQueryOptions, service_query};
use query_advisor::{query_advisor_dismiss, query_advisor_get, query_advisor_list};
use scaling_schedule::{scaling_schedule_delete, scaling_schedule_get, scaling_schedule_set};
use schema_advisor::{
    FinalizationAction, PlanStatusAction, benchmark_cancel, benchmark_get, benchmark_list,
    benchmark_start, finalization_get, finalization_update, plan_generate, plan_get, plan_list,
    plan_update_status, promotion_cancel, promotion_get, promotion_start, recommendation_dismiss,
    recommendation_generate_plan, recommendation_get, recommendation_list,
};
use settings::{
    service_setting_get, service_setting_unset, service_settings_list, service_settings_schema,
    service_settings_set,
};
use upgrade_window::{
    build_replica_aware_routing_request, replica_aware_routing_get, replica_aware_routing_update,
    service_profile_list, upgrade_window_delete, upgrade_window_get, upgrade_window_set,
};

pub async fn run(client: &CloudClient, command: ServiceCommands, json: bool) -> CloudResult<()> {
    match command {
        ServiceCommands::List { filter } => service_list(client, &filter, json).await,
        ServiceCommands::Get { service } => {
            service_get(client, &service.resolve(client).await?, json).await
        }
        ServiceCommands::Dotenv { service, local } => {
            service_dotenv(client, &service.resolve(client).await?, local, json).await
        }
        ServiceCommands::Profile { command } => match command {
            ServiceProfileCommands::List { region, byoc_id } => {
                service_profile_list(client, region.as_deref(), byoc_id.as_deref(), json).await
            }
        },
        ServiceCommands::Settings { command } => match command {
            ServiceSettingsCommands::List { service } => {
                service_settings_list(client, &service.resolve(client).await?, json).await
            }
            ServiceSettingsCommands::Get { service, setting } => {
                service_setting_get(client, &service.resolve(client).await?, &setting, json).await
            }
            ServiceSettingsCommands::Schema { service } => {
                service_settings_schema(client, &service.resolve(client).await?, json).await
            }
            ServiceSettingsCommands::Set {
                service,
                setting,
                settings_file,
                reset,
            } => {
                service_settings_set(
                    client,
                    &service.resolve(client).await?,
                    &setting,
                    settings_file.as_deref(),
                    &reset,
                    json,
                )
                .await
            }
            ServiceSettingsCommands::Unset { service, setting } => {
                service_setting_unset(client, &service.resolve(client).await?, &setting, json).await
            }
        },
        ServiceCommands::ScalingSchedule { command } => match command {
            ScalingScheduleCommands::Get { service } => {
                scaling_schedule_get(client, &service.resolve(client).await?, json).await
            }
            ScalingScheduleCommands::Set { service, file } => {
                scaling_schedule_set(client, &service.resolve(client).await?, &file, json).await
            }
            ScalingScheduleCommands::Delete { service } => {
                scaling_schedule_delete(client, &service.resolve(client).await?, json).await
            }
        },
        ServiceCommands::Create {
            name,
            provider,
            region,
            min_replica_memory_gb,
            max_replica_memory_gb,
            num_replicas,
            min_replicas,
            max_replicas,
            autoscaling_mode,
            idle_scaling,
            idle_timeout_minutes,
            ip_allow,
            backup_id,
            backup_encryption_config,
            release_channel,
            data_warehouse_id,
            data_warehouse_name,
            readonly,
            enable_tde,
            compliance_type,
            profile,
            byoc_id,
            tag,
            enable_endpoint,
            disable_endpoint,
            private_preview_terms_checked,
            enable_core_dumps,
            deletion_protection,
            dotenv,
            wait,
        } => {
            let options = CreateServiceOptions {
                name,
                provider,
                region,
                min_replica_memory_gb,
                max_replica_memory_gb,
                num_replicas,
                min_replicas,
                max_replicas,
                autoscaling_mode,
                idle_scaling,
                idle_timeout_minutes,
                ip_allow,
                backup_id,
                backup_encryption_config: backup_encryption_config
                    .as_deref()
                    .map(read_backup_encryption_config)
                    .transpose()?,
                release_channel,
                data_warehouse_id,
                data_warehouse_name,
                is_readonly: readonly,
                enable_tde,
                compliance_type,
                profile,
                byoc_id,
                tags: tag,
                enable_endpoints: enable_endpoint,
                disable_endpoints: disable_endpoint,
                private_preview_terms_checked,
                enable_core_dumps,
                deletion_protection,
            };
            service_create(client, options, dotenv.as_deref(), wait, json).await
        }
        ServiceCommands::Delete {
            service,
            force,
            wait,
        } => service_delete(client, &service.resolve(client).await?, force, wait, json).await,
        ServiceCommands::Start { service, wait } => {
            service_start(client, &service.resolve(client).await?, wait, json).await
        }
        ServiceCommands::Wake { service, wait } => {
            service_wake(client, &service.resolve(client).await?, wait, json).await
        }
        ServiceCommands::Stop { service, wait } => {
            service_stop(client, &service.resolve(client).await?, wait, json).await
        }
        ServiceCommands::Update {
            service,
            name,
            add_ip_allow,
            remove_ip_allow,
            add_private_endpoint_id,
            remove_private_endpoint_id,
            release_channel,
            enable_endpoint,
            disable_endpoint,
            transparent_data_encryption_key_id,
            add_tag,
            remove_tag,
            enable_core_dumps,
            deletion_protection,
        } => {
            let options = ServiceUpdateOptions {
                name,
                add_ip_allow,
                remove_ip_allow,
                add_private_endpoint_ids: add_private_endpoint_id,
                remove_private_endpoint_ids: remove_private_endpoint_id,
                release_channel,
                enable_endpoints: enable_endpoint,
                disable_endpoints: disable_endpoint,
                transparent_data_encryption_key_id,
                add_tags: add_tag,
                remove_tags: remove_tag,
                enable_core_dumps,
                deletion_protection,
            };
            service_update(client, &service.resolve(client).await?, options, json).await
        }
        ServiceCommands::Scale {
            service,
            min_replica_memory_gb,
            max_replica_memory_gb,
            num_replicas,
            min_replicas,
            max_replicas,
            autoscaling_mode,
            idle_scaling,
            idle_timeout_minutes,
            profile,
        } => {
            service_scale(
                client,
                &service.resolve(client).await?,
                ServiceScaleOptions {
                    min_replica_memory_gb,
                    max_replica_memory_gb,
                    num_replicas,
                    min_replicas,
                    max_replicas,
                    autoscaling_mode,
                    idle_scaling,
                    idle_timeout_minutes,
                    profile,
                },
                json,
            )
            .await
        }
        ServiceCommands::ResetPassword {
            service,
            new_password_hash,
            new_double_sha1_hash,
        } => {
            let options = ServiceResetPasswordOptions {
                new_password_hash,
                new_double_sha1_hash,
            };
            service_reset_password(client, &service.resolve(client).await?, options, json).await
        }
        ServiceCommands::QueryEndpoint { command } => match command {
            QueryEndpointCommands::Get { service } => {
                query_endpoint_get(client, &service.resolve(client).await?, json).await
            }
            QueryEndpointCommands::Create {
                service,
                role,
                open_api_key,
                replace_open_api_keys,
                allowed_origins,
            } => {
                let options = QueryEndpointCreateOptions {
                    roles: role,
                    open_api_keys: open_api_key,
                    replace_open_api_keys,
                    allowed_origins,
                };
                query_endpoint_create(client, &service.resolve(client).await?, options, json).await
            }
            QueryEndpointCommands::Delete { service } => {
                query_endpoint_delete(client, &service.resolve(client).await?, json).await
            }
        },
        ServiceCommands::PrivateEndpoint { command } => match command {
            PrivateEndpointCommands::Create {
                service,
                endpoint_id,
                description,
            } => {
                private_endpoint_create(
                    client,
                    &service.resolve(client).await?,
                    &endpoint_id,
                    description.as_deref(),
                    json,
                )
                .await
            }
            PrivateEndpointCommands::GetConfig { service } => {
                private_endpoint_get_config(client, &service.resolve(client).await?, json).await
            }
        },
        ServiceCommands::Snapshot { command } => {
            crate::cloud::backups::run_snapshot(client, command, json).await
        }
        ServiceCommands::BackupConfig { command } => {
            crate::cloud::backups::run_config(client, command, json).await
        }
        ServiceCommands::UpgradeWindow { command } => match command {
            UpgradeWindowCommands::Get { service } => {
                upgrade_window_get(client, &service.resolve(client).await?, json).await
            }
            UpgradeWindowCommands::Set {
                service,
                weekday,
                start_hour,
            } => {
                upgrade_window_set(
                    client,
                    &service.resolve(client).await?,
                    weekday,
                    &start_hour,
                    json,
                )
                .await
            }
            UpgradeWindowCommands::Delete { service } => {
                upgrade_window_delete(client, &service.resolve(client).await?, json).await
            }
        },
        ServiceCommands::ReplicaAwareRouting { command } => match command {
            ReplicaAwareRoutingCommands::Get { service } => {
                replica_aware_routing_get(client, &service.resolve(client).await?, json).await
            }
            ReplicaAwareRoutingCommands::Update {
                service,
                http_enabled,
                native_enabled,
            } => {
                replica_aware_routing_update(
                    client,
                    &service.resolve(client).await?,
                    build_replica_aware_routing_request(http_enabled, native_enabled),
                    json,
                )
                .await
            }
        },
        ServiceCommands::JwtProvider { command } => match command {
            JwtProviderCommands::List { service } => {
                jwt_provider_list(client, &service.resolve(client).await?, json).await
            }
            JwtProviderCommands::Get { target } => {
                jwt_provider_get(
                    client,
                    &target.service.resolve(client).await?,
                    &target.jwt_provider,
                    json,
                )
                .await
            }
            JwtProviderCommands::Create {
                service,
                name,
                issuer,
                audience,
                jwks_url,
                roles_claim,
            } => {
                jwt_provider_create(
                    client,
                    &service.resolve(client).await?,
                    &name,
                    JwtProviderConfig {
                        issuer,
                        audience,
                        jwks_url,
                        roles_claim,
                    },
                    json,
                )
                .await
            }
            JwtProviderCommands::Update {
                target,
                issuer,
                audience,
                jwks_url,
                roles_claim,
            } => {
                jwt_provider_update(
                    client,
                    &target.service.resolve(client).await?,
                    &target.jwt_provider,
                    JwtProviderConfig {
                        issuer,
                        audience,
                        jwks_url,
                        roles_claim,
                    },
                    json,
                )
                .await
            }
            JwtProviderCommands::Delete { target } => {
                jwt_provider_delete(
                    client,
                    &target.service.resolve(client).await?,
                    &target.jwt_provider,
                    json,
                )
                .await
            }
        },
        ServiceCommands::QueryAdvisor { command } => match command {
            QueryAdvisorCommands::List {
                service,
                normalized_query_hash,
            } => {
                query_advisor_list(
                    client,
                    &service.resolve(client).await?,
                    normalized_query_hash.as_deref(),
                    json,
                )
                .await
            }
            QueryAdvisorCommands::Get {
                service,
                recommendation_id,
            } => {
                query_advisor_get(
                    client,
                    &service.resolve(client).await?,
                    &recommendation_id,
                    json,
                )
                .await
            }
            QueryAdvisorCommands::Dismiss {
                service,
                recommendation_id,
            } => {
                query_advisor_dismiss(
                    client,
                    &service.resolve(client).await?,
                    &recommendation_id,
                    json,
                )
                .await
            }
        },
        ServiceCommands::SchemaAdvisor { command } => match command {
            SchemaAdvisorCommands::Recommendation { command } => match command {
                SchemaAdvisorRecommendationCommands::List {
                    service,
                    table_name,
                } => {
                    recommendation_list(
                        client,
                        &service.resolve(client).await?,
                        table_name.as_deref(),
                        json,
                    )
                    .await
                }
                SchemaAdvisorRecommendationCommands::Get {
                    service,
                    recommendation_id,
                } => {
                    recommendation_get(
                        client,
                        &service.resolve(client).await?,
                        &recommendation_id,
                        json,
                    )
                    .await
                }
                SchemaAdvisorRecommendationCommands::Dismiss {
                    service,
                    recommendation_id,
                } => {
                    recommendation_dismiss(
                        client,
                        &service.resolve(client).await?,
                        &recommendation_id,
                        json,
                    )
                    .await
                }
                SchemaAdvisorRecommendationCommands::GeneratePlan {
                    service,
                    recommendation_id,
                    wait,
                } => {
                    recommendation_generate_plan(
                        client,
                        &service.resolve(client).await?,
                        &recommendation_id,
                        wait,
                        json,
                    )
                    .await
                }
            },
            SchemaAdvisorCommands::Plan { command } => match command {
                SchemaAdvisorPlanCommands::List { service } => {
                    plan_list(client, &service.resolve(client).await?, json).await
                }
                SchemaAdvisorPlanCommands::Get { service, plan_id } => {
                    plan_get(client, &service.resolve(client).await?, &plan_id, json).await
                }
                SchemaAdvisorPlanCommands::Generate {
                    service,
                    table,
                    prompt,
                    database,
                    wait,
                } => {
                    plan_generate(
                        client,
                        &service.resolve(client).await?,
                        table,
                        prompt,
                        database,
                        wait,
                        json,
                    )
                    .await
                }
                SchemaAdvisorPlanCommands::Approve { service, plan_id } => {
                    plan_update_status(
                        client,
                        &service.resolve(client).await?,
                        &plan_id,
                        PlanStatusAction::Approve,
                        json,
                    )
                    .await
                }
                SchemaAdvisorPlanCommands::Dismiss { service, plan_id } => {
                    plan_update_status(
                        client,
                        &service.resolve(client).await?,
                        &plan_id,
                        PlanStatusAction::Dismiss,
                        json,
                    )
                    .await
                }
            },
            SchemaAdvisorCommands::Benchmark { command } => match command {
                SchemaAdvisorBenchmarkCommands::List { service, plan_id } => {
                    benchmark_list(client, &service.resolve(client).await?, &plan_id, json).await
                }
                SchemaAdvisorBenchmarkCommands::Get {
                    service,
                    plan_id,
                    benchmark_id,
                } => {
                    benchmark_get(
                        client,
                        &service.resolve(client).await?,
                        &plan_id,
                        &benchmark_id,
                        json,
                    )
                    .await
                }
                SchemaAdvisorBenchmarkCommands::Start {
                    service,
                    plan_id,
                    target,
                    wait,
                } => {
                    benchmark_start(
                        client,
                        &service.resolve(client).await?,
                        &plan_id,
                        target,
                        wait,
                        json,
                    )
                    .await
                }
                SchemaAdvisorBenchmarkCommands::Cancel {
                    service,
                    plan_id,
                    benchmark_id,
                } => {
                    benchmark_cancel(
                        client,
                        &service.resolve(client).await?,
                        &plan_id,
                        &benchmark_id,
                        json,
                    )
                    .await
                }
            },
            SchemaAdvisorCommands::Promotion { command } => match command {
                SchemaAdvisorPromotionCommands::Get { service, plan_id } => {
                    promotion_get(client, &service.resolve(client).await?, &plan_id, json).await
                }
                SchemaAdvisorPromotionCommands::Start {
                    service,
                    plan_id,
                    candidate,
                    verification,
                    wait,
                } => {
                    promotion_start(
                        client,
                        &service.resolve(client).await?,
                        &plan_id,
                        candidate,
                        verification,
                        wait,
                        json,
                    )
                    .await
                }
                SchemaAdvisorPromotionCommands::Cancel { service, plan_id } => {
                    promotion_cancel(client, &service.resolve(client).await?, &plan_id, json).await
                }
            },
            SchemaAdvisorCommands::Finalization { command } => match command {
                SchemaAdvisorFinalizationCommands::Get { service, plan_id } => {
                    finalization_get(client, &service.resolve(client).await?, &plan_id, json).await
                }
                SchemaAdvisorFinalizationCommands::Apply {
                    service,
                    plan_id,
                    expected_sql,
                } => {
                    finalization_update(
                        client,
                        &service.resolve(client).await?,
                        &plan_id,
                        FinalizationAction::Apply,
                        expected_sql,
                        json,
                    )
                    .await
                }
                SchemaAdvisorFinalizationCommands::Materialize {
                    service,
                    plan_id,
                    expected_sql,
                } => {
                    finalization_update(
                        client,
                        &service.resolve(client).await?,
                        &plan_id,
                        FinalizationAction::Materialize,
                        expected_sql,
                        json,
                    )
                    .await
                }
                SchemaAdvisorFinalizationCommands::Cleanup {
                    service,
                    plan_id,
                    expected_sql,
                } => {
                    finalization_update(
                        client,
                        &service.resolve(client).await?,
                        &plan_id,
                        FinalizationAction::Cleanup,
                        expected_sql,
                        json,
                    )
                    .await
                }
            },
        },
        ServiceCommands::Prometheus {
            service,
            filtered_metrics,
        } => service_prometheus(client, &service.resolve(client).await?, filtered_metrics).await,
        ServiceCommands::Query {
            service,
            query,
            queries_file,
            database,
            format,
            no_auto_enable,
        } => {
            let options = ServiceQueryOptions {
                service,
                query,
                queries_file,
                database,
                format,
                json,
                no_auto_enable,
            };
            service_query(client, options).await
        }
        // It execs a local program and fails with local errors, so
        // `cloud::run` hands it to `service_client` before this router.
        ServiceCommands::Client(_) => Err(crate::cloud::client::CloudError::new(
            "`cloud clickhouse client` is not routed through the Cloud command dispatcher",
        )),
    }
}

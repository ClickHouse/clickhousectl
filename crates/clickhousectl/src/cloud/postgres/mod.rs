mod cli;
mod client;
mod config;
mod data_api;
mod jwt_provider;
mod lifecycle;
mod observability;
mod private_endpoint;
mod query;
mod topology;

use super::permissions::{Conditional, Declaration as Permission, POSTGRES_BY_NAME};
use clickhouse_cloud_api::meta::operations as op;

/// Follow-up GET used by `CloudClient::convert_postgres_by_id_result` to
/// distinguish a missing service from a rejected subresource or write request.
const CONFIRM_POSTGRES_SERVICE: Conditional =
    Conditional::new("On a rejected ID", &[&op::POSTGRES_SERVICE_GET]);

/// The `postgres get` probe of a `--wait`.
const WAIT_FOR_POSTGRES: Conditional = Conditional::flag("wait", &[&op::POSTGRES_SERVICE_GET]);

pub(super) const PERMISSIONS: &[Permission] = &[
    Permission::api("postgres list", &[&op::POSTGRES_SERVICE_GET_LIST]),
    Permission::api("postgres get", &[&op::POSTGRES_SERVICE_GET]).when(&[POSTGRES_BY_NAME]),
    Permission::api("postgres logs", &[&op::POSTGRES_LOGS_GET_LIST])
        .when(&[POSTGRES_BY_NAME, CONFIRM_POSTGRES_SERVICE]),
    // `postgres_query` rejects API keys before resolving the org or `--postgres`,
    // so the lookups below run only with OAuth and API-key lines never apply.
    Permission::api("postgres query", &[])
        .when(&[POSTGRES_BY_NAME])
        .oauth_only("OAuth only; SQL uses database privileges and must be read-only."),
    Permission::api("postgres create", &[&op::POSTGRES_SERVICE_CREATE]).when(&[WAIT_FOR_POSTGRES]),
    Permission::api(
        "postgres delete",
        &[&op::POSTGRES_SERVICE_GET, &op::POSTGRES_SERVICE_DELETE],
    )
    .when(&[POSTGRES_BY_NAME]),
    Permission::api("postgres certs get", &[&op::POSTGRES_SERVICE_CERTS_GET])
        .when(&[POSTGRES_BY_NAME, CONFIRM_POSTGRES_SERVICE]),
    Permission::api("postgres config get", &[&op::POSTGRES_INSTANCE_CONFIG_GET])
        .when(&[POSTGRES_BY_NAME, CONFIRM_POSTGRES_SERVICE]),
    Permission::api(
        "postgres config replace",
        &[&op::POSTGRES_INSTANCE_CONFIG_POST],
    )
    .when(&[POSTGRES_BY_NAME, CONFIRM_POSTGRES_SERVICE]),
    Permission::api(
        "postgres config patch",
        &[&op::POSTGRES_INSTANCE_CONFIG_PATCH],
    )
    .when(&[POSTGRES_BY_NAME, CONFIRM_POSTGRES_SERVICE]),
    Permission::api(
        "postgres reset-password",
        &[&op::POSTGRES_SERVICE_SET_PASSWORD],
    )
    .when(&[POSTGRES_BY_NAME, CONFIRM_POSTGRES_SERVICE]),
    Permission::api(
        "postgres read-replica create",
        &[&op::POSTGRES_INSTANCE_CREATE_READ_REPLICA],
    )
    .when(&[
        POSTGRES_BY_NAME,
        CONFIRM_POSTGRES_SERVICE,
        WAIT_FOR_POSTGRES,
    ]),
    Permission::api("postgres metrics", &[&op::POSTGRES_INSTANCE_METRICS_GET])
        .when(&[POSTGRES_BY_NAME, CONFIRM_POSTGRES_SERVICE]),
    Permission::api(
        "postgres slow-queries list",
        &[&op::SLOW_QUERY_PATTERNS_GET_LIST],
    )
    .when(&[POSTGRES_BY_NAME, CONFIRM_POSTGRES_SERVICE]),
    Permission::api("postgres slow-queries get", &[&op::SLOW_QUERY_PATTERN_GET])
        .when(&[POSTGRES_BY_NAME, CONFIRM_POSTGRES_SERVICE]),
    Permission::api(
        "postgres blocking-queries list",
        &[&op::POSTGRES_BLOCKING_QUERIES_GET_LIST],
    )
    .when(&[POSTGRES_BY_NAME, CONFIRM_POSTGRES_SERVICE]),
    Permission::api(
        "postgres prometheus service",
        &[&op::POSTGRES_INSTANCE_PROMETHEUS_GET],
    )
    .when(&[POSTGRES_BY_NAME, CONFIRM_POSTGRES_SERVICE]),
    Permission::api(
        "postgres prometheus org",
        &[&op::POSTGRES_ORG_PROMETHEUS_GET],
    ),
    Permission::api(
        "postgres backup list",
        &[&op::POSTGRES_SERVICE_BACKUP_GET_LIST],
    )
    .when(&[POSTGRES_BY_NAME, CONFIRM_POSTGRES_SERVICE]),
    Permission::api(
        "postgres private-endpoint get",
        &[&op::POSTGRES_PRIVATE_ENDPOINT_GET],
    )
    .when(&[POSTGRES_BY_NAME, CONFIRM_POSTGRES_SERVICE]),
    Permission::api(
        "postgres private-endpoint create",
        &[&op::POSTGRES_PRIVATE_ENDPOINT_POST],
    )
    .when(&[
        POSTGRES_BY_NAME,
        CONFIRM_POSTGRES_SERVICE,
        Conditional::flag("wait", &[&op::POSTGRES_PRIVATE_ENDPOINT_GET]),
    ]),
    Permission::api(
        "postgres private-endpoint update",
        &[
            &op::POSTGRES_PRIVATE_ENDPOINT_GET,
            &op::POSTGRES_PRIVATE_ENDPOINT_PATCH,
        ],
    )
    .when(&[POSTGRES_BY_NAME, CONFIRM_POSTGRES_SERVICE]),
    Permission::api(
        "postgres private-endpoint delete",
        &[
            &op::POSTGRES_PRIVATE_ENDPOINT_GET,
            &op::POSTGRES_PRIVATE_ENDPOINT_DELETE,
        ],
    )
    .when(&[POSTGRES_BY_NAME, CONFIRM_POSTGRES_SERVICE]),
    Permission::api("postgres data-api get", &[&op::POSTGRES_DATA_API_GET])
        .when(&[POSTGRES_BY_NAME, CONFIRM_POSTGRES_SERVICE]),
    Permission::api("postgres data-api create", &[&op::POSTGRES_DATA_API_POST]).when(&[
        POSTGRES_BY_NAME,
        CONFIRM_POSTGRES_SERVICE,
        Conditional::flag("wait", &[&op::POSTGRES_DATA_API_GET]),
    ]),
    Permission::api("postgres data-api update", &[&op::POSTGRES_DATA_API_PATCH])
        .when(&[POSTGRES_BY_NAME, CONFIRM_POSTGRES_SERVICE]),
    Permission::api(
        "postgres data-api delete",
        &[&op::POSTGRES_DATA_API_GET, &op::POSTGRES_DATA_API_DELETE],
    )
    .when(&[POSTGRES_BY_NAME, CONFIRM_POSTGRES_SERVICE]),
    Permission::api(
        "postgres jwt-provider list",
        &[&op::POSTGRES_JWT_PROVIDER_GET_LIST],
    )
    .when(&[POSTGRES_BY_NAME, CONFIRM_POSTGRES_SERVICE]),
    Permission::api(
        "postgres jwt-provider get",
        &[&op::POSTGRES_JWT_PROVIDER_GET],
    )
    .when(&[POSTGRES_BY_NAME, CONFIRM_POSTGRES_SERVICE]),
    Permission::api(
        "postgres jwt-provider create",
        &[&op::POSTGRES_JWT_PROVIDER_POST],
    )
    .when(&[POSTGRES_BY_NAME, CONFIRM_POSTGRES_SERVICE]),
    Permission::api(
        "postgres jwt-provider update",
        &[&op::POSTGRES_JWT_PROVIDER_PATCH],
    )
    .when(&[POSTGRES_BY_NAME, CONFIRM_POSTGRES_SERVICE]),
    Permission::api(
        "postgres jwt-provider delete",
        &[&op::POSTGRES_JWT_PROVIDER_DELETE],
    )
    .when(&[POSTGRES_BY_NAME, CONFIRM_POSTGRES_SERVICE]),
    // The GET reads the source's access rules unless --ip-allow or
    // --block-public-access is given, fills in a sparse restore response, and
    // is the --wait probe: required rather than listed under each condition.
    Permission::api(
        "postgres restore",
        &[&op::POSTGRES_INSTANCE_RESTORE, &op::POSTGRES_SERVICE_GET],
    )
    .when(&[
        POSTGRES_BY_NAME,
        Conditional::new("Applying access rules", &[&op::POSTGRES_SERVICE_PATCH]),
        CONFIRM_POSTGRES_SERVICE,
    ]),
    Permission::api("postgres restart", &[&op::POSTGRES_SERVICE_PATCH_STATE])
        .when(&[POSTGRES_BY_NAME, CONFIRM_POSTGRES_SERVICE]),
    Permission::api("postgres promote", &[&op::POSTGRES_SERVICE_PATCH_STATE]).when(&[
        POSTGRES_BY_NAME,
        CONFIRM_POSTGRES_SERVICE,
        WAIT_FOR_POSTGRES,
    ]),
    Permission::api("postgres switchover", &[&op::POSTGRES_SERVICE_PATCH_STATE])
        .when(&[POSTGRES_BY_NAME, CONFIRM_POSTGRES_SERVICE]),
    // The GET preserves tags unless --clear-tags is given and is the --wait
    // probe: required rather than listed under each condition.
    Permission::api(
        "postgres update",
        &[&op::POSTGRES_SERVICE_PATCH, &op::POSTGRES_SERVICE_GET],
    )
    .when(&[POSTGRES_BY_NAME, CONFIRM_POSTGRES_SERVICE]),
];

pub use cli::{
    BlockingQueryCommands, CertsCommands, ConfigCommands, DataApiCommands, JwtProviderCommands,
    PostgresBackupCommands, PostgresCommands, PrivateEndpointCommands, PrometheusCommands,
    ReadReplicaCommands, SlowQueryCommands,
};

use crate::cloud::client::{CloudClient, Result as CloudResult};
use crate::cloud::wait::WaitArgs;
use clickhouse_cloud_api::models::PostgresServiceSetStateCommand;
use config::{postgres_config_get, postgres_config_patch, postgres_config_replace};
use data_api::{
    DataApiCreateInput, DataApiUpdateInput, data_api_create, data_api_delete, data_api_get,
    data_api_update,
};
use jwt_provider::{
    JwtProviderCreateInput, JwtProviderUpdateInput, build_jwt_provider_create_request,
    build_jwt_provider_update_request, jwt_provider_create, jwt_provider_delete, jwt_provider_get,
    jwt_provider_list, jwt_provider_update,
};
use lifecycle::{
    PostgresCreateOptions, PostgresUpdateOptions, postgres_certs_get, postgres_create,
    postgres_delete, postgres_get, postgres_list, postgres_reset_password, postgres_state_change,
    postgres_update,
};
use observability::{
    BlockingQueryListInput, SlowQueryDetailInput, SlowQueryListInput, build_postgres_logs_query,
    postgres_backup_list, postgres_blocking_queries_list, postgres_logs, postgres_metrics,
    postgres_prometheus_org, postgres_prometheus_service, postgres_slow_queries_list,
    postgres_slow_query_get,
};
use private_endpoint::{
    PrivateEndpointUpdate, private_endpoint_create, private_endpoint_delete, private_endpoint_get,
    private_endpoint_update,
};
use query::postgres_query;
use topology::{
    PostgresReadReplicaOptions, PostgresRestoreOptions, PostgresRoleCommand,
    postgres_read_replica_create, postgres_restore, postgres_role_change,
};

pub async fn run(client: &CloudClient, command: PostgresCommands, json: bool) -> CloudResult<()> {
    match command {
        PostgresCommands::List { filter } => postgres_list(client, &filter, json).await,
        PostgresCommands::Get { postgres } => {
            postgres_get(client, &postgres.resolve(client).await?, json).await
        }
        PostgresCommands::Query {
            postgres,
            query,
            queries_file,
            database,
        } => {
            postgres_query(
                client,
                &postgres,
                query.as_deref(),
                queries_file.as_deref(),
                database.as_deref(),
                json,
            )
            .await
        }
        PostgresCommands::Logs {
            postgres,
            from_date,
            to_date,
            body_contains,
            severity,
            sort_order,
            limit,
            offset,
        } => {
            let query = build_postgres_logs_query(
                &from_date,
                &to_date,
                body_contains.as_deref(),
                severity,
                sort_order.as_ref(),
                limit,
                offset,
            )?;
            postgres_logs(client, &postgres.resolve(client).await?, &query, json).await
        }
        PostgresCommands::Create {
            name,
            region,
            size,
            provider,
            pg_version,
            ha_type,
            standby_count,
            tag,
            pg_config_file,
            pg_bouncer_config_file,
            ip_allow,
            block_public_access,
            wait,
        } => {
            let opts = PostgresCreateOptions {
                name: &name,
                region: &region,
                size: &size,
                provider: &provider,
                pg_version: pg_version.as_deref(),
                ha_type: ha_type.as_deref(),
                standby_count,
                tags: &tag,
                pg_config_file: pg_config_file.as_deref(),
                pg_bouncer_config_file: pg_bouncer_config_file.as_deref(),
                ip_allow: &ip_allow,
                block_public_access,
            };
            postgres_create(client, opts, wait, json).await
        }
        PostgresCommands::Update {
            postgres,
            name,
            size,
            ha_type,
            standby_count,
            deletion_protection,
            mcp_enabled,
            add_tag,
            remove_tag,
            clear_tags,
            add_ip_allow,
            remove_ip_allow,
            wait,
        } => {
            let opts = PostgresUpdateOptions {
                name: name.as_deref(),
                size: size.as_deref(),
                ha_type: ha_type.as_deref(),
                standby_count,
                deletion_protection,
                mcp_enabled,
                add_tag: &add_tag,
                remove_tag: &remove_tag,
                clear_tags,
                add_ip_allow: &add_ip_allow,
                remove_ip_allow: &remove_ip_allow,
            };
            postgres_update(client, &postgres.resolve(client).await?, opts, wait, json).await
        }
        PostgresCommands::Delete { postgres, wait } => {
            postgres_delete(client, &postgres.resolve(client).await?, wait, json).await
        }
        PostgresCommands::Certs(CertsCommands::Get { postgres, output }) => {
            postgres_certs_get(
                client,
                &postgres.resolve(client).await?,
                output.as_deref(),
                json,
            )
            .await
        }
        PostgresCommands::Config(ConfigCommands::Get { postgres }) => {
            postgres_config_get(client, &postgres.resolve(client).await?, json).await
        }
        PostgresCommands::Config(ConfigCommands::Replace { postgres, file }) => {
            postgres_config_replace(client, &postgres.resolve(client).await?, &file, json).await
        }
        PostgresCommands::Config(ConfigCommands::Patch {
            postgres,
            sets,
            file,
        }) => {
            postgres_config_patch(
                client,
                &postgres.resolve(client).await?,
                &sets,
                file.as_deref(),
                json,
            )
            .await
        }
        PostgresCommands::ResetPassword {
            postgres,
            password,
            generate,
        } => {
            postgres_reset_password(
                client,
                &postgres.resolve(client).await?,
                password.as_deref(),
                generate,
                json,
            )
            .await
        }
        PostgresCommands::ReadReplica(ReadReplicaCommands::Create {
            postgres,
            name,
            tag,
            pg_config_file,
            pg_bouncer_config_file,
            wait,
        }) => {
            let opts = PostgresReadReplicaOptions {
                name: &name,
                tags: &tag,
                pg_config_file: pg_config_file.as_deref(),
                pg_bouncer_config_file: pg_bouncer_config_file.as_deref(),
            };
            let postgres_id = postgres.resolve(client).await?;
            postgres_read_replica_create(client, &postgres_id, opts, wait, json).await
        }
        PostgresCommands::Metrics {
            postgres,
            from_date,
            to_date,
            bucket_size_seconds,
        } => {
            postgres_metrics(
                client,
                &postgres.resolve(client).await?,
                &from_date,
                &to_date,
                bucket_size_seconds,
                json,
            )
            .await
        }
        PostgresCommands::SlowQueries(SlowQueryCommands::List {
            postgres,
            from_date,
            to_date,
            db_name,
            db_user,
            db_operation,
            app,
            sort_by,
            sort_order,
            limit,
            offset,
        }) => {
            let input = SlowQueryListInput {
                from_date: &from_date,
                to_date: &to_date,
                db_name: db_name.as_deref(),
                db_user: db_user.as_deref(),
                db_operation: db_operation.as_deref(),
                app: app.as_deref(),
                sort_by: sort_by.as_deref(),
                sort_order: sort_order.as_deref(),
                limit,
                offset,
            };
            let postgres_id = postgres.resolve(client).await?;
            postgres_slow_queries_list(client, &postgres_id, input, json).await
        }
        PostgresCommands::SlowQueries(SlowQueryCommands::Get {
            postgres,
            query_id,
            db_name,
            db_user,
            db_operation,
            app,
            timestamp,
        }) => {
            let input = SlowQueryDetailInput {
                db_name: &db_name,
                db_user: &db_user,
                db_operation: &db_operation,
                app: app.as_deref(),
                timestamp: timestamp.as_deref(),
            };
            let postgres_id = postgres.resolve(client).await?;
            postgres_slow_query_get(client, &postgres_id, &query_id, input, json).await
        }
        PostgresCommands::BlockingQueries(BlockingQueryCommands::List {
            postgres,
            from_date,
            to_date,
            db_name,
            db_user,
            app,
            limit,
            offset,
        }) => {
            let input = BlockingQueryListInput {
                from_date: &from_date,
                to_date: &to_date,
                db_name: db_name.as_deref(),
                db_user: db_user.as_deref(),
                app: app.as_deref(),
                limit,
                offset,
            };
            let postgres_id = postgres.resolve(client).await?;
            postgres_blocking_queries_list(client, &postgres_id, input, json).await
        }
        PostgresCommands::Prometheus(PrometheusCommands::Service { postgres }) => {
            postgres_prometheus_service(client, &postgres.resolve(client).await?, json).await
        }
        PostgresCommands::Prometheus(PrometheusCommands::Org) => {
            postgres_prometheus_org(client, json).await
        }
        PostgresCommands::Backup(PostgresBackupCommands::List {
            postgres,
            cursor,
            limit,
        }) => {
            let postgres_id = postgres.resolve(client).await?;
            postgres_backup_list(client, &postgres_id, cursor.as_deref(), limit, json).await
        }
        PostgresCommands::PrivateEndpoint(PrivateEndpointCommands::Get { postgres }) => {
            let postgres_id = postgres.resolve(client).await?;
            private_endpoint_get(client, &postgres_id, json).await
        }
        PostgresCommands::PrivateEndpoint(PrivateEndpointCommands::Create {
            postgres,
            supported_region,
            wait,
        }) => {
            let postgres_id = postgres.resolve(client).await?;
            private_endpoint_create(client, &postgres_id, &supported_region, wait, json).await
        }
        PostgresCommands::PrivateEndpoint(PrivateEndpointCommands::Update {
            postgres,
            add_vpc_endpoint,
            remove_vpc_endpoint,
            add_region,
            remove_region,
        }) => {
            let postgres_id = postgres.resolve(client).await?;
            let update = PrivateEndpointUpdate {
                add_vpc_endpoint: &add_vpc_endpoint,
                remove_vpc_endpoint: &remove_vpc_endpoint,
                add_region: &add_region,
                remove_region: &remove_region,
            };
            private_endpoint_update(client, &postgres_id, update, json).await
        }
        PostgresCommands::PrivateEndpoint(PrivateEndpointCommands::Delete { postgres }) => {
            let postgres_id = postgres.resolve(client).await?;
            private_endpoint_delete(client, &postgres_id, json).await
        }
        PostgresCommands::DataApi(DataApiCommands::Get { postgres }) => {
            let postgres_id = postgres.resolve(client).await?;
            data_api_get(client, &postgres_id, json).await
        }
        PostgresCommands::DataApi(DataApiCommands::Create {
            postgres,
            database,
            keys_url,
            issuer,
            audience,
            role_claim,
            wait,
        }) => {
            let postgres_id = postgres.resolve(client).await?;
            let input = DataApiCreateInput {
                database: &database,
                keys_url: &keys_url,
                issuer: &issuer,
                audience: audience.as_deref(),
                role_claim: role_claim.as_deref(),
            };
            data_api_create(client, &postgres_id, &input, wait, json).await
        }
        PostgresCommands::DataApi(DataApiCommands::Update {
            postgres,
            keys_url,
            issuer,
            audience,
            role_claim,
        }) => {
            let postgres_id = postgres.resolve(client).await?;
            let input = DataApiUpdateInput {
                keys_url: keys_url.as_deref(),
                issuer: issuer.as_deref(),
                audience: audience.as_deref(),
                role_claim: role_claim.as_deref(),
            };
            data_api_update(client, &postgres_id, &input, json).await
        }
        PostgresCommands::DataApi(DataApiCommands::Delete { postgres }) => {
            let postgres_id = postgres.resolve(client).await?;
            data_api_delete(client, &postgres_id, json).await
        }
        PostgresCommands::JwtProvider(JwtProviderCommands::List { postgres }) => {
            jwt_provider_list(client, &postgres.resolve(client).await?, json).await
        }
        PostgresCommands::JwtProvider(JwtProviderCommands::Get {
            postgres,
            jwt_provider_id,
        }) => {
            let postgres_id = postgres.resolve(client).await?;
            jwt_provider_get(client, &postgres_id, &jwt_provider_id, json).await
        }
        PostgresCommands::JwtProvider(JwtProviderCommands::Create {
            postgres,
            issuer,
            audience,
            jwks_url,
            subjects,
        }) => {
            let request = build_jwt_provider_create_request(&JwtProviderCreateInput {
                issuer: &issuer,
                audience: &audience,
                jwks_url: &jwks_url,
                subjects: &subjects,
            })?;
            let postgres_id = postgres.resolve(client).await?;
            jwt_provider_create(client, &postgres_id, &request, json).await
        }
        PostgresCommands::JwtProvider(JwtProviderCommands::Update {
            postgres,
            jwt_provider_id,
            audience,
            jwks_url,
            subjects,
            clear_subjects,
        }) => {
            let request = build_jwt_provider_update_request(&JwtProviderUpdateInput {
                audience: audience.as_deref(),
                jwks_url: jwks_url.as_deref(),
                subjects: &subjects,
                clear_subjects,
            })?;
            let postgres_id = postgres.resolve(client).await?;
            jwt_provider_update(client, &postgres_id, &jwt_provider_id, &request, json).await
        }
        PostgresCommands::JwtProvider(JwtProviderCommands::Delete {
            postgres,
            jwt_provider_id,
        }) => {
            let postgres_id = postgres.resolve(client).await?;
            jwt_provider_delete(client, &postgres_id, &jwt_provider_id, json).await
        }
        PostgresCommands::Restore {
            postgres,
            name,
            restore_target,
            tag,
            pg_config_file,
            pg_bouncer_config_file,
            ip_allow,
            block_public_access,
            wait,
        } => {
            let opts = PostgresRestoreOptions {
                name: &name,
                restore_target: &restore_target,
                tags: &tag,
                pg_config_file: pg_config_file.as_deref(),
                pg_bouncer_config_file: pg_bouncer_config_file.as_deref(),
                ip_allow: &ip_allow,
                block_public_access,
            };
            postgres_restore(client, &postgres.resolve(client).await?, opts, wait, json).await
        }
        PostgresCommands::Restart { postgres } => {
            postgres_state_change(
                client,
                &postgres.resolve(client).await?,
                PostgresServiceSetStateCommand::Restart,
                json,
            )
            .await
        }
        PostgresCommands::Promote { postgres, wait } => {
            postgres_role_change(
                client,
                &postgres.resolve(client).await?,
                PostgresRoleCommand::Promote,
                wait,
                json,
            )
            .await
        }
        PostgresCommands::Switchover { postgres } => {
            postgres_role_change(
                client,
                &postgres.resolve(client).await?,
                PostgresRoleCommand::Switchover,
                WaitArgs::default(),
                json,
            )
            .await
        }
    }
}

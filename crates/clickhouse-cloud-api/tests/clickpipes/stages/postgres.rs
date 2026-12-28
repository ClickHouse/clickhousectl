#![allow(dead_code)]

//! Self-hosted PostgreSQL 16 (EC2) ClickPipe stage exercising CDC, snapshot,
//! multi-mapping, and `tlsHost` variants directly through the API.

use std::time::Duration;

use clickhouse_cloud_api::Client;
use clickhouse_cloud_api::models::*;

use crate::support::*;

use super::{
    StageCtx, StageOutcome, b64, create_pipe_and_wait_running, duration_from_env_or, random_token,
    sanitize_for_topic, verify_seed_rows,
};

const POSTGRES_SOURCE_TABLE: &str = "pg_users";
const POSTGRES_SEED_ROW_COUNT: i64 = 3;
const POSTGRES_USER_DATA: &str = include_str!("postgres_user_data.sh.template");

/// Non-routable DNS SAN (RFC 6761 `.test`) baked into the server cert so the
/// `cdc-tls-host` variant can verify TLS against a hostname while dialing the EIP.
const POSTGRES_TLS_HOST_NAME: &str = "clickpipe-postgres-e2e.test";

const POSTGRES_INSTANCE_TYPE: &str = "t3.medium";
const POSTGRES_BOOT_TIMEOUT_SECS: u64 = 600;
const DEFAULT_POSTGRES_CLICKPIPE_READY_TIMEOUT_SECS: u64 = 900;
const DEFAULT_POSTGRES_INGEST_TIMEOUT_SECS: u64 = 600;

struct PostgresVariant {
    label: &'static str,
    /// `(source_table, target_table, spot_id, spot_name)` mappings to verify.
    mappings: &'static [(&'static str, &'static str, i64, &'static str)],
    replication_mode: ClickPipePostgresPipeSettingsReplicationmode,
    /// When `None` in CDC mode, ClickPipes auto-creates the publication.
    publication_name: Option<&'static str>,
    tls_host: Option<&'static str>,
}

/// `cdc_only` is omitted because it skips the initial snapshot and only reads
/// WAL after slot creation, whereas `user_data` seeds rows before pipe creation.
const POSTGRES_VARIANTS: &[PostgresVariant] = &[
    PostgresVariant {
        label: "cdc-auto",
        mappings: &[("pg_users", "postgres_cdc_auto_users", 1, "Ada Lovelace")],
        replication_mode: ClickPipePostgresPipeSettingsReplicationmode::Cdc,
        publication_name: None,
        tls_host: None,
    },
    PostgresVariant {
        label: "cdc-explicit",
        mappings: &[("pg_users", "postgres_cdc_explicit_users", 1, "Ada Lovelace")],
        replication_mode: ClickPipePostgresPipeSettingsReplicationmode::Cdc,
        // Pre-created in user_data; pipe references it by name.
        publication_name: Some("pg_pub_explicit"),
        tls_host: None,
    },
    PostgresVariant {
        label: "snapshot",
        mappings: &[("pg_users", "postgres_snapshot_users", 1, "Ada Lovelace")],
        replication_mode: ClickPipePostgresPipeSettingsReplicationmode::Snapshot,
        publication_name: None,
        tls_host: None,
    },
    PostgresVariant {
        label: "cdc-multi-mapping",
        // Distinct spot rows per source table verify each mapping routes to the right destination.
        mappings: &[
            ("pg_users", "postgres_multi_a_users", 1, "Ada Lovelace"),
            (
                "pg_users_more",
                "postgres_multi_b_users",
                101,
                "Joan Clarke",
            ),
        ],
        replication_mode: ClickPipePostgresPipeSettingsReplicationmode::Cdc,
        publication_name: None,
        tls_host: None,
    },
    PostgresVariant {
        label: "cdc-tls-host",
        // Dial the EIP while verifying TLS against the cert's DNS SAN via `tlsHost`.
        mappings: &[("pg_users", "postgres_tls_host_users", 1, "Ada Lovelace")],
        replication_mode: ClickPipePostgresPipeSettingsReplicationmode::Cdc,
        publication_name: None,
        tls_host: Some(POSTGRES_TLS_HOST_NAME),
    },
];

async fn launch_postgres(
    ec2: &aws_sdk_ec2::Client,
    ctx: &TestContext,
    aws_cleanup: &mut AwsCleanupRegistry,
    user_data_with_ip: impl FnOnce(&str, &RedpandaCerts) -> String,
) -> TestResult<(String, RedpandaCerts)> {
    log_phase("Postgres stage: allocate EIP + generate certs");

    let (eip_address, allocation_id) = allocate_elastic_ip(ec2).await?;
    aws_cleanup.register_ec2_elastic_ip(allocation_id.clone());
    eprintln!("  allocated eip {eip_address}");

    let certs = generate_redpanda_certs_with_dns_sans(
        &eip_address,
        "postgres-unused",
        &[POSTGRES_TLS_HOST_NAME],
    )?;

    log_phase("Postgres stage: launch PostgreSQL EC2");
    let vpc_id = default_vpc_id(ec2).await?;
    let subnet_id = first_subnet_in_vpc(ec2, &vpc_id).await?;
    let ami_id = latest_ubuntu_noble_amd64_ami(ec2).await?;

    let sg_name = format!(
        "clickhousectl-e2e-postgres-{}",
        sanitize_for_topic(&ctx.run_id)
    );
    let sg_id = create_open_security_group(ec2, &vpc_id, &sg_name, &[5432]).await?;
    aws_cleanup.register_ec2_security_group(sg_id.clone());
    eprintln!("  created security group {sg_id}");

    let user_data = user_data_with_ip(&eip_address, &certs);

    let (instance_id, _default_ip) = launch_ec2_instance(
        ec2,
        &ami_id,
        &subnet_id,
        &sg_id,
        POSTGRES_INSTANCE_TYPE,
        &user_data,
        &format!(
            "clickhousectl-e2e-postgres-{}",
            sanitize_for_topic(&ctx.run_id)
        ),
    )
    .await?;
    aws_cleanup.register_ec2_instance(instance_id.clone());

    associate_elastic_ip(ec2, &allocation_id, &instance_id).await?;
    eprintln!("  launched instance {instance_id} and associated eip {eip_address}");

    Ok((eip_address, certs))
}

pub async fn run_postgres_stage(sctx: StageCtx<'_>) -> StageOutcome {
    let StageCtx {
        client,
        ctx,
        ch,
        aws_config: _aws_config,
        s3: _s3,
        iam: _iam,
        ec2,
        aws_region: _aws_region,
        mut cleanup,
        mut aws_cleanup,
    } = sctx;
    let result = run_inner(client, ctx, ch, ec2, &mut cleanup, &mut aws_cleanup).await;
    StageOutcome {
        result,
        cleanup,
        aws_cleanup,
    }
}

async fn run_inner(
    client: &Client,
    ctx: &TestContext,
    ch: &ProvisionedClickHouse,
    ec2: &aws_sdk_ec2::Client,
    cleanup: &mut CleanupRegistry,
    aws_cleanup: &mut AwsCleanupRegistry,
) -> TestResult<()> {
    let clickpipe_ready_timeout = duration_from_env_or(
        "CLICKHOUSE_CLOUD_TEST_TIMEOUT_CLICKPIPE_READY_SECS",
        DEFAULT_POSTGRES_CLICKPIPE_READY_TIMEOUT_SECS,
    )?;
    let ingest_timeout = duration_from_env_or(
        "CLICKHOUSE_CLOUD_TEST_TIMEOUT_INGEST_SECS",
        DEFAULT_POSTGRES_INGEST_TIMEOUT_SECS,
    )?;

    let db_name = format!("e2e_{}", ctx.run_id.replace('-', "_"));
    let clickpipe_user = format!("clickpipe_{}", ctx.run_id.replace('-', "_"));
    let clickpipe_pass = random_token(32);

    let render_ud = |_ip: &str, certs: &RedpandaCerts| -> String {
        POSTGRES_USER_DATA
            .replace("__DB_NAME__", &db_name)
            .replace("__CLICKPIPE_USER__", &clickpipe_user)
            .replace("__CLICKPIPE_PASS__", &clickpipe_pass)
            .replace("__SERVER_CERT_B64__", &b64(&certs.server_cert_pem))
            .replace("__SERVER_KEY_B64__", &b64(&certs.server_key_pem))
            .replace("__CA_PEM_B64__", &b64(&certs.ca_pem))
    };

    let (host_ip, certs) = launch_postgres(ec2, ctx, aws_cleanup, render_ud).await?;

    log_phase("Postgres stage: wait for PostgreSQL to be reachable");
    wait_for_tcp_port(
        &host_ip,
        5432,
        Duration::from_secs(POSTGRES_BOOT_TIMEOUT_SECS),
    )
    .await?;
    // Port 5432 opens before user_data finishes creating the DB, user, tables, and seed rows.
    tokio::time::sleep(Duration::from_secs(30)).await;

    // Register all variant tables up-front so partial failures still drop them on teardown.
    for variant in POSTGRES_VARIANTS {
        for (_, target_table, _, _) in variant.mappings {
            cleanup.register_table(*target_table);
        }
    }

    log_phase("Postgres stage: run all variants in parallel");

    let (out_a, out_b, out_c, out_d, out_e) = tokio::join!(
        run_variant(
            client,
            ctx,
            ch,
            &host_ip,
            &db_name,
            &clickpipe_user,
            &clickpipe_pass,
            &certs.ca_pem,
            &POSTGRES_VARIANTS[0],
            clickpipe_ready_timeout,
            ingest_timeout,
        ),
        run_variant(
            client,
            ctx,
            ch,
            &host_ip,
            &db_name,
            &clickpipe_user,
            &clickpipe_pass,
            &certs.ca_pem,
            &POSTGRES_VARIANTS[1],
            clickpipe_ready_timeout,
            ingest_timeout,
        ),
        run_variant(
            client,
            ctx,
            ch,
            &host_ip,
            &db_name,
            &clickpipe_user,
            &clickpipe_pass,
            &certs.ca_pem,
            &POSTGRES_VARIANTS[2],
            clickpipe_ready_timeout,
            ingest_timeout,
        ),
        run_variant(
            client,
            ctx,
            ch,
            &host_ip,
            &db_name,
            &clickpipe_user,
            &clickpipe_pass,
            &certs.ca_pem,
            &POSTGRES_VARIANTS[3],
            clickpipe_ready_timeout,
            ingest_timeout,
        ),
        run_variant(
            client,
            ctx,
            ch,
            &host_ip,
            &db_name,
            &clickpipe_user,
            &clickpipe_pass,
            &certs.ca_pem,
            &POSTGRES_VARIANTS[4],
            clickpipe_ready_timeout,
            ingest_timeout,
        ),
    );

    let mut variant_failures: Vec<(String, String)> = Vec::new();
    for (variant, (result, sub_cleanup)) in [
        (&POSTGRES_VARIANTS[0], out_a),
        (&POSTGRES_VARIANTS[1], out_b),
        (&POSTGRES_VARIANTS[2], out_c),
        (&POSTGRES_VARIANTS[3], out_d),
        (&POSTGRES_VARIANTS[4], out_e),
    ] {
        cleanup.merge_from(sub_cleanup);
        match result {
            Ok(()) => eprintln!("  PASS [postgres-{}]", variant.label),
            Err(err) => {
                eprintln!("  FAIL [postgres-{}]: {}", variant.label, err);
                variant_failures.push((variant.label.to_string(), err.to_string()));
            }
        }
    }

    if !variant_failures.is_empty() {
        let summary = variant_failures
            .iter()
            .map(|(name, err)| format!("    - {name}: {err}"))
            .collect::<Vec<_>>()
            .join("\n");
        return Err(format!("{} variant failure(s):\n{summary}", variant_failures.len()).into());
    }

    Ok(())
}

#[allow(clippy::too_many_arguments)]
async fn run_variant(
    client: &Client,
    ctx: &TestContext,
    ch: &ProvisionedClickHouse,
    host_ip: &str,
    db_name: &str,
    clickpipe_user: &str,
    clickpipe_pass: &str,
    ca_pem: &str,
    variant: &PostgresVariant,
    clickpipe_ready_timeout: Duration,
    ingest_timeout: Duration,
) -> (TestResult<()>, CleanupRegistry) {
    let mut sub_cleanup = CleanupRegistry::default();
    let result = async {
        let pipe_request = ClickPipePostRequest {
            name: format!("postgres-{}-{}", variant.label, ctx.run_id),
            // Database pipes only accept `database` at the top level; per-mapping `targetTable` sets the table.
            destination: ClickPipeMutateDestination {
                database: "default".to_string(),
                columns: None,
                managed_table: None,
                roles: None,
                table: None,
                table_definition: None,
            },
            source: ClickPipePostSource {
                postgres: Some(ClickPipeMutatePostgresSource {
                    mutual_tls: None,
                    r#type: Some(ClickPipeMutatePostgresSourceType::Postgres),
                    authentication: ClickPipeMutatePostgresSourceAuthentication::Basic,
                    credentials: Some(PLAIN {
                        username: clickpipe_user.to_string(),
                        password: clickpipe_pass.to_string(),
                    }),
                    host: host_ip.to_string(),
                    port: 5432,
                    database: db_name.to_string(),
                    ca_certificate: Some(ca_pem.to_string()),
                    tls_host: variant.tls_host.map(str::to_string),
                    settings: ClickPipePostgresPipeSettings {
                        replication_mode: variant.replication_mode.clone(),
                        publication_name: variant.publication_name.map(str::to_string),
                        allow_nullable_columns: false,
                        delete_on_merge: false,
                        enable_failover_slots: false,
                        initial_load_parallelism: None,
                        pull_batch_size: None,
                        replication_slot_name: None,
                        snapshot_num_rows_per_partition: None,
                        snapshot_number_of_parallel_tables: None,
                        sync_interval_seconds: None,
                        use_json_native_format: None,
                    },
                    table_mappings: variant
                        .mappings
                        .iter()
                        .map(|(src, dst, _, _)| ClickPipePostgresPipeTableMapping {
                            source_schema_name: "public".to_string(),
                            source_table: (*src).to_string(),
                            target_table: (*dst).to_string(),
                            table_engine:
                                ClickPipePostgresPipeTableMappingTableengine::ReplacingMergeTree,
                            excluded_columns: Vec::new(),
                            partition_by_expr: String::new(),
                            partition_key: String::new(),
                            sorting_keys: Vec::new(),
                            use_custom_sorting_key: false,
                        })
                        .collect(),
                    disable_tls: false,
                    iam_role: None,
                    skip_cert_verification: false,
                }),
                ..Default::default()
            },
            field_mappings: None,
            scaling: None,
            settings: None,
            start_paused: None,
        };

        let _ = create_pipe_and_wait_running(
            client,
            ctx,
            ch,
            &mut sub_cleanup,
            &pipe_request,
            clickpipe_ready_timeout,
        )
        .await?;

        for (_, target_table, spot_id, spot_name) in variant.mappings {
            verify_seed_rows(
                ch,
                target_table,
                POSTGRES_SEED_ROW_COUNT,
                *spot_id,
                spot_name,
                ingest_timeout,
                ctx.poll_interval,
            )
            .await?;
        }
        Ok(())
    }
    .await;

    (result, sub_cleanup)
}

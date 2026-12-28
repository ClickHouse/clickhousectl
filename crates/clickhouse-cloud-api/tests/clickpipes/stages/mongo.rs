#![allow(dead_code)]

//! MongoDB ClickPipe stage (EC2 single-node replica set, Basic auth, CDC).
//! Change streams require a replica set, so `user_data` runs `rs.initiate()`.

use std::time::Duration;

use clickhouse_cloud_api::Client;
use clickhouse_cloud_api::models::*;

use crate::support::*;

use super::{
    StageCtx, StageOutcome, b64, create_pipe_and_wait_running, duration_from_env_or, random_token,
    sanitize_for_topic, verify_seed_rows,
};

const MONGO_TARGET_TABLE: &str = "mongo_users";
const MONGO_SOURCE_COLLECTION: &str = "users";
const MONGO_SEED_ROW_COUNT: i64 = 3;
const MONGO_USER_DATA: &str = include_str!("mongo_user_data.sh.template");

const MONGO_INSTANCE_TYPE: &str = "t3.medium";
const MONGO_BOOT_TIMEOUT_SECS: u64 = 600;
const DEFAULT_MONGO_CLICKPIPE_READY_TIMEOUT_SECS: u64 = 900;
const DEFAULT_MONGO_INGEST_TIMEOUT_SECS: u64 = 600;

async fn launch_mongo(
    ec2: &aws_sdk_ec2::Client,
    ctx: &TestContext,
    aws_cleanup: &mut AwsCleanupRegistry,
    user_data_with_ip: impl FnOnce(&str, &RedpandaCerts) -> String,
) -> TestResult<(String, RedpandaCerts)> {
    log_phase("Mongo stage: allocate EIP + generate certs");

    let (eip_address, allocation_id) = allocate_elastic_ip(ec2).await?;
    aws_cleanup.register_ec2_elastic_ip(allocation_id.clone());
    eprintln!("  allocated eip {eip_address}");

    let certs = generate_redpanda_certs(&eip_address, "mongo-unused")?;

    log_phase("Mongo stage: launch MongoDB EC2");
    let vpc_id = default_vpc_id(ec2).await?;
    let subnet_id = first_subnet_in_vpc(ec2, &vpc_id).await?;
    let ami_id = latest_ubuntu_noble_amd64_ami(ec2).await?;

    let sg_name = format!(
        "clickhousectl-e2e-mongo-{}",
        sanitize_for_topic(&ctx.run_id)
    );
    let sg_id = create_open_security_group(ec2, &vpc_id, &sg_name, &[27017]).await?;
    aws_cleanup.register_ec2_security_group(sg_id.clone());
    eprintln!("  created security group {sg_id}");

    let user_data = user_data_with_ip(&eip_address, &certs);

    let (instance_id, _default_ip) = launch_ec2_instance(
        ec2,
        &ami_id,
        &subnet_id,
        &sg_id,
        MONGO_INSTANCE_TYPE,
        &user_data,
        &format!(
            "clickhousectl-e2e-mongo-{}",
            sanitize_for_topic(&ctx.run_id)
        ),
    )
    .await?;
    aws_cleanup.register_ec2_instance(instance_id.clone());

    associate_elastic_ip(ec2, &allocation_id, &instance_id).await?;
    eprintln!("  launched instance {instance_id} and associated eip {eip_address}");

    Ok((eip_address, certs))
}

pub async fn run_mongo_stage(sctx: StageCtx<'_>) -> StageOutcome {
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
        DEFAULT_MONGO_CLICKPIPE_READY_TIMEOUT_SECS,
    )?;
    let ingest_timeout = duration_from_env_or(
        "CLICKHOUSE_CLOUD_TEST_TIMEOUT_INGEST_SECS",
        DEFAULT_MONGO_INGEST_TIMEOUT_SECS,
    )?;

    let db_name = format!("e2e_{}", ctx.run_id.replace('-', "_"));
    let admin_user = format!("admin_{}", ctx.run_id.replace('-', "_"));
    let admin_pass = random_token(32);
    let clickpipe_user = format!("clickpipe_{}", ctx.run_id.replace('-', "_"));
    let clickpipe_pass = random_token(32);

    let render_ud = |ip: &str, certs: &RedpandaCerts| -> String {
        MONGO_USER_DATA
            .replace("__EIP_HOST__", ip)
            .replace("__DB_NAME__", &db_name)
            .replace("__ADMIN_USER__", &admin_user)
            .replace("__ADMIN_PASS__", &admin_pass)
            .replace("__CLICKPIPE_USER__", &clickpipe_user)
            .replace("__CLICKPIPE_PASS__", &clickpipe_pass)
            .replace("__SERVER_CERT_B64__", &b64(&certs.server_cert_pem))
            .replace("__SERVER_KEY_B64__", &b64(&certs.server_key_pem))
            .replace("__CA_PEM_B64__", &b64(&certs.ca_pem))
    };

    let (host_ip, certs) = launch_mongo(ec2, ctx, aws_cleanup, render_ud).await?;

    log_phase("Mongo stage: wait for MongoDB to be reachable");
    // mongod restarts mid-bootstrap to enable auth; require 12 consecutive probes
    // (~60s) so we don't race the restart or post-restart user/seed setup.
    wait_for_stable_tcp_port(
        &host_ip,
        27017,
        12,
        Duration::from_secs(MONGO_BOOT_TIMEOUT_SECS),
    )
    .await?;

    log_phase("Mongo stage: create ClickPipe");

    cleanup.register_table(MONGO_TARGET_TABLE);

    let pipe_name = format!("mongo-{}", ctx.run_id);
    let mongo_uri = format!("mongodb://{host_ip}:27017");

    let pipe_request = ClickPipePostRequest {
        name: pipe_name,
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
            mongodb: Some(ClickPipeMutateMongoDBSource {
                authentication: None,
                iam_role: None,
                r#type: None,
                uri: mongo_uri,
                credentials: Some(PLAIN {
                    username: clickpipe_user.clone(),
                    password: clickpipe_pass.clone(),
                }),
                ca_certificate: Some(certs.ca_pem.clone()),
                read_preference: ClickPipeMutateMongoDBSourceReadpreference::Primary,
                settings: ClickPipeMongoDBPipeSettings {
                    replication_mode: ClickPipeMongoDBPipeSettingsReplicationmode::Cdc,
                    initial_load_parallelism: None,
                    delete_on_merge: None,
                    pull_batch_size: None,
                    snapshot_num_rows_per_partition: None,
                    snapshot_number_of_parallel_tables: None,
                    sync_interval_seconds: None,
                    use_json_native_format: None,
                },
                table_mappings: vec![ClickPipeMongoDBPipeTableMapping {
                    source_database_name: db_name.clone(),
                    source_collection: MONGO_SOURCE_COLLECTION.to_string(),
                    target_table: MONGO_TARGET_TABLE.to_string(),
                    table_engine: None,
                    structured_ingestion: None,
                    mongo_config: None,
                }],
                disable_tls: None,
                skip_cert_verification: None,
                tls_host: None,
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
        cleanup,
        &pipe_request,
        clickpipe_ready_timeout,
    )
    .await?;

    // ClickPipes maps Mongo docs into `_id` + a JSON column rather than `id/name/email`,
    // so verify row count instead of calling `verify_seed_rows`.
    poll_until(
        "seeded row count in ClickHouse",
        ingest_timeout,
        ctx.poll_interval,
        || {
            let query = ch.query.clone();
            async move {
                match query.count_rows(MONGO_TARGET_TABLE).await {
                    Ok(count) if count >= MONGO_SEED_ROW_COUNT => Ok(Some(count)),
                    Ok(_) => Ok(None),
                    Err(e) => Err(e),
                }
            }
        },
    )
    .await?;
    Ok(())
}

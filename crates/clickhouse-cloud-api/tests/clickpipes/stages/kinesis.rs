#![allow(dead_code)]

use std::time::Duration;

use clickhouse_cloud_api::Client;
use clickhouse_cloud_api::models::*;

use crate::support::*;

use super::{
    StageCtx, StageOutcome, create_pipe_and_wait_running, duration_from_env_or,
    managed_destination_users,
};

const KINESIS_TARGET_TABLE: &str = "kinesis_users";
const KINESIS_SEED_ROW_COUNT: i64 = 3;
const KINESIS_SEED_RECORDS: &[(&str, &str)] = &[
    (
        "1",
        "{\"id\": 1, \"name\": \"Ada Lovelace\", \"email\": \"ada@example.com\"}",
    ),
    (
        "2",
        "{\"id\": 2, \"name\": \"Grace Hopper\", \"email\": \"grace@example.com\"}",
    ),
    (
        "3",
        "{\"id\": 3, \"name\": \"Margaret Hamilton\", \"email\": \"margaret@example.com\"}",
    ),
];

const DEFAULT_CLICKPIPE_READY_TIMEOUT_SECS: u64 = 600;
const DEFAULT_INGEST_TIMEOUT_SECS: u64 = 300;

pub async fn run_kinesis_stage(sctx: StageCtx<'_>) -> StageOutcome {
    let StageCtx {
        client,
        ctx,
        ch,
        aws_config,
        s3: _s3,
        iam,
        ec2: _ec2,
        aws_region,
        mut cleanup,
        mut aws_cleanup,
    } = sctx;

    let result = run_inner(
        client,
        ctx,
        ch,
        aws_config,
        iam,
        aws_region,
        &mut cleanup,
        &mut aws_cleanup,
    )
    .await;

    StageOutcome {
        result,
        cleanup,
        aws_cleanup,
    }
}

#[allow(clippy::too_many_arguments)]
async fn run_inner(
    client: &Client,
    ctx: &TestContext,
    ch: &ProvisionedClickHouse,
    aws_config: &aws_config::SdkConfig,
    iam: &aws_sdk_iam::Client,
    aws_region: &str,
    cleanup: &mut CleanupRegistry,
    aws_cleanup: &mut AwsCleanupRegistry,
) -> TestResult<()> {
    let clickpipe_ready_timeout = duration_from_env_or(
        "CLICKHOUSE_CLOUD_TEST_TIMEOUT_CLICKPIPE_READY_SECS",
        DEFAULT_CLICKPIPE_READY_TIMEOUT_SECS,
    )?;
    let ingest_timeout = duration_from_env_or(
        "CLICKHOUSE_CLOUD_TEST_TIMEOUT_INGEST_SECS",
        DEFAULT_INGEST_TIMEOUT_SECS,
    )?;

    log_phase("Kinesis stage: provision AWS stream + role");

    let stream_name = ctx.aws_kinesis_stream_name();
    let role_name = ctx.aws_kinesis_iam_role_name();
    let aws_tags = vec![
        ("managed_by".to_string(), "clickhousectl_e2e".to_string()),
        ("run_id".to_string(), ctx.run_id.clone()),
        ("suite".to_string(), "clickpipe_kinesis".to_string()),
    ];

    let kinesis_config = aws_sdk_kinesis::config::Builder::from(aws_config)
        .region(aws_sdk_kinesis::config::Region::new(aws_region.to_string()))
        .build();
    let kinesis = aws_sdk_kinesis::Client::from_conf(kinesis_config);

    // Register before creation so a stream stuck before ACTIVE is still cleaned up.
    aws_cleanup.register_kinesis_stream(aws_region.to_string(), stream_name.clone());
    let stream_arn = create_kinesis_stream(&kinesis, &stream_name, &aws_tags).await?;
    eprintln!("  created kinesis stream {stream_name}");

    // Seed before pipe creation so TRIM_HORIZON consumes all records.
    for (partition_key, body) in KINESIS_SEED_RECORDS {
        put_kinesis_record(&kinesis, &stream_name, partition_key, body.as_bytes()).await?;
    }
    eprintln!("  seeded {} kinesis records", KINESIS_SEED_RECORDS.len());

    // Brief pause after PutRecord before starting the consumer's initial shard poll.
    tokio::time::sleep(Duration::from_secs(3)).await;

    let read_policy = serde_json::json!({
        "Version": "2012-10-17",
        "Statement": [
            {
                "Sid": "ReadStream",
                "Effect": "Allow",
                "Action": [
                    "kinesis:GetRecords",
                    "kinesis:GetShardIterator",
                    "kinesis:DescribeStream",
                    "kinesis:DescribeStreamSummary",
                    "kinesis:ListShards",
                    "kinesis:SubscribeToShard",
                ],
                "Resource": stream_arn,
            },
            {
                "Sid": "ListStreams",
                "Effect": "Allow",
                "Action": ["kinesis:ListStreams"],
                "Resource": "*",
            }
        ]
    })
    .to_string();

    let role_arn =
        create_clickpipes_iam_role(iam, &role_name, &ch.iam_role, &read_policy, &aws_tags).await?;
    aws_cleanup.register_iam_role(role_name.clone());
    eprintln!("  created iam role {role_name}");

    // IAM roles are eventually consistent (~10s); wait so ClickPipes' first
    // AssumeRole doesn't hit a transient AccessDenied.
    tokio::time::sleep(Duration::from_secs(10)).await;

    log_phase("Kinesis stage: create ClickPipe");

    cleanup.register_table(KINESIS_TARGET_TABLE);

    let pipe_name = format!("kinesis-{}", ctx.run_id);
    let pipe_request = ClickPipePostRequest {
        name: pipe_name,
        source: ClickPipePostSource {
            kinesis: Some(ClickPipePostKinesisSource {
                authentication: ClickPipePostKinesisSourceAuthentication::IAM_ROLE,
                iam_role: Some(role_arn),
                format: ClickPipePostKinesisSourceFormat::JSONEachRow,
                region: aws_region.to_string(),
                stream_name: stream_name.clone(),
                iterator_type: ClickPipePostKinesisSourceIteratortype::TRIM_HORIZON,
                access_key: None,
                schema_registry: None,
                timestamp: None,
                use_enhanced_fan_out: None,
                protobuf_schema: None,
            }),
            ..Default::default()
        },
        destination: managed_destination_users(KINESIS_TARGET_TABLE),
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

    log_phase("Kinesis stage: verify rows in ClickHouse");
    super::verify_seed_rows(
        ch,
        KINESIS_TARGET_TABLE,
        KINESIS_SEED_ROW_COUNT,
        1,
        "Ada Lovelace",
        ingest_timeout,
        ctx.poll_interval,
    )
    .await
}

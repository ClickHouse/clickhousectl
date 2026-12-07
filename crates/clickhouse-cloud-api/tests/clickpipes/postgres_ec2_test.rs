//! Self-hosted Postgres-on-EC2 ClickPipe E2E against the API directly.
//! Distinct from `crates/clickhousectl/tests/live_clickpipe_postgres_cdc_test.rs`,
//! which tests the CLI path against ClickHouse Cloud-managed Postgres.

#[path = "../common/mod.rs"]
mod common;
mod driver;
mod stages;
mod support;

use driver::*;
use stages::*;
use support::*;

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "requires live ClickHouse Cloud + AWS credentials and provisions real resources"]
async fn cloud_clickpipe_postgres_ec2() -> TestResult<()> {
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    let mut harness = E2eHarness::provision("cloud_clickpipe_postgres_ec2").await?;

    let outcome = run_postgres_stage(harness.make_stage_ctx()).await;
    let mut failures = Vec::new();
    harness.collect("postgres-ec2", outcome, &mut failures);

    harness.teardown(check_failures(failures)).await
}

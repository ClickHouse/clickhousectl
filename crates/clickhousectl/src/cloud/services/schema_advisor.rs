use super::cli::{
    SchemaAdvisorBenchmarkTarget, SchemaAdvisorPromotionCandidate,
    SchemaAdvisorPromotionVerification,
};
use crate::cloud::client::{CloudClient, CloudError, Result as CloudResult};
use crate::cloud::output::{ABSENT, NextStep, json_with_next, or_absent, print_human};
use crate::cloud::shared::{format_rfc3339, resolve_org_id};
use crate::cloud::wait::{Completion, Subject, WaitArgs};
use clickhouse_cloud_api::models::{
    SchemaAdvisorBenchmarkListItem, SchemaAdvisorBenchmarkResponse,
    SchemaAdvisorBenchmarkStatusPatchRequest, SchemaAdvisorBenchmarkStatusPatchRequestCommand,
    SchemaAdvisorFinalization, SchemaAdvisorFinalizationStatusPatchRequest,
    SchemaAdvisorFinalizationStatusPatchRequestCommand, SchemaAdvisorGeneratePlanRequest,
    SchemaAdvisorGetPlanResponse, SchemaAdvisorPlanListItem, SchemaAdvisorPlanStatusPatchRequest,
    SchemaAdvisorPlanStatusPatchRequestCommand, SchemaAdvisorPromotionStatusPatchRequest,
    SchemaAdvisorPromotionStatusPatchRequestCommand, SchemaAdvisorStartBenchmarkBody,
    SchemaAdvisorStartBenchmarkResult, SchemaAdvisorStartPlanGenerationResult,
    SchemaAdvisorStartPromotionBody, SchemaAdvisorTableRecommendationResponse,
    SchemaAdvisorTableRecommendationStatusPatchRequest,
    SchemaAdvisorTableRecommendationStatusPatchRequestCommand,
};
use tabled::{Table, Tabled, settings::Style};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum PlanStatusAction {
    Approve,
    Dismiss,
}

impl PlanStatusAction {
    fn command(self) -> SchemaAdvisorPlanStatusPatchRequestCommand {
        match self {
            Self::Approve => SchemaAdvisorPlanStatusPatchRequestCommand::Approve,
            Self::Dismiss => SchemaAdvisorPlanStatusPatchRequestCommand::Dismiss,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum FinalizationAction {
    Apply,
    Materialize,
    Cleanup,
}

impl FinalizationAction {
    fn command(self) -> SchemaAdvisorFinalizationStatusPatchRequestCommand {
        match self {
            Self::Apply => SchemaAdvisorFinalizationStatusPatchRequestCommand::Apply,
            Self::Materialize => SchemaAdvisorFinalizationStatusPatchRequestCommand::Materialize,
            Self::Cleanup => SchemaAdvisorFinalizationStatusPatchRequestCommand::Cleanup,
        }
    }
}

fn build_recommendation_dismiss_request() -> SchemaAdvisorTableRecommendationStatusPatchRequest {
    SchemaAdvisorTableRecommendationStatusPatchRequest {
        command: Some(SchemaAdvisorTableRecommendationStatusPatchRequestCommand::Dismiss),
    }
}

fn build_generate_plan_request(
    table: String,
    prompt: String,
    database: Option<String>,
) -> SchemaAdvisorGeneratePlanRequest {
    SchemaAdvisorGeneratePlanRequest {
        database,
        prompt,
        table,
    }
}

fn build_plan_status_request(action: PlanStatusAction) -> SchemaAdvisorPlanStatusPatchRequest {
    SchemaAdvisorPlanStatusPatchRequest {
        command: Some(action.command()),
    }
}

fn build_start_benchmark_request(
    target: SchemaAdvisorBenchmarkTarget,
) -> SchemaAdvisorStartBenchmarkBody {
    SchemaAdvisorStartBenchmarkBody {
        target: target.as_str().to_string(),
    }
}

fn build_benchmark_cancel_request() -> SchemaAdvisorBenchmarkStatusPatchRequest {
    SchemaAdvisorBenchmarkStatusPatchRequest {
        command: Some(SchemaAdvisorBenchmarkStatusPatchRequestCommand::Cancel),
    }
}

fn build_start_promotion_request(
    candidate: Option<SchemaAdvisorPromotionCandidate>,
    verification: Option<SchemaAdvisorPromotionVerification>,
) -> SchemaAdvisorStartPromotionBody {
    SchemaAdvisorStartPromotionBody {
        candidate: candidate.map(|mode| mode.as_str().to_string()),
        verification: verification.map(|mode| mode.as_str().to_string()),
    }
}

fn build_promotion_cancel_request() -> SchemaAdvisorPromotionStatusPatchRequest {
    SchemaAdvisorPromotionStatusPatchRequest {
        command: Some(SchemaAdvisorPromotionStatusPatchRequestCommand::Cancel),
    }
}

fn build_finalization_status_request(
    action: FinalizationAction,
    expected_sql: String,
) -> SchemaAdvisorFinalizationStatusPatchRequest {
    SchemaAdvisorFinalizationStatusPatchRequest {
        command: Some(action.command()),
        expected_sql: Some(expected_sql),
    }
}

fn plan_generation_next(org_id: &str, service_id: &str, plan_id: &str) -> NextStep {
    NextStep::poll(
        &[
            "clickhouse",
            "schema-advisor",
            "plan",
            "get",
            "--clickhouse",
            service_id,
            "--plan-id",
            plan_id,
        ],
        org_id,
        "status",
    )
    .until(&["ready", "plan_waiting_for_approval"])
    .fail_on(&["plan_failed", "cancelled", "dismissed"])
    .every(10)
}

fn benchmark_start_next(
    org_id: &str,
    service_id: &str,
    plan_id: &str,
    benchmark_id: &str,
) -> NextStep {
    NextStep::poll(
        &[
            "clickhouse",
            "schema-advisor",
            "benchmark",
            "get",
            "--clickhouse",
            service_id,
            "--plan-id",
            plan_id,
            "--benchmark-id",
            benchmark_id,
        ],
        org_id,
        "status",
    )
    .until(&["completed"])
    .fail_on(&["failed", "cancelled"])
    .every(15)
}

fn promotion_start_next(org_id: &str, service_id: &str, plan_id: &str) -> NextStep {
    NextStep::poll(
        &[
            "clickhouse",
            "schema-advisor",
            "promotion",
            "get",
            "--clickhouse",
            service_id,
            "--plan-id",
            plan_id,
        ],
        org_id,
        "status",
    )
    .until(&["completed"])
    .fail_on(&["failed", "cancelled"])
    .every(15)
}

#[derive(serde::Serialize)]
#[serde(untagged)]
enum PlanGenerationOutput {
    Accepted(SchemaAdvisorStartPlanGenerationResult),
    Completed(Box<SchemaAdvisorGetPlanResponse>),
}

#[derive(serde::Serialize)]
#[serde(untagged)]
enum BenchmarkStartOutput {
    Accepted(SchemaAdvisorStartBenchmarkResult),
    Completed(Box<SchemaAdvisorBenchmarkResponse>),
}

fn print_value<T: serde::Serialize>(value: &T, json: bool) -> CloudResult<()> {
    if json {
        println!("{}", serde_json::to_string_pretty(value)?);
    } else {
        print_human(value)?;
    }
    Ok(())
}

fn format_plan_error(error_code: Option<String>, error_message: Option<String>) -> String {
    match (error_code, error_message) {
        (Some(code), Some(message)) => format!("{code}: {message}"),
        (Some(code), None) => code,
        (None, Some(message)) => message,
        (None, None) => ABSENT.to_string(),
    }
}

fn format_recommendations_table(
    recommendations: Vec<SchemaAdvisorTableRecommendationResponse>,
) -> String {
    #[derive(Tabled)]
    struct Row {
        #[tabled(rename = "ID")]
        id: String,
        #[tabled(rename = "Table")]
        table: String,
        #[tabled(rename = "Severity")]
        severity: String,
        #[tabled(rename = "Kind")]
        kind: String,
        #[tabled(rename = "Status")]
        status: String,
        #[tabled(rename = "Created")]
        created: String,
    }
    let rows: Vec<Row> = recommendations
        .into_iter()
        .map(|recommendation| Row {
            id: or_absent(recommendation.id),
            table: or_absent(recommendation.table_name),
            severity: or_absent(recommendation.severity),
            kind: or_absent(recommendation.kind),
            status: or_absent(recommendation.status),
            created: or_absent(recommendation.created_at.map(format_rfc3339)),
        })
        .collect();
    Table::new(rows).with(Style::markdown()).to_string()
}

fn format_plans_table(plans: Vec<SchemaAdvisorPlanListItem>) -> String {
    #[derive(Tabled)]
    struct Row {
        #[tabled(rename = "Plan ID")]
        plan_id: String,
        #[tabled(rename = "Status")]
        status: String,
        #[tabled(rename = "Created")]
        created: String,
        #[tabled(rename = "Error")]
        error: String,
    }
    let rows: Vec<Row> = plans
        .into_iter()
        .map(|plan| Row {
            plan_id: or_absent(plan.plan_id),
            status: or_absent(plan.status),
            created: or_absent(plan.created_at.map(format_rfc3339)),
            error: format_plan_error(plan.error_code, plan.error_message),
        })
        .collect();
    Table::new(rows).with(Style::markdown()).to_string()
}

fn format_benchmarks_table(benchmarks: Vec<SchemaAdvisorBenchmarkListItem>) -> String {
    #[derive(Tabled)]
    struct Row {
        #[tabled(rename = "Benchmark ID")]
        benchmark_id: String,
        #[tabled(rename = "Status")]
        status: String,
        #[tabled(rename = "Started")]
        started: String,
        #[tabled(rename = "Completed")]
        completed: String,
        #[tabled(rename = "Error")]
        error: String,
    }
    let rows: Vec<Row> = benchmarks
        .into_iter()
        .map(|benchmark| Row {
            benchmark_id: or_absent(benchmark.benchmark_id),
            status: or_absent(benchmark.status),
            started: or_absent(benchmark.started_at.map(format_rfc3339)),
            completed: or_absent(benchmark.completed_at.map(format_rfc3339)),
            error: or_absent(benchmark.error_message),
        })
        .collect();
    Table::new(rows).with(Style::markdown()).to_string()
}

async fn settle_plan_generation(
    client: &CloudClient,
    org_id: &str,
    service_id: &str,
    accepted: SchemaAdvisorStartPlanGenerationResult,
    operation: &'static str,
    wait: WaitArgs,
    json: bool,
) -> CloudResult<()> {
    let waiter = wait.waiter(json);
    let Some(plan_id) = accepted.plan_id.map(|id| id.to_string()) else {
        if json {
            println!("{}", serde_json::to_string_pretty(&accepted)?);
        } else {
            println!("Plan generation started (planId: {ABSENT})");
        }
        if waiter.requested() {
            return Err(CloudError::new(
                "plan generation started, but the API response omitted its plan ID, so --wait \
                 cannot follow it; find it with `clickhousectl cloud clickhouse schema-advisor \
                 plan list`",
            ));
        }
        return Ok(());
    };
    let completion = Completion::new(
        Subject::new(
            "schema-advisor plan",
            &plan_id,
            operation,
            format!("generation of Schema Advisor plan {plan_id}"),
        ),
        plan_generation_next(org_id, service_id, &plan_id),
        || client.get_schema_advisor_plan(org_id, service_id, &plan_id),
    );
    waiter
        .settle_with(
            PlanGenerationOutput::Accepted(accepted),
            completion,
            |output, polled| *output = PlanGenerationOutput::Completed(Box::new(polled)),
        )
        .await
        .print(|output, next| {
            if json {
                println!("{}", json_with_next(&output, next)?);
            } else {
                match &output {
                    PlanGenerationOutput::Accepted(accepted) => {
                        println!(
                            "Plan generation started (planId: {})",
                            or_absent(accepted.plan_id.as_ref())
                        );
                    }
                    PlanGenerationOutput::Completed(plan) => print_human(plan)?,
                }
            }
            Ok(())
        })
}

// Recommendations

pub(super) async fn recommendation_list(
    client: &CloudClient,
    service_id: &str,
    table_name: Option<&str>,
    json: bool,
) -> CloudResult<()> {
    let org_id = resolve_org_id(client).await?;
    let recommendations = client
        .list_schema_advisor_table_recommendations(&org_id, service_id, table_name)
        .await?;

    if json {
        println!("{}", serde_json::to_string_pretty(&recommendations)?);
        return Ok(());
    }
    if recommendations.is_empty() {
        println!("No Schema Advisor recommendations found");
        return Ok(());
    }
    println!("{}", format_recommendations_table(recommendations));
    Ok(())
}

pub(super) async fn recommendation_get(
    client: &CloudClient,
    service_id: &str,
    recommendation_id: &str,
    json: bool,
) -> CloudResult<()> {
    let org_id = resolve_org_id(client).await?;
    let recommendation = client
        .get_schema_advisor_table_recommendation(&org_id, service_id, recommendation_id)
        .await?;
    print_value(&recommendation, json)
}

pub(super) async fn recommendation_dismiss(
    client: &CloudClient,
    service_id: &str,
    recommendation_id: &str,
    json: bool,
) -> CloudResult<()> {
    let request = build_recommendation_dismiss_request();
    let org_id = resolve_org_id(client).await?;
    let recommendation = client
        .update_schema_advisor_table_recommendation_status(
            &org_id,
            service_id,
            recommendation_id,
            &request,
        )
        .await?;
    print_value(&recommendation, json)
}

pub(super) async fn recommendation_generate_plan(
    client: &CloudClient,
    service_id: &str,
    recommendation_id: &str,
    wait: WaitArgs,
    json: bool,
) -> CloudResult<()> {
    let org_id = resolve_org_id(client).await?;
    let accepted = client
        .generate_schema_advisor_plan_from_recommendation(&org_id, service_id, recommendation_id)
        .await?;
    settle_plan_generation(
        client,
        &org_id,
        service_id,
        accepted,
        "generate-plan",
        wait,
        json,
    )
    .await
}

// Plans

pub(super) async fn plan_list(
    client: &CloudClient,
    service_id: &str,
    json: bool,
) -> CloudResult<()> {
    let org_id = resolve_org_id(client).await?;
    let plans = client
        .list_schema_advisor_plans(&org_id, service_id)
        .await?;

    if json {
        println!("{}", serde_json::to_string_pretty(&plans)?);
        return Ok(());
    }
    if plans.is_empty() {
        println!("No Schema Advisor plans found");
        return Ok(());
    }
    println!("{}", format_plans_table(plans));
    Ok(())
}

pub(super) async fn plan_get(
    client: &CloudClient,
    service_id: &str,
    plan_id: &str,
    json: bool,
) -> CloudResult<()> {
    let org_id = resolve_org_id(client).await?;
    let plan = client
        .get_schema_advisor_plan(&org_id, service_id, plan_id)
        .await?;
    print_value(&plan, json)
}

pub(super) async fn plan_generate(
    client: &CloudClient,
    service_id: &str,
    table: String,
    prompt: String,
    database: Option<String>,
    wait: WaitArgs,
    json: bool,
) -> CloudResult<()> {
    let request = build_generate_plan_request(table, prompt, database);
    let org_id = resolve_org_id(client).await?;
    let accepted = client
        .generate_schema_advisor_plan(&org_id, service_id, &request)
        .await?;
    settle_plan_generation(
        client, &org_id, service_id, accepted, "generate", wait, json,
    )
    .await
}

pub(super) async fn plan_update_status(
    client: &CloudClient,
    service_id: &str,
    plan_id: &str,
    action: PlanStatusAction,
    json: bool,
) -> CloudResult<()> {
    let request = build_plan_status_request(action);
    let org_id = resolve_org_id(client).await?;
    let plan = client
        .update_schema_advisor_plan_status(&org_id, service_id, plan_id, &request)
        .await?;
    print_value(&plan, json)
}

// Benchmarks

pub(super) async fn benchmark_list(
    client: &CloudClient,
    service_id: &str,
    plan_id: &str,
    json: bool,
) -> CloudResult<()> {
    let org_id = resolve_org_id(client).await?;
    let benchmarks = client
        .list_schema_advisor_benchmarks(&org_id, service_id, plan_id)
        .await?;

    if json {
        println!("{}", serde_json::to_string_pretty(&benchmarks)?);
        return Ok(());
    }
    if benchmarks.is_empty() {
        println!("No Schema Advisor benchmarks found");
        return Ok(());
    }
    println!("{}", format_benchmarks_table(benchmarks));
    Ok(())
}

pub(super) async fn benchmark_get(
    client: &CloudClient,
    service_id: &str,
    plan_id: &str,
    benchmark_id: &str,
    json: bool,
) -> CloudResult<()> {
    let org_id = resolve_org_id(client).await?;
    let benchmark = client
        .get_schema_advisor_benchmark(&org_id, service_id, plan_id, benchmark_id)
        .await?;
    print_value(&benchmark, json)
}

pub(super) async fn benchmark_start(
    client: &CloudClient,
    service_id: &str,
    plan_id: &str,
    target: SchemaAdvisorBenchmarkTarget,
    wait: WaitArgs,
    json: bool,
) -> CloudResult<()> {
    let waiter = wait.waiter(json);
    let request = build_start_benchmark_request(target);
    let org_id = resolve_org_id(client).await?;
    let accepted = client
        .start_schema_advisor_benchmark(&org_id, service_id, plan_id, &request)
        .await?;
    let Some(benchmark_id) = accepted.benchmark_id.map(|id| id.to_string()) else {
        if json {
            println!("{}", serde_json::to_string_pretty(&accepted)?);
        } else {
            println!("Benchmark started (benchmarkId: {ABSENT})");
        }
        if waiter.requested() {
            return Err(CloudError::new(
                "benchmark started, but the API response omitted its benchmark ID, so --wait \
                 cannot follow it; find it with `clickhousectl cloud clickhouse schema-advisor \
                 benchmark list`",
            ));
        }
        return Ok(());
    };
    let completion = Completion::new(
        Subject::new(
            "schema-advisor benchmark",
            &benchmark_id,
            "start",
            format!("Schema Advisor benchmark {benchmark_id} on plan {plan_id}"),
        ),
        benchmark_start_next(&org_id, service_id, plan_id, &benchmark_id),
        || client.get_schema_advisor_benchmark(&org_id, service_id, plan_id, &benchmark_id),
    );
    waiter
        .settle_with(
            BenchmarkStartOutput::Accepted(accepted),
            completion,
            |output, polled| *output = BenchmarkStartOutput::Completed(Box::new(polled)),
        )
        .await
        .print(|output, next| {
            if json {
                println!("{}", json_with_next(&output, next)?);
            } else {
                match &output {
                    BenchmarkStartOutput::Accepted(accepted) => {
                        println!(
                            "Benchmark started (benchmarkId: {})",
                            or_absent(accepted.benchmark_id.as_ref())
                        );
                    }
                    BenchmarkStartOutput::Completed(benchmark) => print_human(benchmark)?,
                }
            }
            Ok(())
        })
}

pub(super) async fn benchmark_cancel(
    client: &CloudClient,
    service_id: &str,
    plan_id: &str,
    benchmark_id: &str,
    json: bool,
) -> CloudResult<()> {
    let request = build_benchmark_cancel_request();
    let org_id = resolve_org_id(client).await?;
    let benchmark = client
        .update_schema_advisor_benchmark_status(
            &org_id,
            service_id,
            plan_id,
            benchmark_id,
            &request,
        )
        .await?;
    print_value(&benchmark, json)
}

// Promotions

pub(super) async fn promotion_get(
    client: &CloudClient,
    service_id: &str,
    plan_id: &str,
    json: bool,
) -> CloudResult<()> {
    let org_id = resolve_org_id(client).await?;
    let promotion = client
        .get_schema_advisor_promotion(&org_id, service_id, plan_id)
        .await?;
    print_value(&promotion, json)
}

pub(super) async fn promotion_start(
    client: &CloudClient,
    service_id: &str,
    plan_id: &str,
    candidate: Option<SchemaAdvisorPromotionCandidate>,
    verification: Option<SchemaAdvisorPromotionVerification>,
    wait: WaitArgs,
    json: bool,
) -> CloudResult<()> {
    let waiter = wait.waiter(json);
    let request = build_start_promotion_request(candidate, verification);
    let org_id = resolve_org_id(client).await?;
    let promotion = client
        .start_schema_advisor_promotion(&org_id, service_id, plan_id, &request)
        .await?;
    let completion = Completion::new(
        Subject::new(
            "schema-advisor promotion",
            plan_id,
            "start",
            format!("Schema Advisor promotion for plan {plan_id}"),
        ),
        promotion_start_next(&org_id, service_id, plan_id),
        || client.get_schema_advisor_promotion(&org_id, service_id, plan_id),
    );
    waiter
        .settle(promotion, completion)
        .await
        .print(|promotion, next| {
            if json {
                println!("{}", json_with_next(&promotion, next)?);
            } else {
                print_human(&promotion)?;
            }
            Ok(())
        })
}

pub(super) async fn promotion_cancel(
    client: &CloudClient,
    service_id: &str,
    plan_id: &str,
    json: bool,
) -> CloudResult<()> {
    let request = build_promotion_cancel_request();
    let org_id = resolve_org_id(client).await?;
    let promotion = client
        .update_schema_advisor_promotion_status(&org_id, service_id, plan_id, &request)
        .await?;
    print_value(&promotion, json)
}

// Finalization

pub(super) async fn finalization_get(
    client: &CloudClient,
    service_id: &str,
    plan_id: &str,
    json: bool,
) -> CloudResult<()> {
    let org_id = resolve_org_id(client).await?;
    let finalization: SchemaAdvisorFinalization = client
        .get_schema_advisor_finalization(&org_id, service_id, plan_id)
        .await?;
    print_value(&finalization, json)
}

pub(super) async fn finalization_update(
    client: &CloudClient,
    service_id: &str,
    plan_id: &str,
    action: FinalizationAction,
    expected_sql: String,
    json: bool,
) -> CloudResult<()> {
    let request = build_finalization_status_request(action, expected_sql);
    let org_id = resolve_org_id(client).await?;
    let finalization = client
        .update_schema_advisor_finalization_status(&org_id, service_id, plan_id, &request)
        .await?;
    print_value(&finalization, json)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::Cli;
    use clap::Parser;

    #[test]
    fn build_generate_plan_request_handles_minimal_and_maximal_inputs() {
        let minimal = build_generate_plan_request("events".into(), "optimize PK".into(), None);
        assert_eq!(
            serde_json::to_value(&minimal).unwrap(),
            serde_json::json!({
                "table": "events",
                "prompt": "optimize PK",
            })
        );

        let maximal = build_generate_plan_request(
            "events".into(),
            "optimize PK".into(),
            Some("analytics".into()),
        );
        assert_eq!(
            serde_json::to_value(&maximal).unwrap(),
            serde_json::json!({
                "database": "analytics",
                "table": "events",
                "prompt": "optimize PK",
            })
        );
    }

    #[test]
    fn build_status_and_action_requests_match_wire_contracts() {
        assert_eq!(
            serde_json::to_value(build_recommendation_dismiss_request()).unwrap(),
            serde_json::json!({"command": "dismiss"})
        );
        assert_eq!(
            serde_json::to_value(build_plan_status_request(PlanStatusAction::Approve)).unwrap(),
            serde_json::json!({"command": "approve"})
        );
        assert_eq!(
            serde_json::to_value(build_plan_status_request(PlanStatusAction::Dismiss)).unwrap(),
            serde_json::json!({"command": "dismiss"})
        );
        assert_eq!(
            serde_json::to_value(build_start_benchmark_request(
                SchemaAdvisorBenchmarkTarget::Source
            ))
            .unwrap(),
            serde_json::json!({"target": "source"})
        );
        assert_eq!(
            serde_json::to_value(build_start_benchmark_request(
                SchemaAdvisorBenchmarkTarget::Ephemeral
            ))
            .unwrap(),
            serde_json::json!({"target": "ephemeral"})
        );
        assert_eq!(
            serde_json::to_value(build_benchmark_cancel_request()).unwrap(),
            serde_json::json!({"command": "cancel"})
        );
        assert_eq!(
            serde_json::to_value(build_start_promotion_request(None, None)).unwrap(),
            serde_json::json!({})
        );
        assert_eq!(
            serde_json::to_value(build_start_promotion_request(
                Some(SchemaAdvisorPromotionCandidate::ReuseBenchmark),
                Some(SchemaAdvisorPromotionVerification::Checksum),
            ))
            .unwrap(),
            serde_json::json!({
                "candidate": "reuseBenchmark",
                "verification": "checksum",
            })
        );
        assert_eq!(
            serde_json::to_value(build_promotion_cancel_request()).unwrap(),
            serde_json::json!({"command": "cancel"})
        );
        for (action, wire) in [
            (FinalizationAction::Apply, "apply"),
            (FinalizationAction::Materialize, "materialize"),
            (FinalizationAction::Cleanup, "cleanup"),
        ] {
            assert_eq!(
                serde_json::to_value(build_finalization_status_request(
                    action,
                    "EXCHANGE TABLES a AND b".into(),
                ))
                .unwrap(),
                serde_json::json!({
                    "command": wire,
                    "expectedSql": "EXCHANGE TABLES a AND b",
                })
            );
        }
    }

    #[test]
    fn next_steps_describe_valid_poll_commands_and_terminal_states() {
        let plan_next = plan_generation_next("org-1", "svc-1", "plan-1");
        assert_eq!(plan_next.field, "status");
        assert_eq!(
            plan_next.until,
            vec![
                serde_json::json!("ready"),
                serde_json::json!("plan_waiting_for_approval"),
            ]
        );
        assert_eq!(
            plan_next.fail_on,
            vec![
                serde_json::json!("plan_failed"),
                serde_json::json!("cancelled"),
                serde_json::json!("dismissed"),
            ]
        );
        assert_eq!(plan_next.interval_seconds, 10);

        let bench_next = benchmark_start_next("org-1", "svc-1", "plan-1", "bench-1");
        assert_eq!(bench_next.field, "status");
        assert_eq!(bench_next.until, vec![serde_json::json!("completed")]);
        assert_eq!(
            bench_next.fail_on,
            vec![serde_json::json!("failed"), serde_json::json!("cancelled"),]
        );
        assert_eq!(bench_next.interval_seconds, 15);

        let promo_next = promotion_start_next("org-1", "svc-1", "plan-1");
        assert_eq!(promo_next.field, "status");
        assert_eq!(promo_next.until, vec![serde_json::json!("completed")]);
        assert_eq!(
            promo_next.fail_on,
            vec![serde_json::json!("failed"), serde_json::json!("cancelled"),]
        );
        assert_eq!(promo_next.interval_seconds, 15);

        for next in [plan_next, bench_next, promo_next] {
            let argv = shlex::split(&next.command).expect("shell-quoted poll command");
            Cli::try_parse_from(&argv).unwrap_or_else(|error| panic!("{argv:?}: {error}"));
        }
    }

    #[test]
    fn list_tables_render_sparse_items_without_panicking() {
        let rec_table = format_recommendations_table(vec![
            SchemaAdvisorTableRecommendationResponse {
                id: Some("rec-1".into()),
                table_name: Some("default.events".into()),
                severity: Some("high".into()),
                kind: Some("change_pk".into()),
                status: Some("active".into()),
                created_at: Some("2026-12-07T21:16:00Z".parse().unwrap()),
                ..Default::default()
            },
            SchemaAdvisorTableRecommendationResponse::default(),
        ]);
        assert!(rec_table.contains("default.events"));
        assert!(rec_table.contains("| -"));

        let plan_id: uuid::Uuid = "11111111-2222-4333-8444-555555555555".parse().unwrap();
        let plan_table = format_plans_table(vec![
            SchemaAdvisorPlanListItem {
                plan_id: Some(plan_id),
                status: Some("plan_failed".into()),
                created_at: Some("2026-12-07T21:16:00Z".parse().unwrap()),
                error_code: Some("UNSUPPORTED".into()),
                error_message: Some("no primary key".into()),
            },
            SchemaAdvisorPlanListItem::default(),
        ]);
        assert!(plan_table.contains(&plan_id.to_string()));
        assert!(plan_table.contains("UNSUPPORTED: no primary key"));

        let bench_id: uuid::Uuid = "22222222-2222-4333-8444-555555555555".parse().unwrap();
        let bench_table = format_benchmarks_table(vec![
            SchemaAdvisorBenchmarkListItem {
                benchmark_id: Some(bench_id),
                status: Some("completed".into()),
                started_at: Some("2026-12-07T21:16:00Z".parse().unwrap()),
                completed_at: Some("2026-12-07T21:20:00Z".parse().unwrap()),
                error_message: None,
            },
            SchemaAdvisorBenchmarkListItem::default(),
        ]);
        assert!(bench_table.contains(&bench_id.to_string()));
        assert!(bench_table.contains("2026-12-07T21:20:00Z"));
    }
}

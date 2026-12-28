use clickhouse_cloud_api::models::*;

const PLAN_ID: &str = "11111111-2222-4333-8444-555555555555";
const BENCHMARK_ID: &str = "22222222-3333-4444-8555-666666666666";

#[test]
fn generate_plan_request_is_strict_and_omits_optional_database() {
    let minimal = serde_json::json!({
        "prompt": "Optimize ORDER BY for tenant lookups",
        "table": "events"
    });
    let parsed: SchemaAdvisorGeneratePlanRequest = serde_json::from_value(minimal.clone()).unwrap();
    assert_eq!(parsed.database, None);
    assert_eq!(serde_json::to_value(&parsed).unwrap(), minimal);

    for missing_field in ["prompt", "table"] {
        let mut incomplete = minimal.clone();
        incomplete.as_object_mut().unwrap().remove(missing_field);
        assert!(
            serde_json::from_value::<SchemaAdvisorGeneratePlanRequest>(incomplete).is_err(),
            "missing required field `{missing_field}` must fail"
        );
    }

    let maximal = SchemaAdvisorGeneratePlanRequest {
        database: Some("analytics".into()),
        ..parsed
    };
    assert_eq!(
        serde_json::to_value(&maximal).unwrap(),
        serde_json::json!({
            "database": "analytics",
            "prompt": "Optimize ORDER BY for tenant lookups",
            "table": "events"
        })
    );
}

#[test]
fn start_benchmark_body_is_strict() {
    let valid = serde_json::json!({ "target": "ephemeral" });
    let parsed: SchemaAdvisorStartBenchmarkBody = serde_json::from_value(valid.clone()).unwrap();
    assert_eq!(parsed.target, "ephemeral");
    assert_eq!(serde_json::to_value(&parsed).unwrap(), valid);

    assert!(
        serde_json::from_value::<SchemaAdvisorStartBenchmarkBody>(serde_json::json!({})).is_err()
    );
    assert!(
        serde_json::from_value::<SchemaAdvisorStartBenchmarkBody>(serde_json::json!({
            "target": null
        }))
        .is_err()
    );
}

#[test]
fn start_promotion_body_supports_empty_and_populated_payloads() {
    let empty = SchemaAdvisorStartPromotionBody::default();
    assert_eq!(serde_json::to_value(&empty).unwrap(), serde_json::json!({}));
    for wire in [
        serde_json::json!({}),
        serde_json::json!({ "candidate": null, "verification": null }),
    ] {
        let parsed: SchemaAdvisorStartPromotionBody = serde_json::from_value(wire).unwrap();
        assert_eq!(parsed, empty);
    }

    let full = SchemaAdvisorStartPromotionBody {
        candidate: Some("auto".into()),
        verification: Some("checksum".into()),
    };
    let wire = serde_json::json!({
        "candidate": "auto",
        "verification": "checksum"
    });
    assert_eq!(serde_json::to_value(&full).unwrap(), wire);
    assert_eq!(
        serde_json::from_value::<SchemaAdvisorStartPromotionBody>(wire).unwrap(),
        full
    );
}

#[test]
fn schema_advisor_command_enums_values_display_and_unknown() {
    // Table recommendation command
    assert_eq!(
        SchemaAdvisorTableRecommendationStatusPatchRequestCommand::VALUES,
        &["dismiss"]
    );
    assert_eq!(
        SchemaAdvisorTableRecommendationStatusPatchRequestCommand::default(),
        SchemaAdvisorTableRecommendationStatusPatchRequestCommand::Dismiss
    );
    assert_eq!(
        SchemaAdvisorTableRecommendationStatusPatchRequestCommand::Dismiss.to_string(),
        "dismiss"
    );
    assert_eq!(
        serde_json::to_value(SchemaAdvisorTableRecommendationStatusPatchRequestCommand::Dismiss)
            .unwrap(),
        serde_json::json!("dismiss")
    );
    let rec_unknown: SchemaAdvisorTableRecommendationStatusPatchRequestCommand =
        serde_json::from_value(serde_json::json!("snooze")).unwrap();
    assert_eq!(
        rec_unknown,
        SchemaAdvisorTableRecommendationStatusPatchRequestCommand::Unknown("snooze".into())
    );
    assert_eq!(rec_unknown.to_string(), "snooze");
    assert_eq!(
        serde_json::to_value(&rec_unknown).unwrap(),
        serde_json::json!("snooze")
    );

    // Plan command
    assert_eq!(
        SchemaAdvisorPlanStatusPatchRequestCommand::VALUES,
        &["approve", "dismiss"]
    );
    for (value, wire) in [
        (
            SchemaAdvisorPlanStatusPatchRequestCommand::Approve,
            "approve",
        ),
        (
            SchemaAdvisorPlanStatusPatchRequestCommand::Dismiss,
            "dismiss",
        ),
    ] {
        assert_eq!(value.to_string(), wire);
        assert_eq!(
            serde_json::to_value(&value).unwrap(),
            serde_json::json!(wire)
        );
        assert_eq!(
            serde_json::from_value::<SchemaAdvisorPlanStatusPatchRequestCommand>(
                serde_json::json!(wire)
            )
            .unwrap(),
            value
        );
    }
    let plan_unknown: SchemaAdvisorPlanStatusPatchRequestCommand =
        serde_json::from_value(serde_json::json!("archive")).unwrap();
    assert_eq!(
        plan_unknown,
        SchemaAdvisorPlanStatusPatchRequestCommand::Unknown("archive".into())
    );
    assert_eq!(plan_unknown.to_string(), "archive");
    assert_eq!(
        serde_json::to_value(&plan_unknown).unwrap(),
        serde_json::json!("archive")
    );

    // Finalization command
    assert_eq!(
        SchemaAdvisorFinalizationStatusPatchRequestCommand::VALUES,
        &["apply", "materialize", "cleanup"]
    );
    for (value, wire) in [
        (
            SchemaAdvisorFinalizationStatusPatchRequestCommand::Apply,
            "apply",
        ),
        (
            SchemaAdvisorFinalizationStatusPatchRequestCommand::Materialize,
            "materialize",
        ),
        (
            SchemaAdvisorFinalizationStatusPatchRequestCommand::Cleanup,
            "cleanup",
        ),
    ] {
        assert_eq!(value.to_string(), wire);
        assert_eq!(
            serde_json::to_value(&value).unwrap(),
            serde_json::json!(wire)
        );
        assert_eq!(
            serde_json::from_value::<SchemaAdvisorFinalizationStatusPatchRequestCommand>(
                serde_json::json!(wire)
            )
            .unwrap(),
            value
        );
    }
    let fin_unknown: SchemaAdvisorFinalizationStatusPatchRequestCommand =
        serde_json::from_value(serde_json::json!("rollback")).unwrap();
    assert_eq!(
        fin_unknown,
        SchemaAdvisorFinalizationStatusPatchRequestCommand::Unknown("rollback".into())
    );
    assert_eq!(fin_unknown.to_string(), "rollback");
    assert_eq!(
        serde_json::to_value(&fin_unknown).unwrap(),
        serde_json::json!("rollback")
    );

    // Benchmark command
    assert_eq!(
        SchemaAdvisorBenchmarkStatusPatchRequestCommand::VALUES,
        &["cancel"]
    );
    assert_eq!(
        SchemaAdvisorBenchmarkStatusPatchRequestCommand::default(),
        SchemaAdvisorBenchmarkStatusPatchRequestCommand::Cancel
    );
    assert_eq!(
        SchemaAdvisorBenchmarkStatusPatchRequestCommand::Cancel.to_string(),
        "cancel"
    );
    assert_eq!(
        serde_json::to_value(SchemaAdvisorBenchmarkStatusPatchRequestCommand::Cancel).unwrap(),
        serde_json::json!("cancel")
    );
    let bench_unknown: SchemaAdvisorBenchmarkStatusPatchRequestCommand =
        serde_json::from_value(serde_json::json!("retry")).unwrap();
    assert_eq!(
        bench_unknown,
        SchemaAdvisorBenchmarkStatusPatchRequestCommand::Unknown("retry".into())
    );
    assert_eq!(bench_unknown.to_string(), "retry");
    assert_eq!(
        serde_json::to_value(&bench_unknown).unwrap(),
        serde_json::json!("retry")
    );

    // Promotion command
    assert_eq!(
        SchemaAdvisorPromotionStatusPatchRequestCommand::VALUES,
        &["cancel"]
    );
    assert_eq!(
        SchemaAdvisorPromotionStatusPatchRequestCommand::default(),
        SchemaAdvisorPromotionStatusPatchRequestCommand::Cancel
    );
    assert_eq!(
        SchemaAdvisorPromotionStatusPatchRequestCommand::Cancel.to_string(),
        "cancel"
    );
    assert_eq!(
        serde_json::to_value(SchemaAdvisorPromotionStatusPatchRequestCommand::Cancel).unwrap(),
        serde_json::json!("cancel")
    );
    let promo_unknown: SchemaAdvisorPromotionStatusPatchRequestCommand =
        serde_json::from_value(serde_json::json!("pause")).unwrap();
    assert_eq!(
        promo_unknown,
        SchemaAdvisorPromotionStatusPatchRequestCommand::Unknown("pause".into())
    );
    assert_eq!(promo_unknown.to_string(), "pause");
    assert_eq!(
        serde_json::to_value(&promo_unknown).unwrap(),
        serde_json::json!("pause")
    );
}

#[test]
fn schema_advisor_patch_requests_omit_none_and_serialize_fields() {
    assert_eq!(
        serde_json::to_value(SchemaAdvisorTableRecommendationStatusPatchRequest::default())
            .unwrap(),
        serde_json::json!({})
    );
    assert_eq!(
        serde_json::to_value(SchemaAdvisorPlanStatusPatchRequest::default()).unwrap(),
        serde_json::json!({})
    );
    assert_eq!(
        serde_json::to_value(SchemaAdvisorBenchmarkStatusPatchRequest::default()).unwrap(),
        serde_json::json!({})
    );
    assert_eq!(
        serde_json::to_value(SchemaAdvisorPromotionStatusPatchRequest::default()).unwrap(),
        serde_json::json!({})
    );
    assert_eq!(
        serde_json::to_value(SchemaAdvisorFinalizationStatusPatchRequest::default()).unwrap(),
        serde_json::json!({})
    );

    let fin_patch = SchemaAdvisorFinalizationStatusPatchRequest {
        command: Some(SchemaAdvisorFinalizationStatusPatchRequestCommand::Materialize),
        expected_sql: Some("ALTER TABLE db.t MATERIALIZE INDEX idx".into()),
    };
    assert_eq!(
        serde_json::to_value(&fin_patch).unwrap(),
        serde_json::json!({
            "command": "materialize",
            "expectedSql": "ALTER TABLE db.t MATERIALIZE INDEX idx"
        })
    );
}

#[test]
fn schema_advisor_table_recommendation_models_round_trip_and_tolerate_empty_or_null() {
    let wire = serde_json::json!({
        "id": "rec-tbl-1",
        "kind": "change_pk",
        "severity": "high",
        "metadata": { "tableBytes": 1024, "columns": ["tenant_id", "ts"] },
        "message": "Update primary key.",
        "queries": [
            { "normalizedQueryHash": "hash-1", "currentDatabase": "analytics" }
        ],
        "createdAt": "2026-12-07T21:16:00Z",
        "tableName": "analytics.events",
        "status": "active"
    });
    let mut with_extra = wire.clone();
    with_extra["extraKey"] = serde_json::json!(true);
    let parsed: SchemaAdvisorTableRecommendationResponse =
        serde_json::from_value(with_extra).unwrap();
    assert_eq!(serde_json::to_value(&parsed).unwrap(), wire);

    for empty in [
        serde_json::json!({}),
        serde_json::json!({
            "id": null,
            "kind": null,
            "severity": null,
            "metadata": null,
            "message": null,
            "queries": null,
            "createdAt": null,
            "tableName": null,
            "status": null
        }),
    ] {
        let rec: SchemaAdvisorTableRecommendationResponse = serde_json::from_value(empty).unwrap();
        assert_eq!(rec, SchemaAdvisorTableRecommendationResponse::default());
        assert_eq!(serde_json::to_value(rec).unwrap(), serde_json::json!({}));
    }

    for empty in [
        serde_json::json!({}),
        serde_json::json!({ "normalizedQueryHash": null, "currentDatabase": null }),
    ] {
        let q: SchemaAdvisorTableRecommendationQuery = serde_json::from_value(empty).unwrap();
        assert_eq!(q, SchemaAdvisorTableRecommendationQuery::default());
        assert_eq!(serde_json::to_value(q).unwrap(), serde_json::json!({}));
    }
}

#[test]
fn schema_advisor_plan_models_round_trip_and_tolerate_empty_or_null() {
    let start_wire = serde_json::json!({ "planId": PLAN_ID });
    let start: SchemaAdvisorStartPlanGenerationResult =
        serde_json::from_value(start_wire.clone()).unwrap();
    assert_eq!(serde_json::to_value(&start).unwrap(), start_wire);
    for empty in [serde_json::json!({}), serde_json::json!({ "planId": null })] {
        let s: SchemaAdvisorStartPlanGenerationResult = serde_json::from_value(empty).unwrap();
        assert_eq!(s, SchemaAdvisorStartPlanGenerationResult::default());
        assert_eq!(serde_json::to_value(s).unwrap(), serde_json::json!({}));
    }

    let list_wire = serde_json::json!({
        "planId": PLAN_ID,
        "status": "plan_failed",
        "createdAt": "2026-12-07T21:16:00Z",
        "errorMessage": "Source table not found",
        "errorCode": "SOURCE_TABLE_NOT_FOUND"
    });
    let item: SchemaAdvisorPlanListItem = serde_json::from_value(list_wire.clone()).unwrap();
    assert_eq!(serde_json::to_value(&item).unwrap(), list_wire);
    for empty in [
        serde_json::json!({}),
        serde_json::json!({
            "planId": null,
            "status": null,
            "createdAt": null,
            "errorMessage": null,
            "errorCode": null
        }),
    ] {
        let p: SchemaAdvisorPlanListItem = serde_json::from_value(empty).unwrap();
        assert_eq!(p, SchemaAdvisorPlanListItem::default());
        assert_eq!(serde_json::to_value(p).unwrap(), serde_json::json!({}));
    }

    let plan_wire = serde_json::json!({
        "planId": PLAN_ID,
        "status": "ready",
        "title": "Optimize events",
        "description": "Add bloom filter index",
        "prompt": "Optimize lookups",
        "recommendationId": "non-uuid-rec-id-1",
        "createdAt": "2026-12-07T21:16:00Z",
        "sourceTable": { "database": "analytics", "table": "events" },
        "baselineSandboxTable": { "database": "analytics", "table": "events_base" },
        "candidateSandboxTable": { "database": "analytics", "table": "events_cand" },
        "originalSchema": { "sql": "CREATE TABLE analytics.events (a Int64) ENGINE = MergeTree ORDER BY a" },
        "recommendedSchema": { "sql": "CREATE TABLE analytics.events (a Int64) ENGINE = MergeTree ORDER BY a SETTINGS index_granularity = 4096" },
        "unresolvedIssues": [
            { "severity": "info", "message": "Check TTL settings." }
        ],
        "support": {
            "benchmark": {
                "supported": false,
                "reasons": [
                    { "code": "NO_SUPPORTED_CHANGE", "message": "No benchmarkable change." }
                ]
            },
            "deployment": {
                "supported": true,
                "reasons": []
            }
        },
        "errorMessage": "none",
        "errorCode": "INTERNAL_ERROR"
    });
    let plan: SchemaAdvisorGetPlanResponse = serde_json::from_value(plan_wire.clone()).unwrap();
    assert_eq!(plan.recommendation_id.as_deref(), Some("non-uuid-rec-id-1"));
    assert_eq!(serde_json::to_value(&plan).unwrap(), plan_wire);

    for empty in [
        serde_json::json!({}),
        serde_json::json!({
            "planId": null,
            "status": null,
            "title": null,
            "description": null,
            "prompt": null,
            "recommendationId": null,
            "createdAt": null,
            "sourceTable": null,
            "baselineSandboxTable": null,
            "candidateSandboxTable": null,
            "originalSchema": null,
            "recommendedSchema": null,
            "unresolvedIssues": null,
            "support": null,
            "errorMessage": null,
            "errorCode": null
        }),
    ] {
        let p: SchemaAdvisorGetPlanResponse = serde_json::from_value(empty).unwrap();
        assert_eq!(p, SchemaAdvisorGetPlanResponse::default());
        assert_eq!(serde_json::to_value(p).unwrap(), serde_json::json!({}));
    }

    // Nested helper structs tolerate `{}` and all-null payloads
    for empty in [
        serde_json::json!({}),
        serde_json::json!({ "database": null, "table": null }),
    ] {
        let t: SchemaAdvisorTableRef = serde_json::from_value(empty).unwrap();
        assert_eq!(t, SchemaAdvisorTableRef::default());
        assert_eq!(serde_json::to_value(t).unwrap(), serde_json::json!({}));
    }
    for empty in [serde_json::json!({}), serde_json::json!({ "sql": null })] {
        let s: SchemaAdvisorSqlSchema = serde_json::from_value(empty).unwrap();
        assert_eq!(s, SchemaAdvisorSqlSchema::default());
        assert_eq!(serde_json::to_value(s).unwrap(), serde_json::json!({}));
    }
    for empty in [
        serde_json::json!({}),
        serde_json::json!({ "severity": null, "message": null }),
    ] {
        let i: SchemaAdvisorPlanIssue = serde_json::from_value(empty).unwrap();
        assert_eq!(i, SchemaAdvisorPlanIssue::default());
        assert_eq!(serde_json::to_value(i).unwrap(), serde_json::json!({}));
    }
    for empty in [
        serde_json::json!({}),
        serde_json::json!({ "code": null, "message": null }),
    ] {
        let r: SchemaAdvisorSupportReason = serde_json::from_value(empty).unwrap();
        assert_eq!(r, SchemaAdvisorSupportReason::default());
        assert_eq!(serde_json::to_value(r).unwrap(), serde_json::json!({}));
    }
    for empty in [
        serde_json::json!({}),
        serde_json::json!({ "supported": null, "reasons": null }),
    ] {
        let c: SchemaAdvisorCapabilitySupport = serde_json::from_value(empty).unwrap();
        assert_eq!(c, SchemaAdvisorCapabilitySupport::default());
        assert_eq!(serde_json::to_value(c).unwrap(), serde_json::json!({}));
    }
    for empty in [
        serde_json::json!({}),
        serde_json::json!({ "benchmark": null, "deployment": null }),
    ] {
        let s: SchemaAdvisorPlanSupport = serde_json::from_value(empty).unwrap();
        assert_eq!(s, SchemaAdvisorPlanSupport::default());
        assert_eq!(serde_json::to_value(s).unwrap(), serde_json::json!({}));
    }
}

#[test]
fn schema_advisor_benchmark_models_round_trip_and_tolerate_empty_or_null() {
    let start_wire = serde_json::json!({ "benchmarkId": BENCHMARK_ID });
    let start: SchemaAdvisorStartBenchmarkResult =
        serde_json::from_value(start_wire.clone()).unwrap();
    assert_eq!(serde_json::to_value(&start).unwrap(), start_wire);
    for empty in [
        serde_json::json!({}),
        serde_json::json!({ "benchmarkId": null }),
    ] {
        let s: SchemaAdvisorStartBenchmarkResult = serde_json::from_value(empty).unwrap();
        assert_eq!(s, SchemaAdvisorStartBenchmarkResult::default());
        assert_eq!(serde_json::to_value(s).unwrap(), serde_json::json!({}));
    }

    let list_wire = serde_json::json!({
        "benchmarkId": BENCHMARK_ID,
        "status": "completed",
        "startedAt": "2026-12-07T21:16:00Z",
        "completedAt": "2026-12-07T21:20:00Z",
        "errorMessage": "none"
    });
    let item: SchemaAdvisorBenchmarkListItem = serde_json::from_value(list_wire.clone()).unwrap();
    assert_eq!(serde_json::to_value(&item).unwrap(), list_wire);
    for empty in [
        serde_json::json!({}),
        serde_json::json!({
            "benchmarkId": null,
            "status": null,
            "startedAt": null,
            "completedAt": null,
            "errorMessage": null
        }),
    ] {
        let i: SchemaAdvisorBenchmarkListItem = serde_json::from_value(empty).unwrap();
        assert_eq!(i, SchemaAdvisorBenchmarkListItem::default());
        assert_eq!(serde_json::to_value(i).unwrap(), serde_json::json!({}));
    }

    let bench_wire = serde_json::json!({
        "benchmarkId": BENCHMARK_ID,
        "target": "source",
        "status": "completed",
        "startedAt": "2026-12-07T21:16:00Z",
        "completedAt": "2026-12-07T21:20:00Z",
        "errorMessage": "none",
        "queryTemplates": [
            { "id": "qt-1", "templateSql": "SELECT count() FROM events" }
        ],
        "summaries": [
            {
                "queryTemplateId": "qt-1",
                "baseline": { "p50Ms": 42.5, "readRows": "9007199254740993", "readBytes": "52428800" },
                "candidate": { "p50Ms": 10.25, "readRows": "1250000", "readBytes": "1048576" },
                "correctness": "matched"
            }
        ]
    });
    let bench: SchemaAdvisorBenchmarkResponse = serde_json::from_value(bench_wire.clone()).unwrap();
    assert_eq!(serde_json::to_value(&bench).unwrap(), bench_wire);
    let baseline = bench.summaries.as_ref().unwrap()[0]
        .baseline
        .as_ref()
        .unwrap();
    assert_eq!(baseline.read_rows.as_deref(), Some("9007199254740993"));
    assert_eq!(baseline.read_bytes.as_deref(), Some("52428800"));

    for empty in [
        serde_json::json!({}),
        serde_json::json!({
            "benchmarkId": null,
            "target": null,
            "status": null,
            "startedAt": null,
            "completedAt": null,
            "errorMessage": null,
            "queryTemplates": null,
            "summaries": null
        }),
    ] {
        let b: SchemaAdvisorBenchmarkResponse = serde_json::from_value(empty).unwrap();
        assert_eq!(b, SchemaAdvisorBenchmarkResponse::default());
        assert_eq!(serde_json::to_value(b).unwrap(), serde_json::json!({}));
    }

    for empty in [
        serde_json::json!({}),
        serde_json::json!({ "id": null, "templateSql": null }),
    ] {
        let t: SchemaAdvisorBenchmarkQueryTemplate = serde_json::from_value(empty).unwrap();
        assert_eq!(t, SchemaAdvisorBenchmarkQueryTemplate::default());
        assert_eq!(serde_json::to_value(t).unwrap(), serde_json::json!({}));
    }
    for empty in [
        serde_json::json!({}),
        serde_json::json!({
            "queryTemplateId": null,
            "baseline": null,
            "candidate": null,
            "correctness": null
        }),
    ] {
        let s: SchemaAdvisorBenchmarkSummary = serde_json::from_value(empty).unwrap();
        assert_eq!(s, SchemaAdvisorBenchmarkSummary::default());
        assert_eq!(serde_json::to_value(s).unwrap(), serde_json::json!({}));
    }
    for empty in [
        serde_json::json!({}),
        serde_json::json!({ "p50Ms": null, "readRows": null, "readBytes": null }),
    ] {
        let l: SchemaAdvisorBenchmarkLatency = serde_json::from_value(empty).unwrap();
        assert_eq!(l, SchemaAdvisorBenchmarkLatency::default());
        assert_eq!(serde_json::to_value(l).unwrap(), serde_json::json!({}));
    }
}

#[test]
fn schema_advisor_promotion_and_finalization_models_round_trip_and_tolerate_empty_or_null() {
    let promo_wire = serde_json::json!({
        "planId": PLAN_ID,
        "status": "completed",
        "createdAt": "2026-12-07T21:16:00Z",
        "updatedAt": "2026-12-07T21:18:00Z",
        "startedAt": "2026-12-07T21:16:05Z",
        "completedAt": "2026-12-07T21:20:00Z",
        "rowsCopied": "1234567890123456789",
        "candidateSource": "promotion",
        "bypassedBenchmark": true,
        "verification": {
            "mode": "checksum",
            "candidateRowCount": "1234567890123456789",
            "result": "matched"
        },
        "errorCode": "COPY_FAILED",
        "errorMessage": "none"
    });
    let promo: SchemaAdvisorPromotionRun = serde_json::from_value(promo_wire.clone()).unwrap();
    assert_eq!(serde_json::to_value(&promo).unwrap(), promo_wire);

    for empty in [
        serde_json::json!({}),
        serde_json::json!({
            "planId": null,
            "status": null,
            "createdAt": null,
            "updatedAt": null,
            "startedAt": null,
            "completedAt": null,
            "rowsCopied": null,
            "candidateSource": null,
            "bypassedBenchmark": null,
            "verification": null,
            "errorCode": null,
            "errorMessage": null
        }),
    ] {
        let p: SchemaAdvisorPromotionRun = serde_json::from_value(empty).unwrap();
        assert_eq!(p, SchemaAdvisorPromotionRun::default());
        assert_eq!(serde_json::to_value(p).unwrap(), serde_json::json!({}));
    }

    for empty in [
        serde_json::json!({}),
        serde_json::json!({ "mode": null, "candidateRowCount": null, "result": null }),
    ] {
        let v: SchemaAdvisorPromotionVerification = serde_json::from_value(empty).unwrap();
        assert_eq!(v, SchemaAdvisorPromotionVerification::default());
        assert_eq!(serde_json::to_value(v).unwrap(), serde_json::json!({}));
    }

    let fin_wire = serde_json::json!({
        "planId": PLAN_ID,
        "mode": "in_place",
        "availability": {
            "apply": { "allowed": false, "reason": "Already applied" },
            "cleanup": { "allowed": true },
            "materialize": { "allowed": false, "reason": "In progress" }
        },
        "applySql": "ALTER TABLE db.t ADD INDEX idx col TYPE minmax GRANULARITY 1",
        "materializeSql": "ALTER TABLE db.t MATERIALIZE INDEX idx",
        "materialization": {
            "status": "failed",
            "startedAt": "2026-12-07T21:25:00Z",
            "error": "Timeout"
        },
        "cleanupSql": "DROP TABLE db.t_cand",
        "sourceTable": { "database": "db", "table": "t" },
        "candidateSandboxTable": { "database": "db", "table": "t_cand" },
        "status": "applied"
    });
    let fin: SchemaAdvisorFinalization = serde_json::from_value(fin_wire.clone()).unwrap();
    assert_eq!(serde_json::to_value(&fin).unwrap(), fin_wire);

    for empty in [
        serde_json::json!({}),
        serde_json::json!({
            "planId": null,
            "mode": null,
            "availability": null,
            "applySql": null,
            "materializeSql": null,
            "materialization": null,
            "cleanupSql": null,
            "sourceTable": null,
            "candidateSandboxTable": null,
            "status": null
        }),
    ] {
        let f: SchemaAdvisorFinalization = serde_json::from_value(empty).unwrap();
        assert_eq!(f, SchemaAdvisorFinalization::default());
        assert_eq!(serde_json::to_value(f).unwrap(), serde_json::json!({}));
    }

    for empty in [
        serde_json::json!({}),
        serde_json::json!({ "apply": null, "cleanup": null, "materialize": null }),
    ] {
        let a: SchemaAdvisorFinalizationAvailability = serde_json::from_value(empty).unwrap();
        assert_eq!(a, SchemaAdvisorFinalizationAvailability::default());
        assert_eq!(serde_json::to_value(a).unwrap(), serde_json::json!({}));
    }
    for empty in [
        serde_json::json!({}),
        serde_json::json!({ "allowed": null, "reason": null }),
    ] {
        let a: SchemaAdvisorFinalizationActionAvailability = serde_json::from_value(empty).unwrap();
        assert_eq!(a, SchemaAdvisorFinalizationActionAvailability::default());
        assert_eq!(serde_json::to_value(a).unwrap(), serde_json::json!({}));
    }
    for empty in [
        serde_json::json!({}),
        serde_json::json!({ "status": null, "startedAt": null, "error": null }),
    ] {
        let m: SchemaAdvisorFinalizationMaterialization = serde_json::from_value(empty).unwrap();
        assert_eq!(m, SchemaAdvisorFinalizationMaterialization::default());
        assert_eq!(serde_json::to_value(m).unwrap(), serde_json::json!({}));
    }
}

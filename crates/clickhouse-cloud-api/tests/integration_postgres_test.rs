mod common;

use std::env;

use clickhouse_cloud_api::models::*;
use common::support::*;
use serde_json::json;

#[tokio::test]
#[ignore = "requires live ClickHouse Cloud credentials and provisions real resources"]
async fn cloud_postgres_crud_lifecycle() -> TestResult<()> {
    let ctx = TestContext::from_env()?;
    let client = create_client()?;
    let mut cleanup = CleanupRegistry::default();

    let test_result = async {
        log_run_header("cloud_postgres_crud_lifecycle", &ctx);
        let mut failures = FailureRecorder::default();
        let size = PgSize::R8gd_medium;

        log_phase("Preflight");
        let list_before = failures
            .run(
                &ctx,
                StepKind::Blocking,
                "check for leftover tagged postgres services",
                || {
                    let client = client.clone();
                    let org_id = ctx.org_id.clone();
                    let filters = ctx.postgres_run_tag_filters();
                    async move {
                        let resp = client.postgres_service_get_list(&org_id).await?;
                        let services = resp
                            .result
                            .ok_or("postgres list returned no result")?;
                        let leftover: Vec<_> = services
                            .into_iter()
                            .filter(|s| {
                                filters_match_tags(
                                    &filters,
                                    s.tags.as_deref().unwrap_or_default(),
                                )
                            })
                            .collect();
                        Ok(leftover)
                    }
                },
            )
            .await?
            .expect("blocking steps always return a value");
        assert!(
            list_before.is_empty(),
            "found an existing tagged postgres service for this run id before create"
        );

        log_phase("Provision Postgres Service");

        let create_body = PostgresServicePostRequest {
            name: ctx.postgres_service_name(),
            provider: PgProvider::Unknown(ctx.provider.clone()),
            region: ctx.region.clone(),
            size: size.clone(),
            standby_count: None,
            tags: Some(ctx.postgres_run_tags()),
            ha_type: None,
            ip_access_list: None,
            pg_bouncer_config: None,
            pg_config: None,
            postgres_version: None,
        };

        let created = failures
            .run(&ctx, StepKind::Blocking, "create postgres service", || {
                let client = client.clone();
                let org_id = ctx.org_id.clone();
                let body = create_body.clone();
                async move {
                    let resp = client.postgres_service_create(&org_id, &body).await?;
                    resp.result
                        .ok_or_else(|| "postgres create returned no result".into())
                }
            })
            .await?
            .expect("blocking steps always return a value");

        let postgres_id = created
            .id
            .ok_or("postgres create returned no id")?
            .to_string();
        eprintln!("postgres_id: <redacted>");
        cleanup.register_postgres(postgres_id.clone());

        // Only the create response is guaranteed to return `password` and
        // `connectionString`; assert them here rather than on the polled GET below.
        assert!(
            created.username.as_deref().is_some_and(|v| !v.is_empty()),
            "postgres create returned no username"
        );
        assert!(
            created.password.as_deref().is_some_and(|v| !v.is_empty()),
            "postgres create returned no password"
        );
        assert!(
            created
                .connection_string
                .as_deref()
                .is_some_and(|v| !v.is_empty()),
            "postgres create returned no connection string"
        );

        let ready = failures
            .run(
                &ctx,
                StepKind::Blocking,
                "wait for postgres service running",
                || {
                    let client = client.clone();
                    let org_id = ctx.org_id.clone();
                    let postgres_id = postgres_id.clone();
                    async move {
                        poll_until(
                            "postgres running state",
                            ctx.steady_state_timeout,
                            ctx.poll_interval,
                            || {
                                let client = client.clone();
                                let org_id = org_id.clone();
                                let postgres_id = postgres_id.clone();
                                async move {
                                    let resp = client
                                        .postgres_service_get(&org_id, &postgres_id)
                                        .await?;
                                    let svc = resp
                                        .result
                                        .ok_or("postgres get returned no result")?;
                                    if svc.state.as_ref().is_some_and(|state| {
                                        state.to_string() == "running"
                                    }) {
                                        Ok(Some(svc))
                                    } else {
                                        Ok(None)
                                    }
                                }
                            },
                        )
                        .await
                    }
                },
            )
            .await?
            .expect("blocking steps always return a value");

        assert_eq!(ready.name.as_deref(), Some(ctx.postgres_service_name().as_str()));
        assert_eq!(
            ready.size.as_ref().map(ToString::to_string),
            Some(size.to_string())
        );
        assert_eq!(ready.region.as_deref(), Some(ctx.region.as_str()));
        assert_eq!(
            ready.provider.as_ref().map(ToString::to_string),
            Some(ctx.provider.clone())
        );
        assert!(
            ready.hostname.as_deref().is_some_and(|v| !v.is_empty()),
            "running postgres service returned no hostname"
        );

        let listed = failures
            .run(
                &ctx,
                StepKind::Blocking,
                "verify postgres service is discoverable in list",
                || {
                    let client = client.clone();
                    let org_id = ctx.org_id.clone();
                    async move {
                        let resp = client.postgres_service_get_list(&org_id).await?;
                        resp.result
                            .ok_or_else(|| "postgres list returned no result".into())
                    }
                },
            )
            .await?
            .expect("blocking steps always return a value");
        assert!(
            listed
                .iter()
                .any(|s| s.id.is_some_and(|id| id.to_string() == postgres_id)),
            "created postgres service was not visible in list"
        );

        // Default `haType: none` reports `standbyCount: 0`.
        failures
            .run(
                &ctx,
                StepKind::NonBlocking,
                "postgres get reports the default standby count",
                || {
                    let ha_type = ready.ha_type.clone();
                    let standby_count = ready.standby_count;
                    async move {
                        if ha_type == Some(PgHaType::None)
                            && standby_count != Some(PgStandbyCount::Zero)
                        {
                            return Err(format!(
                                "expected standbyCount 0 for haType none, got {standby_count:?}"
                            )
                            .into());
                        }
                        Ok(())
                    }
                },
            )
            .await?;

        log_phase("Certificates");
        failures
            .run(
                &ctx,
                StepKind::NonBlocking,
                "fetch postgres CA certificates",
                || {
                    let client = client.clone();
                    let org_id = ctx.org_id.clone();
                    let postgres_id = postgres_id.clone();
                    async move {
                        let pem = client
                            .postgres_service_certs_get(&org_id, &postgres_id)
                            .await?;
                        if !pem.contains("BEGIN CERTIFICATE") {
                            return Err(format!(
                                "cert response did not look like a PEM bundle: {} bytes",
                                pem.len()
                            )
                            .into());
                        }
                        Ok(())
                    }
                },
            )
            .await?;

        // Fresh services may have no base backup yet, so empty results are valid.
        log_phase("Backups");
        failures
            .run(&ctx, StepKind::NonBlocking, "list postgres backups", || {
                let client = client.clone();
                let org_id = ctx.org_id.clone();
                let postgres_id = postgres_id.clone();
                async move {
                    let resp = client
                        .postgres_service_backup_get_list(&org_id, &postgres_id, None, Some(10))
                        .await?;
                    let backups = resp
                        .result
                        .ok_or("postgres backup list returned no result")?;
                    if backups.len() > 10 {
                        return Err(format!(
                            "postgres backup list ignored limit=10: {} entries",
                            backups.len()
                        )
                        .into());
                    }
                    if backups.iter().any(|backup| backup.key.is_none()) {
                        return Err("postgres backup list entry had no key".into());
                    }
                    if resp.total_count.is_none() {
                        return Err("postgres backup list omitted totalCount".into());
                    }
                    Ok(())
                }
            })
            .await?;

        // Fresh services usually have no lock-wait samples, so empty results are valid.
        log_phase("Blocking Queries");
        failures
            .run(
                &ctx,
                StepKind::NonBlocking,
                "list postgres blocking queries",
                || {
                    let client = client.clone();
                    let org_id = ctx.org_id.clone();
                    let postgres_id = postgres_id.clone();
                    async move {
                        let to_date = jiff::Timestamp::now();
                        let from_date = to_date.checked_sub(jiff::SignedDuration::from_hours(1))?;
                        let groups = client
                            .postgres_blocking_queries_get_list(
                                &org_id,
                                &postgres_id,
                                &from_date.to_string(),
                                &to_date.to_string(),
                                None,
                                None,
                                None,
                                Some(10),
                                None,
                            )
                            .await?
                            .result
                            .ok_or("postgres blocking queries list returned no result")?;
                        if groups.len() > 10 {
                            return Err(format!(
                                "postgres blocking queries list ignored limit=10: {} entries",
                                groups.len()
                            )
                            .into());
                        }
                        if groups
                            .iter()
                            .any(|group| group.database.is_none() || group.samples.is_none())
                        {
                            return Err(
                                "postgres blocking query group had no database or samples".into()
                            );
                        }
                        Ok(())
                    }
                },
            )
            .await?;

        log_phase("Runtime Config");
        let baseline = failures
            .run(
                &ctx,
                StepKind::NonBlocking,
                "get postgres runtime config baseline",
                || {
                    let client = client.clone();
                    let org_id = ctx.org_id.clone();
                    let postgres_id = postgres_id.clone();
                    async move {
                        let resp = client
                            .postgres_instance_config_get(&org_id, &postgres_id)
                            .await?;
                        resp.result
                            .ok_or_else(|| "postgres config get returned no result".into())
                    }
                },
            )
            .await?;

        // Optional env-gated probe that logs raw PATCH/POST `pgConfig` body-shape behavior.
        if env::var("CLICKHOUSE_CLOUD_POSTGRES_CONFIG_PROBE")
            .ok()
            .filter(|s| !s.is_empty())
            .is_some()
        {
            failures
                .run(
                    &ctx,
                    StepKind::NonBlocking,
                    "capture pgConfig behaviour matrix",
                    || {
                        let org_id = ctx.org_id.clone();
                        let postgres_id = postgres_id.clone();
                        async move { run_pg_config_probe(&org_id, &postgres_id).await }
                    },
                )
                .await?;
        }

        // Round-trip `max_connections` and `autovacuum_max_workers`; GET may return numbers as strings.
        if let Some(baseline) = baseline {
            let baseline_max = baseline
                .pg_config
                .as_ref()
                .and_then(|c| c.max_connections.as_ref())
                .and_then(pg_config_value_as_i64)
                .unwrap_or(100);
            let target = baseline_max + 7;
            let baseline_autovacuum = baseline
                .pg_config
                .as_ref()
                .and_then(|c| c.autovacuum_max_workers.as_ref())
                .and_then(pg_config_value_as_i64)
                .unwrap_or(3);
            let autovacuum_target = baseline_autovacuum + 1;

            failures
                .run(
                    &ctx,
                    StepKind::NonBlocking,
                    "patch pgConfig.max_connections/autovacuum_max_workers",
                    || {
                        let client = client.clone();
                        let org_id = ctx.org_id.clone();
                        let postgres_id = postgres_id.clone();
                        async move {
                            let body = PostgresInstanceConfig {
                                pg_config: PgConfig {
                                    max_connections: Some(serde_json::json!(target)),
                                    autovacuum_max_workers: Some(serde_json::json!(
                                        autovacuum_target
                                    )),
                                    ..Default::default()
                                },
                                pg_bouncer_config: PgBouncerConfig::default(),
                            };
                            client
                                .postgres_instance_config_patch(&org_id, &postgres_id, &body)
                                .await?;
                            Ok(())
                        }
                    },
                )
                .await?;

            failures
                .run(
                    &ctx,
                    StepKind::NonBlocking,
                    "verify pgConfig.max_connections patch visible",
                    || {
                        let client = client.clone();
                        let org_id = ctx.org_id.clone();
                        let postgres_id = postgres_id.clone();
                        let timeout = ctx.steady_state_timeout;
                        let interval = ctx.poll_interval;
                        async move {
                            poll_until(
                                "pg_config.max_connections/autovacuum_max_workers == targets",
                                timeout,
                                interval,
                                || {
                                    let client = client.clone();
                                    let org_id = org_id.clone();
                                    let postgres_id = postgres_id.clone();
                                    async move {
                                        let resp = client
                                            .postgres_instance_config_get(&org_id, &postgres_id)
                                            .await?;
                                        let pg_config = resp
                                            .result
                                            .and_then(|r| r.pg_config)
                                            .unwrap_or_default();
                                        let observed = pg_config
                                            .max_connections
                                            .as_ref()
                                            .and_then(pg_config_value_as_i64);
                                        let observed_autovacuum = pg_config
                                            .autovacuum_max_workers
                                            .as_ref()
                                            .and_then(pg_config_value_as_i64);
                                        if observed == Some(target)
                                            && observed_autovacuum == Some(autovacuum_target)
                                        {
                                            Ok(Some(()))
                                        } else {
                                            Ok(None)
                                        }
                                    }
                                },
                            )
                            .await
                        }
                    },
                )
                .await?;

            failures
                .run(
                    &ctx,
                    StepKind::NonBlocking,
                    "reset pgConfig.max_connections to baseline",
                    || {
                        let client = client.clone();
                        let org_id = ctx.org_id.clone();
                        let postgres_id = postgres_id.clone();
                        async move {
                            let body = PostgresInstanceConfig {
                                pg_config: PgConfig {
                                    max_connections: Some(serde_json::json!(baseline_max)),
                                    autovacuum_max_workers: Some(serde_json::json!(
                                        baseline_autovacuum
                                    )),
                                    ..Default::default()
                                },
                                pg_bouncer_config: PgBouncerConfig::default(),
                            };
                            client
                                .postgres_instance_config_patch(&org_id, &postgres_id, &body)
                                .await?;
                            Ok(())
                        }
                    },
                )
                .await?;
        }

        // Exercise PATCH via `tags`: Postgres PATCH rejects `name` values that CREATE
        // accepts with "request body property can't be validated: name".
        log_phase("Patch (tags)");
        let mut new_tags = ctx.postgres_run_tags();
        new_tags.push(ResourceTagsV1 {
            key: "phase".to_string(),
            value: Some("patched".to_string()),
        });
        failures
            .run(&ctx, StepKind::Blocking, "patch postgres tags", || {
                let client = client.clone();
                let org_id = ctx.org_id.clone();
                let postgres_id = postgres_id.clone();
                let tags = new_tags.clone();
                async move {
                    let body = PostgresServicePatchRequest {
                        tags: Some(tags),
                        ..Default::default()
                    };
                    client
                        .postgres_service_patch(&org_id, &postgres_id, &body)
                        .await?;
                    Ok(())
                }
            })
            .await?;

        failures
            .run(
                &ctx,
                StepKind::Blocking,
                "verify tag patch visible in get",
                || {
                    let client = client.clone();
                    let org_id = ctx.org_id.clone();
                    let postgres_id = postgres_id.clone();
                    async move {
                        let resp = client
                            .postgres_service_get(&org_id, &postgres_id)
                            .await?;
                        let svc = resp.result.ok_or("postgres get returned no result")?;
                        let has_phase_tag = svc.tags.iter().flatten().any(|t| {
                            t.key.as_deref() == Some("phase")
                                && t.value.as_deref() == Some("patched")
                        });
                        if !has_phase_tag {
                            return Err("patched `phase=patched` tag not present on service after PATCH".into());
                        }
                        Ok(())
                    }
                },
            )
            .await?;

        // The API only echoes `password` in the response when server-generated;
        // since `PostgresServiceSetPassword.password` is required, 200 is the pass check.
        log_phase("Password");
        failures
            .run(
                &ctx,
                StepKind::NonBlocking,
                "reset postgres superuser password",
                || {
                    let client = client.clone();
                    let org_id = ctx.org_id.clone();
                    let postgres_id = postgres_id.clone();
                    let new_password = format!("ItPw-{}-Xx!9", ctx.run_id);
                    async move {
                        let body = PostgresServiceSetPassword {
                            password: new_password,
                        };
                        client
                            .postgres_service_set_password(&org_id, &postgres_id, &body)
                            .await?;
                        Ok(())
                    }
                },
            )
            .await?;

        log_phase("Restart");
        failures
            .run(&ctx, StepKind::Blocking, "restart postgres service", || {
                let client = client.clone();
                let org_id = ctx.org_id.clone();
                let postgres_id = postgres_id.clone();
                let timeout = ctx.create_timeout;
                let interval = ctx.poll_interval;
                async move {
                    client
                        .postgres_service_patch_state(
                            &org_id,
                            &postgres_id,
                            &PostgresServiceSetState {
                                command: PostgresServiceSetStateCommand::Restart,
                            },
                        )
                        .await?;
                    poll_until("postgres running after restart", timeout, interval, || {
                        let client = client.clone();
                        let org_id = org_id.clone();
                        let postgres_id = postgres_id.clone();
                        async move {
                            let resp = client
                                .postgres_service_get(&org_id, &postgres_id)
                                .await?;
                            let svc = resp
                                .result
                                .ok_or("postgres get returned no result")?;
                            if svc
                                .state
                                .as_ref()
                                .is_some_and(|state| state.to_string() == "running")
                            {
                                Ok(Some(()))
                            } else {
                                Ok(None)
                            }
                        }
                    })
                    .await?;
                    Ok(())
                }
            })
            .await?;

        // Retry create until the primary's first backup lands (400 "no backups, yet").
        // Do not wait for `running` (can exceed 30m): verify create/list/get shape and
        // delete while still provisioning. The replica must be deleted before the
        // primary; `register_postgres_replica` guarantees that order on failure too.
        log_phase("Read Replica");

        let replica_tags = {
            let mut t = ctx.postgres_run_tags();
            t.push(ResourceTagsV1 {
                key: "phase".to_string(),
                value: Some("read_replica".to_string()),
            });
            t
        };

        let replica = failures
            .run(
                &ctx,
                StepKind::Blocking,
                "create postgres read replica",
                || {
                    let client = client.clone();
                    let org_id = ctx.org_id.clone();
                    let postgres_id = postgres_id.clone();
                    let body = PostgresServiceReadReplicaRequest {
                        name: ctx.postgres_replica_name(),
                        tags: Some(replica_tags.clone()),
                        pg_bouncer_config: None,
                        pg_config: None,
                    };
                    let timeout = ctx.steady_state_timeout;
                    let interval = ctx.poll_interval;
                    async move {
                        let resp = retry_api_call(
                            "create postgres read replica",
                            timeout,
                            interval,
                            || {
                                let client = client.clone();
                                let org_id = org_id.clone();
                                let postgres_id = postgres_id.clone();
                                let body = body.clone();
                                async move {
                                    client
                                        .postgres_instance_create_read_replica(
                                            &org_id,
                                            &postgres_id,
                                            &body,
                                        )
                                        .await
                                }
                            },
                            is_no_backups_yet_error,
                        )
                        .await?;
                        resp.result.ok_or_else(|| {
                            "postgres read replica create returned no result".into()
                        })
                    }
                },
            )
            .await?
            .expect("blocking steps always return a value");

        let replica_id = replica
            .id
            .ok_or("postgres read replica create returned no id")?
            .to_string();
        eprintln!("postgres_replica_id: <redacted>");
        cleanup.register_postgres_replica(replica_id.clone());

        let replica_is_primary_on_create = replica.is_primary;
        let replica_name_on_create = replica.name.clone().unwrap_or_default();
        let replica_state_on_create = replica
            .state
            .as_ref()
            .map(ToString::to_string)
            .unwrap_or_default();
        let expected_replica_name = ctx.postgres_replica_name();
        failures
            .run(
                &ctx,
                StepKind::NonBlocking,
                "verify replica create response shape",
                || async move {
                    if replica_is_primary_on_create != Some(false) {
                        return Err(format!(
                            "expected replica `{replica_name_on_create}` to have isPrimary=false on create response"
                        )
                        .into());
                    }
                    if replica_name_on_create != expected_replica_name {
                        return Err(format!(
                            "replica name `{replica_name_on_create}` did not match expected `{expected_replica_name}`"
                        )
                        .into());
                    }
                    if replica_state_on_create.is_empty() {
                        return Err(
                            "replica create response returned empty state".into(),
                        );
                    }
                    Ok(())
                },
            )
            .await?;

        failures
            .run(
                &ctx,
                StepKind::NonBlocking,
                "verify replica appears in postgres_service_get_list alongside primary",
                || {
                    let client = client.clone();
                    let org_id = ctx.org_id.clone();
                    let primary_id = postgres_id.clone();
                    let replica_id = replica_id.clone();
                    async move {
                        let resp = client.postgres_service_get_list(&org_id).await?;
                        let services = resp
                            .result
                            .ok_or("postgres list returned no result")?;
                        let primary_seen = services
                            .iter()
                            .any(|s| s.id.is_some_and(|id| id.to_string() == primary_id));
                        let replica_entry = services
                            .iter()
                            .find(|s| s.id.is_some_and(|id| id.to_string() == replica_id));
                        if !primary_seen {
                            return Err(
                                "primary postgres service no longer visible in list after replica create"
                                    .into(),
                            );
                        }
                        let Some(replica_entry) = replica_entry else {
                            return Err(
                                "created read replica was not visible in postgres_service_get_list"
                                    .into(),
                            );
                        };
                        if replica_entry.is_primary != Some(false) {
                            return Err(
                                "replica entry in list reported isPrimary=true".into(),
                            );
                        }
                        Ok(())
                    }
                },
            )
            .await?;

        failures
            .run(
                &ctx,
                StepKind::NonBlocking,
                "verify postgres_service_get on replica returns expected primary reference",
                || {
                    let client = client.clone();
                    let org_id = ctx.org_id.clone();
                    let replica_id = replica_id.clone();
                    let expected_provider = ctx.provider.clone();
                    let expected_region = ctx.region.clone();
                    async move {
                        let resp = client
                            .postgres_service_get(&org_id, &replica_id)
                            .await?;
                        let svc = resp
                            .result
                            .ok_or("postgres replica get returned no result")?;
                        if svc.is_primary != Some(false) {
                            return Err(
                                "GET on replica id did not return isPrimary=false".into(),
                            );
                        }
                        // Provider and region are inherited from the primary.
                        let provider = svc
                            .provider
                            .as_ref()
                            .map(ToString::to_string)
                            .unwrap_or_default();
                        if provider != expected_provider {
                            return Err(format!(
                                "replica provider `{provider}` did not match primary `{expected_provider}`"
                            )
                            .into());
                        }
                        let region = svc.region.clone().unwrap_or_default();
                        if region != expected_region {
                            return Err(format!(
                                "replica region `{region}` did not match primary `{expected_region}`"
                            )
                            .into());
                        }
                        Ok(())
                    }
                },
            )
            .await?;

        failures
            .run(
                &ctx,
                StepKind::Blocking,
                "delete postgres read replica before primary",
                || {
                    let client = client.clone();
                    let org_id = ctx.org_id.clone();
                    let replica_id = replica_id.clone();
                    async move {
                        client
                            .postgres_service_delete(&org_id, &replica_id)
                            .await?;
                        Ok(())
                    }
                },
            )
            .await?;

        failures
            .run(
                &ctx,
                StepKind::Blocking,
                "confirm postgres read replica is gone after delete",
                || {
                    let client = client.clone();
                    let org_id = ctx.org_id.clone();
                    let replica_id = replica_id.clone();
                    let timeout = ctx.delete_timeout;
                    let interval = ctx.poll_interval;
                    async move {
                        poll_until("postgres replica deletion", timeout, interval, || {
                            let client = client.clone();
                            let org_id = org_id.clone();
                            let replica_id = replica_id.clone();
                            async move {
                                match client
                                    .postgres_service_get(&org_id, &replica_id)
                                    .await
                                {
                                    Ok(_) => Ok(None),
                                    Err(clickhouse_cloud_api::Error::Api {
                                        status: 404, ..
                                    }) => Ok(Some(())),
                                    Err(e) => {
                                        let message = e.to_string();
                                        if message.contains("404")
                                            || message.contains("not found")
                                        {
                                            Ok(Some(()))
                                        } else {
                                            Err(e.into())
                                        }
                                    }
                                }
                            }
                        })
                        .await?;
                        Ok(())
                    }
                },
            )
            .await?;
        cleanup.unregister_postgres_replica(&replica_id);

        // AWS-only and opt-in (requires org enablement; takes 5–10 min). Deleting the
        // service also cleans up an endpoint left behind by a failed step.
        if ctx.provider == "aws"
            && env::var("CLICKHOUSE_CLOUD_POSTGRES_PRIVATE_ENDPOINT")
                .ok()
                .filter(|s| !s.is_empty())
                .is_some()
        {
            log_phase("Private endpoint");
            failures
                .run(
                    &ctx,
                    StepKind::NonBlocking,
                    "get postgres private endpoint before create is 404",
                    || {
                        let client = client.clone();
                        let org_id = ctx.org_id.clone();
                        let postgres_id = postgres_id.clone();
                        async move {
                            match client
                                .postgres_private_endpoint_get(&org_id, &postgres_id)
                                .await
                            {
                                Err(clickhouse_cloud_api::Error::Api { status: 404, .. }) => Ok(()),
                                Err(error) => Err(error.into()),
                                Ok(_) => Err("private endpoint exists before create".into()),
                            }
                        }
                    },
                )
                .await?;

            let created = failures
                .run(
                    &ctx,
                    StepKind::NonBlocking,
                    "create postgres private endpoint",
                    || {
                        let client = client.clone();
                        let org_id = ctx.org_id.clone();
                        let postgres_id = postgres_id.clone();
                        async move {
                            let resp = client
                                .postgres_private_endpoint_post(
                                    &org_id,
                                    &postgres_id,
                                    &PostgresPrivateEndpointPostRequest::default(),
                                )
                                .await?;
                            resp.result
                                .ok_or_else(|| "private endpoint create returned no result".into())
                        }
                    },
                )
                .await?;

            if created.is_some() {
                failures
                    .run(
                        &ctx,
                        StepKind::NonBlocking,
                        "wait for postgres private endpoint available",
                        || {
                            let client = client.clone();
                            let org_id = ctx.org_id.clone();
                            let postgres_id = postgres_id.clone();
                            let timeout = ctx.create_timeout;
                            let interval = ctx.poll_interval;
                            async move {
                                let endpoint = poll_until(
                                    "postgres private endpoint available",
                                    timeout,
                                    interval,
                                    || {
                                        let client = client.clone();
                                        let org_id = org_id.clone();
                                        let postgres_id = postgres_id.clone();
                                        async move {
                                            let endpoint = client
                                                .postgres_private_endpoint_get(
                                                    &org_id,
                                                    &postgres_id,
                                                )
                                                .await?
                                                .result
                                                .ok_or("private endpoint get returned no result")?;
                                            Ok((endpoint.state.as_deref() == Some("available"))
                                                .then_some(endpoint))
                                        }
                                    },
                                )
                                .await?;
                                if endpoint.endpoint_service_name.is_none() {
                                    return Err(
                                        "available private endpoint has no endpointServiceName"
                                            .into(),
                                    );
                                }
                                Ok(())
                            }
                        },
                    )
                    .await?;

                failures
                    .run(
                        &ctx,
                        StepKind::NonBlocking,
                        "patch postgres private endpoint lists",
                        || {
                            let client = client.clone();
                            let org_id = ctx.org_id.clone();
                            let postgres_id = postgres_id.clone();
                            async move {
                                // Empty lists require no real VPC endpoint or cross-region enablement.
                                let body = PostgresPrivateEndpointPatchRequest {
                                    allowed_vpc_endpoints: Some(vec![]),
                                    supported_regions: Some(vec![]),
                                };
                                let endpoint = client
                                    .postgres_private_endpoint_patch(&org_id, &postgres_id, &body)
                                    .await?
                                    .result
                                    .ok_or("private endpoint patch returned no result")?;
                                if !endpoint
                                    .allowed_vpc_endpoints
                                    .unwrap_or_default()
                                    .is_empty()
                                {
                                    return Err(
                                        "allowedVpcEndpoints not empty after patch".into()
                                    );
                                }
                                Ok(())
                            }
                        },
                    )
                    .await?;

                failures
                    .run(
                        &ctx,
                        StepKind::NonBlocking,
                        "delete postgres private endpoint",
                        || {
                            let client = client.clone();
                            let org_id = ctx.org_id.clone();
                            let postgres_id = postgres_id.clone();
                            async move {
                                client
                                    .postgres_private_endpoint_delete(&org_id, &postgres_id)
                                    .await?;
                                Ok(())
                            }
                        },
                    )
                    .await?;
            }
        }

        // Data API is off on a fresh service (404), or returns 403 when the org
        // does not have the Data API feature enabled. Keep this check read-only
        // so it stays non-destructive and needs no live JWKS provider.
        log_phase("Data API");
        failures
            .run(
                &ctx,
                StepKind::NonBlocking,
                "get postgres data api before enabling is 404",
                || {
                    let client = client.clone();
                    let org_id = ctx.org_id.clone();
                    let postgres_id = postgres_id.clone();
                    async move {
                        match client.postgres_data_api_get(&org_id, &postgres_id).await {
                            Err(clickhouse_cloud_api::Error::Api { status: 404, .. }) => Ok(()),
                            Err(clickhouse_cloud_api::Error::Api {
                                status: 403,
                                message,
                            }) => {
                                eprintln!(
                                    "  expected 403 (Data API feature not enabled for org?): {message}"
                                );
                                Ok(())
                            }
                            Err(error) => Err(error.into()),
                            Ok(_) => Err("data API exists before being turned on".into()),
                        }
                    }
                },
            )
            .await?;

        log_phase("MCP access");
        failures
            .run(
                &ctx,
                StepKind::NonBlocking,
                "toggle postgres mcpEnabled and restore it",
                || postgres_mcp_enabled_round_trip(&client, &ctx.org_id, &postgres_id),
            )
            .await?;

        // Providers are removed with the service, so a failed step leaves nothing
        // behind once the registered service is cleaned up.
        log_phase("JWT Providers");
        failures
            .run(
                &ctx,
                StepKind::NonBlocking,
                "postgres JWT provider create/get/list/patch/delete",
                || postgres_jwt_provider_lifecycle(&client, &ctx.org_id, &postgres_id),
            )
            .await?;

        log_phase("Delete");
        failures
            .run(&ctx, StepKind::Blocking, "delete postgres service", || {
                let client = client.clone();
                let org_id = ctx.org_id.clone();
                let postgres_id = postgres_id.clone();
                async move {
                    client.postgres_service_delete(&org_id, &postgres_id).await?;
                    Ok(())
                }
            })
            .await?;

        failures
            .run(
                &ctx,
                StepKind::Blocking,
                "confirm postgres service is gone after delete",
                || {
                    let client = client.clone();
                    let org_id = ctx.org_id.clone();
                    let postgres_id = postgres_id.clone();
                    let timeout = ctx.delete_timeout;
                    let interval = ctx.poll_interval;
                    async move {
                        poll_until("postgres deletion", timeout, interval, || {
                            let client = client.clone();
                            let org_id = org_id.clone();
                            let postgres_id = postgres_id.clone();
                            async move {
                                match client
                                    .postgres_service_get(&org_id, &postgres_id)
                                    .await
                                {
                                    Ok(_) => Ok(None),
                                    Err(clickhouse_cloud_api::Error::Api {
                                        status: 404, ..
                                    }) => Ok(Some(())),
                                    Err(e) => {
                                        let message = e.to_string();
                                        if message.contains("404")
                                            || message.contains("not found")
                                        {
                                            Ok(Some(()))
                                        } else {
                                            Err(e.into())
                                        }
                                    }
                                }
                            }
                        })
                        .await?;
                        Ok(())
                    }
                },
            )
            .await?;
        cleanup.unregister_postgres(&postgres_id);

        failures.finish()
    }
    .await;

    let cleanup_result = cleanup
        .cleanup(
            &client,
            &ctx.org_id,
            ctx.delete_timeout,
            ctx.poll_interval,
            None,
        )
        .await;

    match (test_result, cleanup_result) {
        (Ok(()), Ok(())) => Ok(()),
        (Err(error), Ok(())) => Err(error),
        (Ok(()), Err(cleanup_error)) => Err(cleanup_error.into()),
        (Err(error), Err(cleanup_error)) => {
            Err(format!("{error}\ncleanup failed:\n{cleanup_error}").into())
        }
    }
}

/// Flips `mcpEnabled` through PATCH and restores the original value.
async fn postgres_mcp_enabled_round_trip(
    client: &clickhouse_cloud_api::Client,
    org: &str,
    postgres_id: &str,
) -> TestResult<()> {
    let original = client
        .postgres_service_get(org, postgres_id)
        .await?
        .result
        .ok_or("postgres get returned no result")?
        .mcp_enabled
        .ok_or("postgres get returned no mcpEnabled")?;
    for value in [!original, original] {
        let body = PostgresServicePatchRequest {
            mcp_enabled: Some(value),
            ..Default::default()
        };
        let patched = client
            .postgres_service_patch(org, postgres_id, &body)
            .await?
            .result
            .ok_or("postgres patch returned no result")?;
        if patched.mcp_enabled != Some(value) {
            return Err(format!(
                "postgres patch reported mcpEnabled {:?}, expected {value}",
                patched.mcp_enabled
            )
            .into());
        }
    }
    Ok(())
}

/// Stable public RS256 JWKS validated by the server on create and on URL change;
/// paired with Google's matching issuer even though no token is presented.
const PG_JWT_PROVIDER_JWKS_URL: &str = "https://www.googleapis.com/oauth2/v3/certs";
const PG_JWT_PROVIDER_ISSUER: &str = "https://accounts.google.com";

fn assert_postgres_jwt_provider(
    provider: &PostgresJwtProvider,
    id: &str,
    audience: &str,
    subjects: Option<&PostgresJwtProviderSubjects>,
) -> TestResult<()> {
    if provider.id.map(|id| id.to_string()).as_deref() != Some(id)
        || provider.issuer.as_deref() != Some(PG_JWT_PROVIDER_ISSUER)
        || provider.audience.as_deref() != Some(audience)
        || provider.jwks_url.as_deref() != Some(PG_JWT_PROVIDER_JWKS_URL)
        || provider.subjects.as_ref() != subjects
        || provider.created_at.is_none()
    {
        return Err(format!(
            "postgres JWT provider did not preserve its configuration: {provider:?}"
        )
        .into());
    }
    Ok(())
}

async fn postgres_jwt_provider_lifecycle(
    client: &clickhouse_cloud_api::Client,
    org: &str,
    postgres_id: &str,
) -> TestResult<()> {
    match client
        .postgres_jwt_provider_get_list(org, postgres_id)
        .await
    {
        Ok(listed) => {
            if !listed.result.unwrap_or_default().is_empty() {
                return Err("new postgres service already has JWT providers".into());
            }
        }
        Err(clickhouse_cloud_api::Error::Api {
            status: 403,
            message,
        }) => {
            eprintln!("  expected 403 (JWT providers not enabled for org?): {message}");
            return Ok(());
        }
        Err(error) => return Err(error.into()),
    }

    let create = PostgresJwtProviderPostRequest {
        issuer: PG_JWT_PROVIDER_ISSUER.to_string(),
        audience: postgres_id.to_string(),
        jwks_url: PG_JWT_PROVIDER_JWKS_URL.to_string(),
        subjects: None,
    };
    let created = client
        .postgres_jwt_provider_post(org, postgres_id, &create)
        .await?
        .result
        .ok_or("postgres JWT provider create returned no result")?;
    let id = created
        .id
        .ok_or("postgres JWT provider create returned no id")?
        .to_string();

    let steps = async {
        assert_postgres_jwt_provider(&created, &id, postgres_id, None)?;
        let fetched = client
            .postgres_jwt_provider_get(org, postgres_id, &id)
            .await?
            .result
            .ok_or("postgres JWT provider get returned no result")?;
        assert_postgres_jwt_provider(&fetched, &id, postgres_id, None)?;

        let audience = "clickhousectl-integration";
        let subjects = PostgresJwtProviderSubjects::from([(
            "clickhousectl-integration".to_string(),
            "chpg_jwt".to_string(),
        )]);
        let body = PostgresJwtProviderPatchRequest {
            audience: Some(audience.to_string()),
            jwks_url: None,
            subjects: Some(Some(subjects.clone())),
        };
        let patched = client
            .postgres_jwt_provider_patch(org, postgres_id, &id, &body)
            .await?
            .result
            .ok_or("postgres JWT provider patch returned no result")?;
        assert_postgres_jwt_provider(&patched, &id, audience, Some(&subjects))?;
        let listed = client
            .postgres_jwt_provider_get_list(org, postgres_id)
            .await?
            .result
            .ok_or("postgres JWT provider list returned no result")?;
        let item = listed
            .iter()
            .find(|provider| provider.id.map(|v| v.to_string()).as_deref() == Some(id.as_str()))
            .ok_or("postgres JWT provider list omitted the created provider")?;
        assert_postgres_jwt_provider(item, &id, audience, Some(&subjects))?;

        // `subjects: null` removes the map and leaves the other fields unchanged.
        let body = PostgresJwtProviderPatchRequest {
            subjects: Some(None),
            ..Default::default()
        };
        let cleared = client
            .postgres_jwt_provider_patch(org, postgres_id, &id, &body)
            .await?
            .result
            .ok_or("postgres JWT provider patch returned no result")?;
        assert_postgres_jwt_provider(&cleared, &id, audience, None)?;
        TestResult::Ok(())
    }
    .await;
    if let Err(error) = steps {
        let _ = client
            .postgres_jwt_provider_delete(org, postgres_id, &id)
            .await;
        return Err(error);
    }

    client
        .postgres_jwt_provider_delete(org, postgres_id, &id)
        .await?;
    match client
        .postgres_jwt_provider_get(org, postgres_id, &id)
        .await
    {
        Err(clickhouse_cloud_api::Error::Api { status: 404, .. }) => {}
        other => {
            return Err(format!(
                "expected 404 after postgres JWT provider deletion, got {other:?}"
            )
            .into());
        }
    }
    let remaining = client
        .postgres_jwt_provider_get_list(org, postgres_id)
        .await?
        .result
        .ok_or("postgres JWT provider list after delete returned no result")?;
    if remaining
        .iter()
        .any(|provider| provider.id.map(|v| v.to_string()).as_deref() == Some(id.as_str()))
    {
        return Err("postgres JWT provider list still includes the deleted provider".into());
    }
    Ok(())
}

// GET returns numeric `pgConfig` values as strings while PATCH accepts numbers.
fn pg_config_value_as_i64(value: &serde_json::Value) -> Option<i64> {
    match value {
        serde_json::Value::Number(n) => n.as_i64(),
        serde_json::Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
}

fn filters_match_tags(filters: &[String], tags: &[ResourceTagsV1Response]) -> bool {
    filters.iter().all(|filter| {
        let Some(expr) = filter.strip_prefix("tag:") else {
            return true;
        };
        let Some((key, value)) = expr.split_once('=') else {
            return tags.iter().any(|t| t.key.as_deref() == Some(expr));
        };
        tags.iter()
            .any(|t| t.key.as_deref() == Some(key) && t.value.as_deref() == Some(value))
    })
}

/// Match only the "primary has no backups yet" 400 from read-replica create
/// so unrelated validation 400s fail fast instead of retrying.
fn is_no_backups_yet_error(error: &clickhouse_cloud_api::Error) -> bool {
    match error {
        clickhouse_cloud_api::Error::Api {
            status: 400,
            message,
        } => {
            let lower = message.to_ascii_lowercase();
            lower.contains("no backups") || lower.contains("not ready for read replicas")
        }
        _ => false,
    }
}

// Uses raw reqwest so body shapes `PostgresInstanceConfig` cannot represent
// (omitted `pgBouncerConfig`, explicit nulls) are sent verbatim to PATCH/POST.
async fn run_pg_config_probe(org_id: &str, postgres_id: &str) -> TestResult<()> {
    let key = required_env("CLICKHOUSE_CLOUD_API_KEY")?;
    let secret = required_env("CLICKHOUSE_CLOUD_API_SECRET")?;
    let base_url = env::var("CLICKHOUSE_CLOUD_API_BASE_URL")
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "https://api.clickhouse.cloud".to_string())
        .trim_end_matches('/')
        .to_string();
    let url = format!("{base_url}/v1/organizations/{org_id}/postgres/{postgres_id}/config");

    let valid_pg_config = json!({ "max_connections": 200 });
    let scenarios: Vec<(&str, serde_json::Value)> = vec![
        (
            "1: pgConfig only (omit pgBouncerConfig)",
            json!({ "pgConfig": valid_pg_config }),
        ),
        (
            "2: pgConfig + pgBouncerConfig: {}",
            json!({ "pgConfig": valid_pg_config, "pgBouncerConfig": {} }),
        ),
        (
            "3: pgConfig + pgBouncerConfig: null",
            json!({ "pgConfig": valid_pg_config, "pgBouncerConfig": null }),
        ),
        (
            "4: pgBouncerConfig only (omit pgConfig)",
            json!({ "pgBouncerConfig": { "default_pool_size": "10" } }),
        ),
        (
            "5: pgConfig single-field partial",
            json!({ "pgConfig": { "max_connections": 200 } }),
        ),
        (
            "6: pgConfig single-field explicit null",
            json!({ "pgConfig": { "max_connections": null } }),
        ),
    ];

    let http = reqwest::Client::new();
    let mut rows: Vec<(String, String, u16, String)> = Vec::new();

    for method in [reqwest::Method::PATCH, reqwest::Method::POST] {
        for (label, body) in &scenarios {
            let resp = http
                .request(method.clone(), &url)
                .basic_auth(&key, Some(&secret))
                .json(body)
                .send()
                .await
                .map_err(|e| format!("{method} {label}: {e}"))?;
            let status = resp.status().as_u16();
            let text = resp.text().await.unwrap_or_default();
            let snippet: String = text
                .chars()
                .take(180)
                .collect::<String>()
                .replace('\n', " ");
            rows.push((method.to_string(), label.to_string(), status, snippet));
        }
    }

    eprintln!("\n## Postgres config behaviour matrix\n");
    eprintln!("| Method | Body shape | Status | Response (≤180 chars) |");
    eprintln!("|--------|------------|--------|------------------------|");
    for (method, label, status, snippet) in &rows {
        eprintln!("| {method} | {label} | {status} | `{snippet}` |");
    }
    eprintln!();
    Ok(())
}

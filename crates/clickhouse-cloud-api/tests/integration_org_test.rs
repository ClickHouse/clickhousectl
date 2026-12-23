mod common;

use clickhouse_cloud_api::models::*;
use common::support::*;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Org-scoped live integration suite (members, invitations, roles, activity,
/// observability, BYOC read-only checks, and OpenAPI keys) without provisioning a service.
#[tokio::test]
#[ignore = "requires live ClickHouse Cloud credentials and a secondary user fixture"]
async fn cloud_org_lifecycle() -> TestResult<()> {
    let ctx = TestContext::from_env()?;
    let client = create_client()?;
    let mut cleanup = CleanupRegistry::default();

    let test_result = async {
        log_run_header("cloud_org_lifecycle", &ctx);
        let mut failures = FailureRecorder::default();

        log_phase("Org Access");
        let org = failures
            .run(&ctx, StepKind::Blocking, "verify org access", || {
                let client = client.clone();
                let org_id = ctx.org_id.clone();
                async move {
                    let resp = client.organization_get(&org_id).await?;
                    resp.result
                        .ok_or_else(|| "org get returned no result".into())
                }
            })
            .await?
            .expect("blocking steps always return a value");
        assert_eq!(field_string(org.id), ctx.org_id);
        // BYOC infrastructure is a pre-existing org fixture; read steps skip if absent.
        let byoc_infrastructure_id = org
            .byoc_config
            .as_deref()
            .and_then(|configs| configs.iter().find_map(|config| config.id.clone()));

        log_phase("Whoami");
        let whoami = failures
            .run(&ctx, StepKind::NonBlocking, "resolve caller identity", || {
                let client = client.clone();
                async move {
                    let resp = client.whoami_get().await?;
                    resp.result
                        .ok_or_else(|| "whoami returned no result".into())
                }
            })
            .await?;
        if let Some(whoami) = whoami {
            let Whoami::WhoamiApiKey(key) = &whoami else {
                panic!("API key caller resolved to a non-key identity: {whoami}");
            };
            assert_eq!(field_string(key.organization_id), ctx.org_id);
            assert!(
                key.key_id.as_deref().is_some_and(|id| !id.is_empty()),
                "whoami API key identity carried no keyId"
            );
        }

        log_phase("Notification Types");
        failures
            .run(&ctx, StepKind::NonBlocking, "list notification types", || {
                let client = client.clone();
                let org_id = ctx.org_id.clone();
                async move {
                    let resp = client.notification_types_get_list(&org_id).await?;
                    let types = resp
                        .result
                        .ok_or("notification types returned no result")?;
                    for notification_type in &types {
                        if notification_type
                            .name
                            .as_deref()
                            .is_none_or(|name| name.is_empty())
                        {
                            return Err(
                                format!("notification type without a name: {notification_type:?}")
                                    .into(),
                            );
                        }
                    }
                    eprintln!("  {} notification types", types.len());
                    Ok(())
                }
            })
            .await?;

        failures
            .run(&ctx, StepKind::NonBlocking, "list notifications", || {
                let client = client.clone();
                let org_id = ctx.org_id.clone();
                async move {
                    let page = client.notification_get_list(
                        &org_id, Some(1), None, None, None, None, None, None, None,
                    ).await?;
                    let notifications = page.result.ok_or("notifications returned no result")?;
                    if notifications.len() > 1 {
                        return Err("notification page exceeded requested limit".into());
                    }
                    if let Some(cursor) = page.next_cursor {
                        let next = client.notification_get_list(
                            &org_id, Some(1), Some(&cursor), None, None, None, None, None, None,
                        ).await?;
                        next.result.ok_or("next notification page returned no result")?;
                    }
                    Ok(())
                }
            })
            .await?;

        // Read-only: toggling a public preview mutates org-wide behavior.
        log_phase("Public Previews");
        failures
            .run(&ctx, StepKind::NonBlocking, "list organization previews", || {
                let client = client.clone();
                let org_id = ctx.org_id.clone();
                async move {
                    let resp = client.organization_public_previews_get_list(&org_id).await?;
                    let previews = resp.result.ok_or("previews returned no result")?;
                    if let Some(preview) = previews
                        .iter()
                        .find(|preview| preview.id.as_deref().is_none_or(str::is_empty))
                    {
                        return Err(format!("preview without an id: {preview:?}").into());
                    }
                    eprintln!("  {} preview features", previews.len());
                    Ok(())
                }
            })
            .await?;

        // `member_delete` is intentionally omitted so the secondary user fixture stays in the org.
        log_phase("Members");
        let secondary_user_id = ctx.secondary_user_id()?.to_string();

        let members = failures
            .run(&ctx, StepKind::NonBlocking, "list org members", || {
                let client = client.clone();
                let org_id = ctx.org_id.clone();
                async move {
                    let resp = client.member_get_list(&org_id).await?;
                    resp.result
                        .ok_or_else(|| "member list returned no result".into())
                }
            })
            .await?;

        if let Some(members) = members.as_ref() {
            let secondary_present = members
                .iter()
                .any(|m| m.user_id.as_deref() == Some(secondary_user_id.as_str()));
            assert!(
                secondary_present,
                "member list did not include configured secondary user"
            );
            let distinct_users = members
                .iter()
                .filter_map(|m| m.user_id.as_deref())
                .collect::<std::collections::HashSet<_>>();
            assert!(
                distinct_users.len() >= 2,
                "member list contained fewer than two users; expected primary + secondary"
            );
        }

        let secondary_member = failures
            .run(&ctx, StepKind::NonBlocking, "get secondary member", || {
                let client = client.clone();
                let org_id = ctx.org_id.clone();
                let user_id = secondary_user_id.clone();
                async move {
                    let resp = client.member_get(&org_id, &user_id).await?;
                    resp.result
                        .ok_or_else(|| "member get returned no result".into())
                }
            })
            .await?;

        // Read-only: the API key has no member of its own and we don't mutate the secondary user's settings.
        failures
            .run(
                &ctx,
                StepKind::NonBlocking,
                "list secondary member notification settings",
                || {
                    let client = client.clone();
                    let org_id = ctx.org_id.clone();
                    let user_id = secondary_user_id.clone();
                    async move {
                        let page = client
                            .member_notification_settings_get_list(
                                &org_id, &user_id, Some(1), None, None, None, None,
                            )
                            .await?;
                        let settings = page
                            .result
                            .ok_or("notification settings returned no result")?;
                        if settings.len() > 1 {
                            return Err("notification settings page exceeded requested limit".into());
                        }
                        if let Some(cursor) = page.next_cursor {
                            client
                                .member_notification_settings_get_list(
                                    &org_id, &user_id, Some(1), Some(&cursor), None, None, None,
                                )
                                .await?
                                .result
                                .ok_or("next notification settings page returned no result")?;
                        }
                        Ok(())
                    }
                },
            )
            .await?;

        if let Some(secondary_member) = secondary_member {
            assert_eq!(
                secondary_member.user_id.as_deref(),
                Some(secondary_user_id.as_str())
            );
            assert!(
                secondary_member
                    .email
                    .as_deref()
                    .is_some_and(|email| !email.is_empty()),
                "secondary member email was absent or empty"
            );

            // Orgs migrated to Custom Roles reject the legacy `role` enum on PATCH;
            // round-trip `assignedRoleIds` instead.
            let original_role_ids: Vec<String> = secondary_member
                .assigned_roles
                .iter()
                .flatten()
                .map(|ar| field_string(ar.role_id))
                .collect();

            let org_roles = failures
                .run(
                    &ctx,
                    StepKind::NonBlocking,
                    "list org roles for member round-trip",
                    || {
                        let client = client.clone();
                        let org_id = ctx.org_id.clone();
                        async move {
                            list_all_org_roles(&client, &org_id, None).await
                        }
                    },
                )
                .await?;

            if let Some(org_roles) = org_roles {
                let originals: std::collections::HashSet<&str> =
                    original_role_ids.iter().map(|s| s.as_str()).collect();
                let candidate_extra = org_roles
                    .iter()
                    .filter_map(|r| r.id.clone())
                    .find(|id| !originals.contains(id.as_str()));

                let target_role_ids: Option<Vec<String>> = match candidate_extra {
                    Some(extra) => Some(vec![extra]),
                    None if !original_role_ids.is_empty() => Some(Vec::new()),
                    None => None,
                };

                if let Some(target_role_ids) = target_role_ids {
                    cleanup.register_member_role_restore(
                        secondary_user_id.clone(),
                        original_role_ids.clone(),
                    );

                    eprintln!(
                        "  member assignedRoleIds round-trip: {:?} -> {:?} -> {:?}",
                        original_role_ids, target_role_ids, original_role_ids,
                    );

                    // PATCH can echo pre-change state due to eventual consistency;
                    // poll GET below to verify propagation.
                    let target_for_patch = target_role_ids.clone();
                    failures
                        .run(
                            &ctx,
                            StepKind::NonBlocking,
                            "flip secondary member assignedRoleIds",
                            || {
                                let client = client.clone();
                                let org_id = ctx.org_id.clone();
                                let user_id = secondary_user_id.clone();
                                let body = MemberPatchRequest {
                                    assigned_role_ids: Some(target_for_patch.clone()),
                                    #[cfg(feature = "deprecated-fields")]
                                    role: None,
                                };
                                async move {
                                    let resp = client
                                        .member_update(&org_id, &user_id, &body)
                                        .await?;
                                    if resp.result.is_none() {
                                        return Err(
                                            "member update returned no result".into(),
                                        );
                                    }
                                    Ok(())
                                }
                            },
                        )
                        .await?;

                    let target_for_get = target_role_ids.clone();
                    failures
                        .run(
                            &ctx,
                            StepKind::NonBlocking,
                            "verify flipped assignedRoleIds via GET",
                            || {
                                let client = client.clone();
                                let org_id = ctx.org_id.clone();
                                let user_id = secondary_user_id.clone();
                                let want: std::collections::HashSet<String> =
                                    target_for_get.into_iter().collect();
                                let interval = ctx.poll_interval;
                                async move {
                                    poll_until(
                                        "member assignedRoleIds reflects flip",
                                        std::time::Duration::from_secs(30),
                                        interval,
                                        || {
                                            let client = client.clone();
                                            let org_id = org_id.clone();
                                            let user_id = user_id.clone();
                                            let want = want.clone();
                                            async move {
                                                let resp = client
                                                    .member_get(&org_id, &user_id)
                                                    .await?;
                                                let member = resp.result.ok_or(
                                                    "member get returned no result",
                                                )?;
                                                let got: std::collections::HashSet<String> =
                                                    member
                                                        .assigned_roles
                                                        .iter()
                                                        .flatten()
                                                        .map(|ar| field_string(ar.role_id))
                                                        .collect();
                                                if got == want {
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

                    let original_for_restore = original_role_ids.clone();
                    failures
                        .run(
                            &ctx,
                            StepKind::NonBlocking,
                            "restore secondary member assignedRoleIds",
                            || {
                                let client = client.clone();
                                let org_id = ctx.org_id.clone();
                                let user_id = secondary_user_id.clone();
                                let want_ids = original_for_restore.clone();
                                let body = MemberPatchRequest {
                                    assigned_role_ids: Some(want_ids.clone()),
                                    #[cfg(feature = "deprecated-fields")]
                                    role: None,
                                };
                                let interval = ctx.poll_interval;
                                async move {
                                    let resp = client
                                        .member_update(&org_id, &user_id, &body)
                                        .await?;
                                    if resp.result.is_none() {
                                        return Err(
                                            "member restore returned no result".into(),
                                        );
                                    }
                                    let want: std::collections::HashSet<String> =
                                        want_ids.into_iter().collect();
                                    poll_until(
                                        "member assignedRoleIds reflects restore",
                                        std::time::Duration::from_secs(30),
                                        interval,
                                        || {
                                            let client = client.clone();
                                            let org_id = org_id.clone();
                                            let user_id = user_id.clone();
                                            let want = want.clone();
                                            async move {
                                                let resp = client
                                                    .member_get(&org_id, &user_id)
                                                    .await?;
                                                let member = resp.result.ok_or(
                                                    "member get returned no result",
                                                )?;
                                                let got: std::collections::HashSet<String> =
                                                    member
                                                        .assigned_roles
                                                        .iter()
                                                        .flatten()
                                                        .map(|ar| field_string(ar.role_id))
                                                        .collect();
                                                if got == want {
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
                    cleanup.unregister_member_role_restore(&secondary_user_id);
                } else {
                    eprintln!(
                        "  SKIP assignedRoleIds round-trip: org has no role distinct \
                         from the secondary user's current assignments and the user \
                         has no roles to drop"
                    );
                }
            }
        }

        // Uses a catch-all alias keyed by `run_id` so concurrent CI runs don't collide.
        // Invitation acceptance is UI-only and not exercised here.
        log_phase("Invitations");
        let invitation_email = format!(
            "alasdair.brown+clickhousectl_{}@clickhouse.com",
            ctx.run_id
        );
        let invitation_email_for_assert = invitation_email.clone();

        let invitation = failures
            .run(&ctx, StepKind::NonBlocking, "create invitation", || {
                let client = client.clone();
                let org_id = ctx.org_id.clone();
                let body = InvitationPostRequest {
                    email: invitation_email.clone(),
                    #[cfg(feature = "deprecated-fields")]
                    role: Some(InvitationPostRequestRole::Developer),
                    assigned_role_ids: Some(vec![]),
                };
                async move {
                    let resp = client.invitation_create(&org_id, &body).await?;
                    resp.result
                        .ok_or_else(|| "invitation create returned no result".into())
                }
            })
            .await?;

        if let Some(invitation) = invitation {
            let invitation_id = field_string(invitation.id);
            cleanup.register_invitation(invitation_id.clone());
            assert_eq!(
                invitation.email.as_deref(),
                Some(invitation_email_for_assert.as_str()),
                "invitation create echoed unexpected email"
            );
            #[cfg(feature = "deprecated-fields")]
            assert_eq!(
                invitation.role,
                Some(InvitationRole::Developer),
                "invitation create echoed unexpected role"
            );

            let invitation_id_for_list = invitation_id.clone();
            failures
                .run(
                    &ctx,
                    StepKind::NonBlocking,
                    "list invitations includes new one",
                    || {
                        let client = client.clone();
                        let org_id = ctx.org_id.clone();
                        async move {
                            let resp = client.invitation_get_list(&org_id).await?;
                            let list = resp
                                .result
                                .ok_or("invitation list returned no result")?;
                            if !list
                                .iter()
                                .any(|inv| field_string(inv.id) == invitation_id_for_list)
                            {
                                return Err(format!(
                                    "invitation list did not include new invitation {invitation_id_for_list}"
                                )
                                .into());
                            }
                            Ok(())
                        }
                    },
                )
                .await?;

            let invitation_id_for_get = invitation_id.clone();
            let invitation_email_for_get = invitation_email_for_assert.clone();
            failures
                .run(&ctx, StepKind::NonBlocking, "get invitation", || {
                    let client = client.clone();
                    let org_id = ctx.org_id.clone();
                    let id = invitation_id_for_get.clone();
                    let want_email = invitation_email_for_get.clone();
                    async move {
                        let resp = client.invitation_get(&org_id, &id).await?;
                        let fetched = resp
                            .result
                            .ok_or("invitation get returned no result")?;
                        if field_string(fetched.id) != id {
                            return Err(format!(
                                "invitation get returned wrong id {:?}; wanted {id}",
                                fetched.id
                            )
                            .into());
                        }
                        if fetched.email.as_deref() != Some(want_email.as_str()) {
                            return Err(format!(
                                "invitation get returned wrong email {:?}; wanted {want_email}",
                                fetched.email
                            )
                            .into());
                        }
                        #[cfg(feature = "deprecated-fields")]
                        if fetched.role != Some(InvitationRole::Developer) {
                            return Err(format!(
                                "invitation get returned wrong role {:?}; wanted developer",
                                fetched.role
                            )
                            .into());
                        }
                        Ok(())
                    }
                })
                .await?;

            let invitation_id_for_delete = invitation_id.clone();
            let delete_result = failures
                .run(
                    &ctx,
                    StepKind::NonBlocking,
                    "cancel invitation before accept",
                    || {
                        let client = client.clone();
                        let org_id = ctx.org_id.clone();
                        let id = invitation_id_for_delete.clone();
                        async move {
                            client.invitation_delete(&org_id, &id).await?;
                            Ok(())
                        }
                    },
                )
                .await?;
            if delete_result.is_some() {
                cleanup.unregister_invitation(&invitation_id);
            }
        }

        log_phase("Org Observability");

        failures
            .run(&ctx, StepKind::NonBlocking, "organization prometheus", || {
                let client = client.clone();
                let org_id = ctx.org_id.clone();
                async move {
                    // Org prometheus returns empty when no service is emitting metrics;
                    // this suite provisions no service, so a successful call (even empty) is valid.
                    let _metrics = client.organization_prometheus_get(&org_id, None).await?;
                    Ok(())
                }
            })
            .await?;

        failures
            .run(
                &ctx,
                StepKind::NonBlocking,
                "organization private endpoint config list",
                || {
                    let client = client.clone();
                    let org_id = ctx.org_id.clone();
                    let cloud_provider = ctx.provider.clone();
                    let region_id = ctx.region.clone();
                    async move {
                        // Deprecated endpoint: requires an existing instance in the provider+region,
                        // so a "no created instances" 400 is valid in this service-less suite.
                        #[allow(deprecated)]
                        let result = client
                            .organization_private_endpoint_config_get_list(
                                &org_id,
                                &cloud_provider,
                                &region_id,
                            )
                            .await;
                        match result {
                            Ok(_) => Ok(()),
                            Err(clickhouse_cloud_api::Error::Api { status: 400, message })
                                if message.contains("no created instances") =>
                            {
                                eprintln!(
                                    "  expected 400 (no instances in region) — endpoint reachable"
                                );
                                Ok(())
                            }
                            Err(e) => Err(e.into()),
                        }
                    }
                },
            )
            .await?;

        log_phase("Regions");
        failures
            .run(&ctx, StepKind::NonBlocking, "list organization regions", || {
                let client = client.clone();
                let org_id = ctx.org_id.clone();
                let provider = ctx.provider.clone();
                let region = ctx.region.clone();
                async move {
                    // A small page size exercises the cursor; the page cap
                    // guards against a cursor that never ends.
                    let page_size = 10;
                    let mut regions = Vec::new();
                    let mut cursor: Option<String> = None;
                    for _ in 0..50 {
                        let page = client
                            .organization_regions_get_list(
                                &org_id,
                                Some(page_size),
                                cursor.as_deref(),
                            )
                            .await?;
                        let result = page.result.ok_or("regions page returned no result")?;
                        if result.len() > page_size as usize {
                            return Err("regions page exceeded requested limit".into());
                        }
                        regions.extend(result);
                        cursor = page.next_cursor;
                        if cursor.is_none() {
                            break;
                        }
                    }
                    if cursor.is_some() {
                        return Err("regions list did not end within 50 pages".into());
                    }
                    if let Some(incomplete) = regions.iter().find(|r| {
                        r.id.as_deref().is_none_or(str::is_empty)
                            || r.provider.as_deref().is_none_or(str::is_empty)
                            || r.can_create_service.is_none()
                    }) {
                        return Err(format!("region missing id, provider or canCreateService: {incomplete:?}").into());
                    }
                    // The suite's configured region is public, so it must be listed.
                    if !regions.iter().any(|r| {
                        r.id.as_deref() == Some(region.as_str())
                            && r.provider.as_deref() == Some(provider.as_str())
                    }) {
                        return Err(format!("regions list omitted {provider}/{region}").into());
                    }
                    eprintln!("  {} regions", regions.len());
                    Ok(())
                }
            })
            .await?;

        log_phase("Warehouses");
        let first_warehouse = failures
            .run(&ctx, StepKind::NonBlocking, "list organization warehouses", || {
                let client = client.clone();
                let org_id = ctx.org_id.clone();
                async move {
                    let page_size = 10;
                    let mut warehouses = Vec::new();
                    let mut cursor: Option<String> = None;
                    for _ in 0..50 {
                        let page = client
                            .warehouse_get_list(&org_id, Some(page_size), cursor.as_deref())
                            .await?;
                        let result = page.result.ok_or("warehouses page returned no result")?;
                        if result.len() > page_size as usize {
                            return Err("warehouses page exceeded requested limit".into());
                        }
                        warehouses.extend(result);
                        cursor = page.next_cursor;
                        if cursor.is_none() {
                            break;
                        }
                    }
                    if cursor.is_some() {
                        return Err("warehouses list did not end within 50 pages".into());
                    }
                    if let Some(incomplete) = warehouses
                        .iter()
                        .find(|w| w.id.is_none() || w.name.as_deref().is_none_or(str::is_empty))
                    {
                        return Err(
                            format!("warehouse missing id or name: {incomplete:?}").into()
                        );
                    }
                    eprintln!("  {} warehouses", warehouses.len());
                    Ok(warehouses.into_iter().next())
                }
            })
            .await?
            .flatten();

        if let Some(warehouse) = first_warehouse {
            let warehouse_id = field_string(warehouse.id);
            let expected_name = warehouse.name.clone();
            failures
                .run(&ctx, StepKind::NonBlocking, "get warehouse", || {
                    let client = client.clone();
                    let org_id = ctx.org_id.clone();
                    let warehouse_id = warehouse_id.clone();
                    let expected_name = expected_name.clone();
                    async move {
                        let fetched = client
                            .warehouse_get(&org_id, &warehouse_id)
                            .await?
                            .result
                            .ok_or("warehouse get returned no result")?;
                        if field_string(fetched.id) != warehouse_id {
                            return Err(format!(
                                "warehouse get returned wrong id {:?}; wanted {warehouse_id}",
                                fetched.id
                            )
                            .into());
                        }
                        if fetched.name != expected_name {
                            return Err(format!(
                                "warehouse get returned wrong name {:?}; wanted {expected_name:?}",
                                fetched.name
                            )
                            .into());
                        }
                        Ok(())
                    }
                })
                .await?;

            // Resending the current name is a documented no-op, so this
            // exercises the PATCH contract without renaming a shared warehouse.
            failures
                .run(&ctx, StepKind::NonBlocking, "update warehouse (unchanged name)", || {
                    let client = client.clone();
                    let org_id = ctx.org_id.clone();
                    let warehouse_id = warehouse_id.clone();
                    let expected_name = expected_name.clone();
                    async move {
                        let updated = client
                            .warehouse_update(
                                &org_id,
                                &warehouse_id,
                                &WarehousePatchRequest {
                                    name: expected_name.clone(),
                                },
                            )
                            .await?
                            .result
                            .ok_or("warehouse update returned no result")?;
                        if field_string(updated.id) != warehouse_id {
                            return Err(format!(
                                "warehouse update returned wrong id {:?}; wanted {warehouse_id}",
                                updated.id
                            )
                            .into());
                        }
                        if updated.name != expected_name {
                            return Err(format!(
                                "warehouse update changed name to {:?}; wanted {expected_name:?}",
                                updated.name
                            )
                            .into());
                        }
                        Ok(())
                    }
                })
                .await?;
        } else {
            eprintln!("  SKIP get warehouse: org has no visible warehouses");
        }

        log_phase("BYOC Infrastructure");
        match byoc_infrastructure_id {
            None => eprintln!(
                "  SKIP BYOC private endpoint config, tags and customer-authorized access: org has no BYOC infrastructure"
            ),
            Some(byoc_id) => {
                failures
                    .run(
                        &ctx,
                        StepKind::NonBlocking,
                        "byoc infrastructure private endpoint config",
                        || {
                            let client = client.clone();
                            let org_id = ctx.org_id.clone();
                            let byoc_id = byoc_id.clone();
                            async move {
                                let result = client
                                    .organization_byoc_infrastructure_private_endpoint_config_get(
                                        &org_id, &byoc_id,
                                    )
                                    .await;
                                match result {
                                    Ok(resp) => {
                                        resp.result.ok_or("private endpoint config returned no result")?;
                                        Ok(())
                                    }
                                    // 400 is expected when private link isn't enabled on the BYOC infrastructure.
                                    Err(clickhouse_cloud_api::Error::Api { status: 400, message }) => {
                                        eprintln!(
                                            "  expected 400 (private link not enabled?): {message}"
                                        );
                                        Ok(())
                                    }
                                    Err(e) => Err(e.into()),
                                }
                            }
                        },
                    )
                    .await?;

                failures
                    .run(&ctx, StepKind::NonBlocking, "byoc infrastructure tags", || {
                        let client = client.clone();
                        let org_id = ctx.org_id.clone();
                        let byoc_id = byoc_id.clone();
                        async move {
                            let resp = client
                                .organization_byoc_infrastructure_tags_get(&org_id, &byoc_id)
                                .await?;
                            resp.result.ok_or("byoc tags returned no result")?;
                            Ok(())
                        }
                    })
                    .await?;

                // Connection endpoints need a service on the BYOC fixture; the
                // service lifecycle suite covers the non-BYOC 400.
                failures
                    .run(
                        &ctx,
                        StepKind::NonBlocking,
                        "byoc service connection endpoints",
                        || {
                            let client = client.clone();
                            let org_id = ctx.org_id.clone();
                            let byoc_id = byoc_id.clone();
                            async move {
                                let services = client
                                    .instance_get_list(&org_id, &[])
                                    .await?
                                    .result
                                    .ok_or("service list returned no result")?;
                                let Some(service_id) = services.iter().find_map(|service| {
                                    (service.byoc_id.as_deref() == Some(byoc_id.as_str()))
                                        .then_some(service.id)
                                        .flatten()
                                }) else {
                                    eprintln!(
                                        "  SKIP byoc connection endpoints: no service on the BYOC infrastructure"
                                    );
                                    return Ok(());
                                };
                                client
                                    .instance_byoc_connection_endpoints_get(
                                        &org_id,
                                        &service_id.to_string(),
                                    )
                                    .await?
                                    .result
                                    .ok_or("byoc connection endpoints returned no result")?;
                                Ok(())
                            }
                        },
                    )
                    .await?;

                // Read-only: never mutate customer-authorized BYOC access in tests.
                failures
                    .run(
                        &ctx,
                        StepKind::NonBlocking,
                        "byoc infrastructure customer-authorized access",
                        || {
                            let client = client.clone();
                            let org_id = ctx.org_id.clone();
                            let byoc_id = byoc_id.clone();
                            async move {
                                let access = client
                                    .organization_byoc_infrastructure_customer_authorized_access_get(
                                        &org_id, &byoc_id,
                                    )
                                    .await?
                                    .result
                                    .ok_or("customer-authorized access returned no result")?;
                                if access.mode.as_deref().is_none_or(str::is_empty) {
                                    return Err(format!(
                                        "customer-authorized access without a mode: {access:?}"
                                    )
                                    .into());
                                }
                                Ok(())
                            }
                        },
                    )
                    .await?;
            }
        }

        log_phase("Custom Roles CRUD");

        let role_name = format!("clickhousectl-it-role-{}", ctx.run_id);
        // Each RBAC policy must target a single resource scope; create uses an
        // org-scoped policy and PATCH adds a separate service-scoped policy.
        let initial_org_permissions = vec!["control-plane:organization:view".to_string()];
        let patched_service_permissions = vec!["control-plane:service:view".to_string()];
        let all_patched_permissions: Vec<String> = initial_org_permissions
            .iter()
            .chain(patched_service_permissions.iter())
            .cloned()
            .collect();

        let pre_role_ids = failures
            .run(
                &ctx,
                StepKind::NonBlocking,
                "list roles (pre-create)",
                || {
                    let client = client.clone();
                    let org_id = ctx.org_id.clone();
                    async move {
                        // A one-role page walks the cursor across every page.
                        let roles = list_all_org_roles(&client, &org_id, Some(1)).await?;
                        Ok(roles.into_iter().flat_map(|r| r.id).collect::<Vec<_>>())
                    }
                },
            )
            .await?;

        let created_role = failures
            .run(&ctx, StepKind::NonBlocking, "create custom role", || {
                let client = client.clone();
                let org_id = ctx.org_id.clone();
                let role_name = role_name.clone();
                let permissions = initial_org_permissions.clone();
                async move {
                    // Org-scoped policies require the literal `organization/{org_id}`; `organization/*` is rejected.
                    let resource = format!("organization/{org_id}");
                    let body = RoleCreateRequest {
                        name: role_name.clone(),
                        actors: vec![],
                        policies: vec![RBACPolicyCreateRequest {
                            allow_deny: RBACPolicyCreateRequestAllowdeny::ALLOW,
                            permissions,
                            resources: vec![resource],
                            tags: None,
                        }],
                    };
                    let resp = client.organization_role_post(&org_id, &body).await?;
                    let role = resp
                        .result
                        .ok_or("role create returned no result")?;
                    if role.name.as_deref() != Some(role_name.as_str()) {
                        return Err(format!(
                            "created role name mismatch: expected {role_name}, got {:?}",
                            role.name
                        )
                        .into());
                    }
                    Ok(role)
                }
            })
            .await?;

        let role_id = if let Some(role) = created_role.as_ref() {
            let role_id = require_field(role.id.clone(), "id")?;
            cleanup.register_role(role_id.clone());
            Some(role_id)
        } else {
            None
        };

        if let (Some(role_id), Some(pre_ids)) = (role_id.as_ref(), pre_role_ids.as_ref()) {
            let role_id_clone = role_id.clone();
            let pre_ids_clone = pre_ids.clone();
            failures
                .run(
                    &ctx,
                    StepKind::NonBlocking,
                    "list roles (post-create) contains new role",
                    || {
                        let client = client.clone();
                        let org_id = ctx.org_id.clone();
                        let role_id = role_id_clone;
                        let pre_ids = pre_ids_clone;
                        async move {
                            let roles = list_all_org_roles(&client, &org_id, None).await?;
                            if !roles
                                .iter()
                                .any(|r| r.id.as_deref() == Some(role_id.as_str()))
                            {
                                return Err(format!(
                                    "created role {role_id} not visible in roles list"
                                )
                                .into());
                            }
                            if pre_ids.iter().any(|id| id == &role_id) {
                                return Err(format!(
                                    "role id {role_id} unexpectedly present before creation"
                                )
                                .into());
                            }
                            Ok(())
                        }
                    },
                )
                .await?;

            let role_id_clone = role_id.clone();
            let role_name_clone = role_name.clone();
            let initial_org_permissions_clone = initial_org_permissions.clone();
            failures
                .run(
                    &ctx,
                    StepKind::NonBlocking,
                    "get custom role returns expected fields",
                    || {
                        let client = client.clone();
                        let org_id = ctx.org_id.clone();
                        let role_id = role_id_clone;
                        let expected_name = role_name_clone;
                        let expected_permissions = initial_org_permissions_clone;
                        async move {
                            let resp = client.organization_role_get(&org_id, &role_id).await?;
                            let role = resp
                                .result
                                .ok_or("role get returned no result")?;
                            if role.id.as_deref() != Some(role_id.as_str()) {
                                return Err(format!(
                                    "role id mismatch: expected {role_id}, got {:?}",
                                    role.id
                                )
                                .into());
                            }
                            if role.name.as_deref() != Some(expected_name.as_str()) {
                                return Err(format!(
                                    "role name mismatch: expected {expected_name}, got {:?}",
                                    role.name
                                )
                                .into());
                            }
                            if !matches!(role.r#type, Some(RBACRoleType::Custom)) {
                                return Err(format!(
                                    "expected custom role type, got {:?}",
                                    role.r#type
                                )
                                .into());
                            }
                            let actual_permissions: Vec<String> = role
                                .policies
                                .iter()
                                .flatten()
                                .flat_map(|p| p.permissions.iter().flatten().cloned())
                                .collect();
                            for expected in &expected_permissions {
                                if !actual_permissions.iter().any(|p| p == expected) {
                                    return Err(format!(
                                        "role get is missing expected permission {expected}; \
                                         got {actual_permissions:?}"
                                    )
                                    .into());
                                }
                            }
                            Ok(())
                        }
                    },
                )
                .await?;

            // PATCH replaces the full policy set, so resend the org policy alongside the new service policy.
            let role_id_clone = role_id.clone();
            let role_name_clone = role_name.clone();
            let org_perms_clone = initial_org_permissions.clone();
            let service_perms_clone = patched_service_permissions.clone();
            failures
                .run(
                    &ctx,
                    StepKind::NonBlocking,
                    "patch custom role permissions",
                    || {
                        let client = client.clone();
                        let org_id = ctx.org_id.clone();
                        let role_id = role_id_clone;
                        let name = role_name_clone;
                        let org_perms = org_perms_clone;
                        let service_perms = service_perms_clone;
                        async move {
                            let org_resource = format!("organization/{org_id}");
                            let body = RoleUpdateRequest {
                                name: Some(name),
                                actors: Some(vec![]),
                                policies: Some(vec![
                                    RBACPolicyCreateRequest {
                                        allow_deny: RBACPolicyCreateRequestAllowdeny::ALLOW,
                                        permissions: org_perms,
                                        resources: vec![org_resource],
                                        tags: None,
                                    },
                                    RBACPolicyCreateRequest {
                                        allow_deny: RBACPolicyCreateRequestAllowdeny::ALLOW,
                                        permissions: service_perms,
                                        resources: vec!["instance/*".to_string()],
                                        tags: None,
                                    },
                                ]),
                            };
                            client
                                .organization_role_patch(&org_id, &role_id, &body)
                                .await?;
                            Ok(())
                        }
                    },
                )
                .await?;

            let role_id_clone = role_id.clone();
            let expected_all_clone = all_patched_permissions.clone();
            failures
                .run(
                    &ctx,
                    StepKind::NonBlocking,
                    "get custom role reflects patched permissions",
                    || {
                        let client = client.clone();
                        let org_id = ctx.org_id.clone();
                        let role_id = role_id_clone;
                        let expected_permissions = expected_all_clone;
                        async move {
                            let resp = client.organization_role_get(&org_id, &role_id).await?;
                            let role = resp
                                .result
                                .ok_or("role get returned no result")?;
                            let actual_permissions: Vec<String> = role
                                .policies
                                .iter()
                                .flatten()
                                .flat_map(|p| p.permissions.iter().flatten().cloned())
                                .collect();
                            for expected in &expected_permissions {
                                if !actual_permissions.iter().any(|p| p == expected) {
                                    return Err(format!(
                                        "patched role is missing permission {expected}; \
                                         got {actual_permissions:?}"
                                    )
                                    .into());
                                }
                            }
                            Ok(())
                        }
                    },
                )
                .await?;

            // Verify a name-only PATCH preserves omitted `actors` and `policies`.
            let role_id_clone = role_id.clone();
            let renamed_role_name = format!("{role_name}-renamed");
            failures
                .run(
                    &ctx,
                    StepKind::NonBlocking,
                    "rename custom role without replacing actors or policies",
                    || {
                        let client = client.clone();
                        let org_id = ctx.org_id.clone();
                        let role_id = role_id_clone;
                        let expected_name = renamed_role_name.clone();
                        async move {
                            let before = client
                                .organization_role_get(&org_id, &role_id)
                                .await?
                                .result
                                .ok_or("role get before rename returned no result")?;
                            let body = RoleUpdateRequest {
                                name: Some(expected_name.clone()),
                                actors: None,
                                policies: None,
                            };
                            client
                                .organization_role_patch(&org_id, &role_id, &body)
                                .await?;
                            let after = client
                                .organization_role_get(&org_id, &role_id)
                                .await?
                                .result
                                .ok_or("role get after rename returned no result")?;
                            if after.name.as_deref() != Some(expected_name.as_str()) {
                                return Err(format!(
                                    "renamed role name mismatch: expected {expected_name}, got {:?}",
                                    after.name
                                )
                                .into());
                            }
                            if after.actors != before.actors {
                                return Err(format!(
                                    "name-only role patch changed actors: before {:?}, after {:?}",
                                    before.actors, after.actors
                                )
                                .into());
                            }
                            if after.policies != before.policies {
                                return Err(format!(
                                    "name-only role patch changed policies: before {:?}, after {:?}",
                                    before.policies, after.policies
                                )
                                .into());
                            }
                            Ok(())
                        }
                    },
                )
                .await?;

            let role_id_clone = role_id.clone();
            let delete_ok = failures
                .run(&ctx, StepKind::NonBlocking, "delete custom role", || {
                    let client = client.clone();
                    let org_id = ctx.org_id.clone();
                    let role_id = role_id_clone;
                    async move {
                        client.organization_role_delete(&org_id, &role_id).await?;
                        Ok(())
                    }
                })
                .await?
                .is_some();

            if delete_ok {
                cleanup.unregister_role(role_id);

                let role_id_clone = role_id.clone();
                failures
                    .run(
                        &ctx,
                        StepKind::NonBlocking,
                        "get deleted role returns 404",
                        || {
                            let client = client.clone();
                            let org_id = ctx.org_id.clone();
                            let role_id = role_id_clone;
                            async move {
                                match client.organization_role_get(&org_id, &role_id).await {
                                    Ok(_) => Err(format!(
                                        "expected 404 after deleting role {role_id}, got success"
                                    )
                                    .into()),
                                    Err(clickhouse_cloud_api::Error::Api {
                                        status: 404, ..
                                    }) => Ok(()),
                                    Err(e) => Err(format!(
                                        "expected 404 after deleting role {role_id}, got {e}"
                                    )
                                    .into()),
                                }
                            }
                        },
                    )
                    .await?;
            }
        }

        // Runs after Custom Roles so recent role mutations exist in the org. Activity
        // writes are eventually consistent, so poll up to 30s within the test window.
        log_phase("Activity Log");

        // 10-minute slack absorbs clock skew and includes the preceding phases' events.
        let window_start_secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0)
            .saturating_sub(600);
        let activity_poll_budget = Duration::from_secs(30);
        let activity_poll_interval = Duration::from_secs(3);

        let recent_activity: Option<Activity> = failures
            .run(
                &ctx,
                StepKind::NonBlocking,
                "activity_get_list returns a recent entry (poll up to 30s)",
                || {
                    let client = client.clone();
                    let org_id = ctx.org_id.clone();
                    async move {
                        match poll_until(
                            "activity entry within test window",
                            activity_poll_budget,
                            activity_poll_interval,
                            || {
                                let client = client.clone();
                                let org_id = org_id.clone();
                                async move {
                                    let resp = client
                                        .activity_get_list(&org_id, None, None)
                                        .await?;
                                    let entries = resp.result.unwrap_or_default();
                                    if entries.is_empty() {
                                        return Ok(None);
                                    }
                                    let hit = entries.into_iter().find(|a| {
                                        a.created_at.is_some_and(|created_at| {
                                            created_at.as_second() as u64 >= window_start_secs
                                        })
                                    });
                                    Ok(hit)
                                }
                            },
                        )
                        .await
                        {
                            Ok(activity) => Ok(activity),
                            Err(e) => Err(format!(
                                "no activity entry observed within {:?} budget: {e}",
                                activity_poll_budget
                            )
                            .into()),
                        }
                    }
                },
            )
            .await?;

        if let Some(activity) = recent_activity {
            let activity_id = require_field(activity.id.clone(), "id")?;
            failures
                .run(
                    &ctx,
                    StepKind::NonBlocking,
                    "activity_get returns the entry with populated fields",
                    || {
                        let client = client.clone();
                        let org_id = ctx.org_id.clone();
                        let activity_id = activity_id.clone();
                        async move {
                            let resp = client.activity_get(&org_id, &activity_id).await?;
                            let fetched = resp.result.ok_or_else(|| {
                                "activity_get returned no result".to_string()
                            })?;
                            if fetched.id.as_deref() != Some(activity_id.as_str()) {
                                return Err(format!(
                                    "activity_get returned id {:?} but requested {}",
                                    fetched.id, activity_id
                                )
                                .into());
                            }
                            if fetched
                                .organization_id
                                .as_deref()
                                .is_none_or(str::is_empty)
                            {
                                return Err(
                                    "activity_get returned no organizationId".into()
                                );
                            }
                            if fetched.created_at.is_none_or(|at| at.as_second() == 0) {
                                return Err(
                                    "activity_get returned zero createdAt".into()
                                );
                            }
                            Ok(())
                        }
                    },
                )
                .await?;
        }

        log_phase("OpenAPI Key Lifecycle");

        let key_name = format!("clickhousectl-org-it-{}", ctx.run_id);
        let key_name_for_create = key_name.clone();

        let created_key = failures
            .run(&ctx, StepKind::NonBlocking, "openapi_key_create", || {
                let client = client.clone();
                let org_id = ctx.org_id.clone();
                let key_name = key_name_for_create.clone();
                async move {
                    let body = ApiKeyPostRequest {
                        name: key_name.clone(),
                        assigned_role_ids: Some(vec![]),
                        expire_at: None,
                        hash_data: None,
                        ip_access_list: Some(vec![IpAccessListEntry {
                            source: "0.0.0.0/0".to_string(),
                            description: Some(
                                "clickhousectl org integration test key".to_string(),
                            ),
                        }]),
                        #[cfg(feature = "deprecated-fields")]
                        roles: Some(vec!["admin".to_string()]),
                        state: Some(ApiKeyPostRequestState::Enabled),
                    };
                    let resp = client.openapi_key_create(&org_id, &body).await?;
                    let created = resp
                        .result
                        .ok_or_else(|| "openapi_key_create returned no result".to_string())?;
                    let created_key_name =
                        created.key.as_ref().and_then(|key| key.name.as_deref());
                    if created_key_name != Some(key_name.as_str()) {
                        return Err(format!(
                            "openapi_key_create returned name {:?}, expected {:?}",
                            created_key_name, key_name
                        )
                        .into());
                    }
                    Ok(created)
                }
            })
            .await?;

        if let Some(created_key) = created_key {
            let api_key_uuid = field_string(created_key.key.and_then(|key| key.id));
            cleanup.register_api_key(api_key_uuid.clone());

            let api_key_uuid_for_get = api_key_uuid.clone();
            let expected_name = key_name.clone();
            failures
                .run(&ctx, StepKind::NonBlocking, "openapi_key_get", || {
                    let client = client.clone();
                    let org_id = ctx.org_id.clone();
                    let api_key_uuid = api_key_uuid_for_get.clone();
                    let expected_name = expected_name.clone();
                    async move {
                        let resp = client.openapi_key_get(&org_id, &api_key_uuid).await?;
                        let key = resp
                            .result
                            .ok_or_else(|| "openapi_key_get returned no result".to_string())?;
                        if field_string(key.id) != api_key_uuid {
                            return Err(format!(
                                "openapi_key_get returned id {:?}, expected {}",
                                key.id, api_key_uuid
                            )
                            .into());
                        }
                        if key.name.as_deref() != Some(expected_name.as_str()) {
                            return Err(format!(
                                "openapi_key_get returned name {:?}, expected {:?}",
                                key.name, expected_name
                            )
                            .into());
                        }
                        if !matches!(key.state, Some(ApiKeyState::Enabled)) {
                            return Err(format!(
                                "openapi_key_get returned state {:?}, expected Enabled",
                                key.state
                            )
                            .into());
                        }
                        Ok(())
                    }
                })
                .await?;

            let api_key_uuid_for_list = api_key_uuid.clone();
            failures
                .run(&ctx, StepKind::NonBlocking, "openapi_key_get_list", || {
                    let client = client.clone();
                    let org_id = ctx.org_id.clone();
                    let api_key_uuid = api_key_uuid_for_list.clone();
                    async move {
                        let keys = list_all_api_keys(&client, &org_id).await?;
                        if !keys.iter().any(|k| field_string(k.id) == api_key_uuid) {
                            return Err(format!(
                                "openapi_key_get_list did not contain newly created key {api_key_uuid} (found {} keys)",
                                keys.len()
                            )
                            .into());
                        }
                        Ok(())
                    }
                })
                .await?;

            let api_key_uuid_for_update = api_key_uuid.clone();
            failures
                .run(
                    &ctx,
                    StepKind::NonBlocking,
                    "openapi_key_update state round-trip",
                    || {
                        let client = client.clone();
                        let org_id = ctx.org_id.clone();
                        let api_key_uuid = api_key_uuid_for_update.clone();
                        async move {
                            let disable_req = ApiKeyPatchRequest {
                                state: Some(ApiKeyPatchRequestState::Disabled),
                                ..ApiKeyPatchRequest::default()
                            };
                            let patched = client
                                .openapi_key_update(&org_id, &api_key_uuid, &disable_req)
                                .await?;
                            let patched_key = patched
                                .result
                                .ok_or_else(|| "openapi_key_update returned no result".to_string())?;
                            if !matches!(patched_key.state, Some(ApiKeyState::Disabled)) {
                                return Err(format!(
                                    "openapi_key_update -> disabled returned state {:?}",
                                    patched_key.state
                                )
                                .into());
                            }

                            let resp = client.openapi_key_get(&org_id, &api_key_uuid).await?;
                            let key = resp
                                .result
                                .ok_or_else(|| "openapi_key_get after disable returned no result".to_string())?;
                            if !matches!(key.state, Some(ApiKeyState::Disabled)) {
                                return Err(format!(
                                    "openapi_key_get after disable returned state {:?}, expected Disabled",
                                    key.state
                                )
                                .into());
                            }

                            let enable_req = ApiKeyPatchRequest {
                                state: Some(ApiKeyPatchRequestState::Enabled),
                                ..ApiKeyPatchRequest::default()
                            };
                            let restored = client
                                .openapi_key_update(&org_id, &api_key_uuid, &enable_req)
                                .await?;
                            let restored_key = restored
                                .result
                                .ok_or_else(|| "openapi_key_update -> enabled returned no result".to_string())?;
                            if !matches!(restored_key.state, Some(ApiKeyState::Enabled)) {
                                return Err(format!(
                                    "openapi_key_update -> enabled returned state {:?}",
                                    restored_key.state
                                )
                                .into());
                            }
                            Ok(())
                        }
                    },
                )
                .await?;

            // Expiry PATCH must distinguish a timestamp from explicit null.
            let api_key_uuid_for_expiry = api_key_uuid.clone();
            failures
                .run(&ctx, StepKind::NonBlocking, "openapi_key_update expiry round-trip", || {
                    let client = client.clone();
                    let org_id = ctx.org_id.clone();
                    let api_key_uuid = api_key_uuid_for_expiry.clone();
                    async move {
                        let before = client.openapi_key_get(&org_id, &api_key_uuid).await?
                            .result.ok_or("key missing before expiry update")?;
                        // Use whole seconds because the API may normalize timestamp precision.
                        let expires = jiff::Timestamp::from_second(
                            jiff::Timestamp::now().as_second() + 7 * 24 * 60 * 60,
                        )?;
                        for expire_at in [Some(expires), None] {
                            let request = ApiKeyPatchRequest {
                                expire_at: Some(expire_at),
                                ..Default::default()
                            };
                            client.openapi_key_update(&org_id, &api_key_uuid, &request).await?;
                            let after = client.openapi_key_get(&org_id, &api_key_uuid).await?
                                .result.ok_or("key missing after expiry update")?;
                            if after.expire_at != expire_at {
                                return Err(format!("key expiry {:?}, expected {:?}", after.expire_at, expire_at).into());
                            }
                            if after.name != before.name || after.state != before.state
                                || after.assigned_roles != before.assigned_roles
                                || after.ip_access_list != before.ip_access_list {
                                return Err("expiry update changed other key settings".into());
                            }
                        }
                        Ok(())
                    }
                })
                .await?;

            let api_key_uuid_for_delete = api_key_uuid.clone();
            let deleted = failures
                .run(&ctx, StepKind::NonBlocking, "openapi_key_delete", || {
                    let client = client.clone();
                    let org_id = ctx.org_id.clone();
                    let api_key_uuid = api_key_uuid_for_delete.clone();
                    async move {
                        client.openapi_key_delete(&org_id, &api_key_uuid).await?;
                        Ok(())
                    }
                })
                .await?;
            if deleted.is_some() {
                cleanup.unregister_api_key(&api_key_uuid);
            }
        }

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

#[tokio::test]
async fn key_inventory_walks_empty_pages_and_rejects_cursor_cycles() {
    use wiremock::matchers::{method, path, query_param, query_param_is_missing};
    use wiremock::{Mock, MockServer, ResponseTemplate};
    for cycle in [false, true] {
        let server = MockServer::start().await;
        let client = clickhouse_cloud_api::Client::with_base_url(server.uri(), "key", "secret");
        Mock::given(method("GET"))
            .and(path("/v1/organizations/org/keys"))
            .and(query_param_is_missing("cursor"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "result": [{"name": "first"}], "nextCursor": ""
            })))
            .expect(1)
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/v1/organizations/org/keys"))
            .and(query_param("cursor", ""))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "result": [], "nextCursor": "opaque +/=&?雪"
            })))
            .expect(1)
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/v1/organizations/org/keys"))
            .and(query_param("cursor", "opaque +/=&?雪"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "result": [{"name": "last"}], "nextCursor": if cycle { Some("") } else { None }
            })))
            .expect(1)
            .mount(&server)
            .await;
        let result = list_all_api_keys(&client, "org").await;
        if cycle {
            assert!(result.unwrap_err().to_string().contains("repeated cursor"));
        } else {
            let names: Vec<_> = result.unwrap().into_iter().map(|key| key.name).collect();
            assert_eq!(names, vec![Some("first".into()), Some("last".into())]);
        }
        assert_eq!(server.received_requests().await.unwrap().len(), 3);
    }
}

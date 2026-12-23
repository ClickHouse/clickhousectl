use super::classify_clickpipe_source;
use super::cli::ClickPipeSettingsValues;
use crate::cloud::client::{CloudClient, CloudError, Result as CloudResult};
use crate::cloud::output::print_human;
use crate::cloud::shared::resolve_org_id;

pub(super) async fn clickpipe_settings_get(
    client: &CloudClient,
    service_id: &str,
    clickpipe_id: &str,
    json: bool,
) -> CloudResult<()> {
    let org_id = resolve_org_id(client).await?;
    let clickpipe = client
        .get_clickpipe(&org_id, service_id, clickpipe_id)
        .await?;
    ensure_clickpipe_has_ingestion_settings(&clickpipe, service_id, clickpipe_id)?;
    let settings = client
        .get_clickpipe_settings(&org_id, service_id, clickpipe_id)
        .await?;

    if json {
        println!("{}", serde_json::to_string_pretty(&settings)?);
    } else {
        print_human(&settings)?;
    }
    Ok(())
}

impl ClickPipeSettingsValues {
    /// Exhaustively maps CLI flags to the API settings body so new flags
    /// cannot be silently dropped by either create or `settings update`.
    fn to_put_request(&self) -> clickhouse_cloud_api::models::ClickPipeSettingsPutRequest {
        let Self {
            streaming_max_insert_wait_ms,
            object_storage_concurrency,
            object_storage_polling_interval_ms,
            object_storage_max_insert_bytes,
            object_storage_max_file_count,
            object_storage_max_file_size,
            clickhouse_max_threads,
            clickhouse_max_insert_threads,
            clickhouse_max_download_threads,
            clickhouse_min_insert_block_size_bytes,
            clickhouse_parallel_distributed_insert_select,
            kafka_read_committed,
            object_storage_use_cluster_function,
            clickhouse_parallel_view_processing,
        } = *self;
        clickhouse_cloud_api::models::ClickPipeSettingsPutRequest {
            streaming_max_insert_wait_ms: streaming_max_insert_wait_ms.map(i64::from),
            object_storage_concurrency: object_storage_concurrency.map(i64::from),
            object_storage_polling_interval_ms: object_storage_polling_interval_ms.map(i64::from),
            object_storage_max_insert_bytes: object_storage_max_insert_bytes
                .map(|value| value as i64),
            object_storage_max_file_count: object_storage_max_file_count.map(i64::from),
            object_storage_max_file_size,
            clickhouse_max_threads: clickhouse_max_threads.map(i64::from),
            clickhouse_max_insert_threads: clickhouse_max_insert_threads.map(i64::from),
            clickhouse_max_download_threads: clickhouse_max_download_threads.map(i64::from),
            clickhouse_min_insert_block_size_bytes: clickhouse_min_insert_block_size_bytes
                .map(|value| value as i64),
            clickhouse_parallel_distributed_insert_select:
                clickhouse_parallel_distributed_insert_select.map(i64::from),
            kafka_read_committed,
            object_storage_use_cluster_function,
            clickhouse_parallel_view_processing,
        }
    }

    pub(super) fn to_create_settings(
        &self,
    ) -> Option<clickhouse_cloud_api::models::ClickPipeSettings> {
        let request = self.to_put_request();
        if request == clickhouse_cloud_api::models::ClickPipeSettingsPutRequest::default() {
            return None;
        }
        let clickhouse_cloud_api::models::ClickPipeSettingsPutRequest {
            clickhouse_max_download_threads,
            clickhouse_max_insert_threads,
            clickhouse_max_threads,
            clickhouse_min_insert_block_size_bytes,
            clickhouse_parallel_distributed_insert_select,
            clickhouse_parallel_view_processing,
            kafka_read_committed,
            object_storage_concurrency,
            object_storage_max_file_count,
            object_storage_max_file_size,
            object_storage_max_insert_bytes,
            object_storage_polling_interval_ms,
            object_storage_use_cluster_function,
            streaming_max_insert_wait_ms,
        } = request;
        Some(clickhouse_cloud_api::models::ClickPipeSettings {
            clickhouse_max_download_threads,
            clickhouse_max_insert_threads,
            clickhouse_max_threads,
            clickhouse_min_insert_block_size_bytes,
            clickhouse_parallel_distributed_insert_select,
            clickhouse_parallel_view_processing,
            kafka_read_committed,
            object_storage_concurrency,
            object_storage_max_file_count,
            object_storage_max_file_size,
            object_storage_max_insert_bytes,
            object_storage_polling_interval_ms,
            object_storage_use_cluster_function,
            streaming_max_insert_wait_ms,
        })
    }

    pub(super) fn has_object_storage_setting(&self) -> bool {
        self.object_storage_concurrency.is_some()
            || self.object_storage_polling_interval_ms.is_some()
            || self.object_storage_max_insert_bytes.is_some()
            || self.object_storage_max_file_count.is_some()
            || self.object_storage_max_file_size.is_some()
            || self.object_storage_use_cluster_function.is_some()
    }
}

/// Ingestion settings endpoints only exist for streaming and object-storage pipes;
/// database CDC pipes return a misleading `NOT_FOUND`, so reject them up front.
fn ensure_clickpipe_has_ingestion_settings(
    clickpipe: &clickhouse_cloud_api::models::ClickPipe,
    service_id: &str,
    clickpipe_id: &str,
) -> CloudResult<()> {
    let Some(label) = classify_clickpipe_source(clickpipe).database_source_label() else {
        return Ok(());
    };
    Err(CloudError::new(format!(
        "ClickPipe {clickpipe_id} is a {label} pipe; `clickpipe settings get` and \
         `settings update` apply only to streaming (Kafka, Kinesis) and object-storage \
         pipes. CDC pipe settings (sync interval, pull batch size) live on the pipe \
         itself: see `clickhousectl cloud clickpipe get --clickhouse {service_id} \
         --clickpipe {clickpipe_id}`."
    )))
}

/// Build a settings PUT body. `kafka_read_committed` is rejected by the API on
/// non-Kafka sources, so callers pass `None` for non-Kafka pipes.
fn build_clickpipe_settings_request(
    values: &ClickPipeSettingsValues,
    kafka_read_committed: Option<bool>,
) -> clickhouse_cloud_api::models::ClickPipeSettingsPutRequest {
    let mut request = values.to_put_request();
    request.kafka_read_committed = request.kafka_read_committed.or(kafka_read_committed);
    request
}

pub(super) async fn clickpipe_settings_update(
    client: &CloudClient,
    service_id: &str,
    clickpipe_id: &str,
    values: &ClickPipeSettingsValues,
    json: bool,
) -> CloudResult<()> {
    let org_id = resolve_org_id(client).await?;
    // Object-storage PUT merges omitted keys, whereas Kafka's non-nullable
    // `kafka_read_committed` is read and echoed back when omitted so it is not altered.
    let clickpipe = client
        .get_clickpipe(&org_id, service_id, clickpipe_id)
        .await?;
    ensure_clickpipe_has_ingestion_settings(&clickpipe, service_id, clickpipe_id)?;
    let source = classify_clickpipe_source(&clickpipe);
    if values.kafka_read_committed.is_some() && !source.is_kafka() {
        return Err(CloudError::new(
            "--kafka-read-committed requires a ClickPipe with a confirmed Kafka source",
        ));
    }
    let kafka_read_committed = if source.is_kafka() && values.kafka_read_committed.is_none() {
        Some(
            client
                .get_clickpipe_settings(&org_id, service_id, clickpipe_id)
                .await?
                .kafka_read_committed
                .ok_or_else(|| {
                    CloudError::new(
                        "Cannot preserve Kafka read-committed: the settings response omitted \
                         kafka_read_committed; pass --kafka-read-committed true or false explicitly",
                    )
                })?,
        )
    } else {
        None
    };
    let request = build_clickpipe_settings_request(values, kafka_read_committed);
    let settings = client
        .update_clickpipe_settings(&org_id, service_id, clickpipe_id, &request)
        .await?;

    if json {
        println!("{}", serde_json::to_string_pretty(&settings)?);
    } else {
        print_human(&settings)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::Cli;
    use crate::cloud::clickpipes::ClickPipeSourceKind;
    use crate::cloud::clickpipes::cli::{
        ClickPipeCommands, ClickPipeCreateCommands, ClickPipeSettingsCommands,
    };
    use crate::cloud::clickpipes::test_support::{assert_names, parse_clickpipe};
    use clap::Parser;

    #[test]
    fn settings_update_requires_one_of_every_settings_flag() {
        use clap::{Args, CommandFactory};
        use std::collections::BTreeSet;

        let flags: BTreeSet<String> =
            ClickPipeSettingsValues::augment_args(clap::Command::new("settings"))
                .get_arguments()
                .map(|argument| argument.get_id().to_string())
                .collect();
        let command = Cli::command();
        let update = command
            .find_subcommand("cloud")
            .and_then(|cloud| cloud.find_subcommand("clickpipe"))
            .and_then(|clickpipe| clickpipe.find_subcommand("settings"))
            .and_then(|settings| settings.find_subcommand("update"))
            .expect("clickpipe settings update command");
        let group: BTreeSet<String> = update
            .get_groups()
            .find(|group| group.get_id() == "settings")
            .expect("settings group")
            .get_args()
            .map(ToString::to_string)
            .collect();
        assert_eq!(group, flags);
    }

    #[test]
    fn object_storage_setting_boundaries_match_create_and_settings_update() {
        const INSERT_BYTES: &str = "--object-storage-max-insert-bytes";
        const POLLING_INTERVAL: &str = "--object-storage-polling-interval-ms";
        for (flag, value, accepted) in [
            (INSERT_BYTES, 524_287_999_i64, false),
            (INSERT_BYTES, 524_288_000, true),
            (INSERT_BYTES, 536_870_912, true),
            (INSERT_BYTES, 10_737_418_240, true),
            (INSERT_BYTES, 10_737_418_241, false),
            (INSERT_BYTES, 10_485_760, false),
            (INSERT_BYTES, 53_687_091_200, false),
            (POLLING_INTERVAL, 9_999, false),
            (POLLING_INTERVAL, 10_000, true),
            (POLLING_INTERVAL, 3_600_000, true),
            (POLLING_INTERVAL, 3_600_001, false),
        ] {
            let value_arg = value.to_string();
            for mut args in [
                vec![
                    "create",
                    "object-storage",
                    "--column",
                    "id:Int64",
                    "--clickhouse",
                    "svc-1",
                    "--name",
                    "pipe-1",
                    "--source-url",
                    "https://example.test/data.csv",
                    "--format",
                    "CSVWithNames",
                    "--database",
                    "default",
                    "--table",
                    "events",
                ],
                vec![
                    "settings",
                    "update",
                    "--clickhouse",
                    "svc-1",
                    "--clickpipe",
                    "pipe-1",
                ],
            ] {
                args.extend([flag, &value_arg]);
                let result = Cli::try_parse_from(
                    ["chctl", "cloud", "clickpipe"]
                        .into_iter()
                        .chain(args.iter().copied()),
                );
                if accepted {
                    assert!(result.is_ok(), "{args:?}");
                    let settings = match parse_clickpipe(&args) {
                        ClickPipeCommands::Create {
                            command: ClickPipeCreateCommands::ObjectStorage(args),
                        } => args.request.settings,
                        ClickPipeCommands::Settings {
                            command: ClickPipeSettingsCommands::Update { settings, .. },
                        } => settings,
                        _ => panic!("unexpected command"),
                    };
                    let request = build_clickpipe_settings_request(&settings, None);
                    let sent = match flag {
                        POLLING_INTERVAL => request.object_storage_polling_interval_ms,
                        _ => request.object_storage_max_insert_bytes,
                    };
                    assert_eq!(sent, Some(value), "{args:?}");
                } else {
                    assert_eq!(
                        result.err().expect("out-of-range value must fail").kind(),
                        clap::error::ErrorKind::ValueValidation,
                        "{args:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn parses_settings_commands_flags_and_defaults() {
        let ClickPipeCommands::Settings {
            command: ClickPipeSettingsCommands::Get { target },
        } = parse_clickpipe(&[
            "settings",
            "get",
            "--clickhouse",
            "svc-1",
            "--clickpipe",
            "pipe-1",
            "--org",
            "org-1",
        ])
        else {
            panic!("expected settings get");
        };
        assert_eq!(target.service.clickhouse.as_deref(), Some("svc-1"));
        assert_eq!(target.clickpipe, "pipe-1");

        let ClickPipeCommands::Settings {
            command: ClickPipeSettingsCommands::Update { target, settings },
        } = parse_clickpipe(&[
            "settings",
            "update",
            "--clickhouse",
            "svc-1",
            "--clickpipe",
            "pipe-1",
            "--streaming-max-insert-wait-ms",
            "1000",
            "--object-storage-concurrency",
            "2",
            "--object-storage-polling-interval-ms",
            "30000",
            "--object-storage-max-insert-bytes",
            "524288000",
            "--object-storage-max-file-count",
            "5",
            "--object-storage-max-file-size",
            "1048576",
            "--clickhouse-max-threads",
            "6",
            "--clickhouse-max-insert-threads",
            "7",
            "--clickhouse-max-download-threads",
            "8",
            "--clickhouse-min-insert-block-size-bytes",
            "20971520",
            "--clickhouse-parallel-distributed-insert-select",
            "1",
            "--kafka-read-committed",
            "false",
            "--object-storage-use-cluster-function",
            "true",
            "--clickhouse-parallel-view-processing",
            "false",
            "--org",
            "org-1",
        ])
        else {
            panic!("expected settings update");
        };
        assert_eq!(target.service.clickhouse.as_deref(), Some("svc-1"));
        assert_eq!(target.clickpipe, "pipe-1");
        assert_eq!(settings.streaming_max_insert_wait_ms, Some(1000));
        assert_eq!(settings.object_storage_concurrency, Some(2));
        assert_eq!(settings.object_storage_polling_interval_ms, Some(30_000));
        assert_eq!(settings.object_storage_max_insert_bytes, Some(524_288_000));
        assert_eq!(settings.object_storage_max_file_count, Some(5));
        assert_eq!(settings.object_storage_max_file_size, Some(1_048_576));
        assert_eq!(settings.clickhouse_max_threads, Some(6));
        assert_eq!(settings.clickhouse_max_insert_threads, Some(7));
        assert_eq!(settings.clickhouse_max_download_threads, Some(8));
        assert_eq!(
            settings.clickhouse_min_insert_block_size_bytes,
            Some(20971520)
        );
        assert_eq!(
            settings.clickhouse_parallel_distributed_insert_select,
            Some(1)
        );
        assert_eq!(settings.kafka_read_committed, Some(false));
        assert_eq!(settings.object_storage_use_cluster_function, Some(true));
        assert_eq!(settings.clickhouse_parallel_view_processing, Some(false));

        let ClickPipeCommands::Settings {
            command: ClickPipeSettingsCommands::Update { settings, .. },
        } = parse_clickpipe(&[
            "settings",
            "update",
            "--clickhouse",
            "svc-1",
            "--clickpipe",
            "pipe-1",
            "--object-storage-max-file-count",
            "200",
        ])
        else {
            panic!("expected settings update");
        };
        assert_eq!(settings.streaming_max_insert_wait_ms, None);
        assert_eq!(settings.object_storage_concurrency, None);
        assert_eq!(settings.object_storage_polling_interval_ms, None);
        assert_eq!(settings.object_storage_max_insert_bytes, None);
        assert_eq!(settings.object_storage_max_file_count, Some(200));
        assert_eq!(settings.object_storage_max_file_size, None);
        assert_eq!(settings.clickhouse_max_threads, None);
        assert_eq!(settings.clickhouse_max_insert_threads, None);
        assert_eq!(settings.clickhouse_max_download_threads, None);
        assert_eq!(settings.clickhouse_min_insert_block_size_bytes, None);
        assert_eq!(settings.clickhouse_parallel_distributed_insert_select, None);
        assert_eq!(settings.kafka_read_committed, None);
        assert_eq!(settings.object_storage_use_cluster_function, None);
        assert_eq!(settings.clickhouse_parallel_view_processing, None);

        let ClickPipeCommands::Settings {
            command: ClickPipeSettingsCommands::Update { settings, .. },
        } = parse_clickpipe(&[
            "settings",
            "update",
            "--clickhouse",
            "svc-1",
            "--clickpipe",
            "pipe-1",
            "--object-storage-max-file-size",
            "0",
        ])
        else {
            panic!("expected settings update");
        };
        assert_eq!(
            settings,
            ClickPipeSettingsValues {
                object_storage_max_file_size: Some(0),
                ..Default::default()
            }
        );
    }

    #[test]
    fn builds_settings_request_without_kafka_only_settings_for_non_kafka_pipes() {
        let values = ClickPipeSettingsValues {
            object_storage_max_file_count: Some(200),
            ..Default::default()
        };
        let request = build_clickpipe_settings_request(&values, None);
        assert_eq!(request.kafka_read_committed, None);
        assert_eq!(request.object_storage_max_file_count, Some(200));
        assert_eq!(request.object_storage_max_file_size, None);
        assert_eq!(request.streaming_max_insert_wait_ms, None);
        assert_eq!(request.object_storage_concurrency, None);
        assert_eq!(request.object_storage_polling_interval_ms, None);
        assert_eq!(request.object_storage_max_insert_bytes, None);
        assert_eq!(request.clickhouse_max_threads, None);
        assert_eq!(request.clickhouse_max_insert_threads, None);
        assert_eq!(request.object_storage_use_cluster_function, None);
        assert_eq!(request.clickhouse_parallel_view_processing, None);
        assert_eq!(request.clickhouse_max_download_threads, None);
        assert_eq!(request.clickhouse_min_insert_block_size_bytes, None);
        assert_eq!(request.clickhouse_parallel_distributed_insert_select, None);
    }

    #[test]
    fn builds_settings_request_with_every_flag_and_kafka_read_committed() {
        let values = ClickPipeSettingsValues {
            streaming_max_insert_wait_ms: Some(1000),
            object_storage_concurrency: Some(2),
            object_storage_polling_interval_ms: Some(30_000),
            object_storage_max_insert_bytes: Some(4000),
            object_storage_max_file_count: Some(5),
            object_storage_max_file_size: Some(1_048_576),
            clickhouse_max_threads: Some(6),
            clickhouse_max_insert_threads: Some(7),
            clickhouse_max_download_threads: Some(8),
            clickhouse_min_insert_block_size_bytes: Some(20971520),
            clickhouse_parallel_distributed_insert_select: Some(1),
            kafka_read_committed: None,
            object_storage_use_cluster_function: Some(true),
            clickhouse_parallel_view_processing: Some(false),
        };
        let request = build_clickpipe_settings_request(&values, Some(true));
        assert_eq!(request.streaming_max_insert_wait_ms, Some(1000));
        assert_eq!(request.object_storage_concurrency, Some(2));
        assert_eq!(request.object_storage_polling_interval_ms, Some(30_000));
        assert_eq!(request.object_storage_max_insert_bytes, Some(4000));
        assert_eq!(request.object_storage_max_file_count, Some(5));
        assert_eq!(request.object_storage_max_file_size, Some(1_048_576));
        assert_eq!(request.clickhouse_max_threads, Some(6));
        assert_eq!(request.clickhouse_max_insert_threads, Some(7));
        assert_eq!(request.clickhouse_max_download_threads, Some(8));
        assert_eq!(
            request.clickhouse_min_insert_block_size_bytes,
            Some(20971520)
        );
        assert_eq!(
            request.clickhouse_parallel_distributed_insert_select,
            Some(1)
        );
        assert_eq!(request.object_storage_use_cluster_function, Some(true));
        assert_eq!(request.clickhouse_parallel_view_processing, Some(false));
        assert_eq!(request.kafka_read_committed, Some(true));
        let request = build_clickpipe_settings_request(&values, Some(false));
        assert_eq!(request.kafka_read_committed, Some(false));
    }

    #[test]
    fn explicit_settings_zero_and_false_override_preserved_values() {
        let values = ClickPipeSettingsValues {
            clickhouse_max_download_threads: Some(0),
            clickhouse_min_insert_block_size_bytes: Some(0),
            clickhouse_parallel_distributed_insert_select: Some(0),
            kafka_read_committed: Some(false),
            ..Default::default()
        };
        let request = build_clickpipe_settings_request(&values, Some(true));
        assert_eq!(request.clickhouse_max_download_threads, Some(0));
        assert_eq!(request.clickhouse_min_insert_block_size_bytes, Some(0));
        assert_eq!(
            request.clickhouse_parallel_distributed_insert_select,
            Some(0)
        );
        assert_eq!(request.kafka_read_committed, Some(false));
    }

    #[test]
    fn settings_added_integer_flags_enforce_api_ranges() {
        for (flag, maximum) in [
            ("--clickhouse-max-download-threads", 32_u64),
            ("--clickhouse-min-insert-block-size-bytes", 10737418240),
            ("--clickhouse-parallel-distributed-insert-select", 2),
        ] {
            for value in [0, maximum] {
                parse_clickpipe(&[
                    "settings",
                    "update",
                    "--clickhouse",
                    "svc",
                    "--clickpipe",
                    "pipe",
                    flag,
                    &value.to_string(),
                ]);
            }
            let error = Cli::try_parse_from([
                "clickhousectl",
                "cloud",
                "clickpipe",
                "settings",
                "update",
                "--clickhouse",
                "svc",
                "--clickpipe",
                "pipe",
                flag,
                &(maximum + 1).to_string(),
            ])
            .err()
            .expect("an out-of-range setting should fail parsing");
            assert_eq!(error.kind(), clap::error::ErrorKind::ValueValidation);
        }
    }

    #[test]
    fn settings_update_requires_at_least_one_setting() {
        let error = Cli::try_parse_from([
            "clickhousectl",
            "cloud",
            "clickpipe",
            "settings",
            "update",
            "--clickhouse",
            "svc",
            "--clickpipe",
            "pipe",
        ])
        .err()
        .expect("an empty update should fail parsing");
        assert_eq!(
            error.kind(),
            clap::error::ErrorKind::MissingRequiredArgument
        );
    }

    #[test]
    fn only_database_sources_have_no_ingestion_settings() {
        for (kind, label) in [
            (ClickPipeSourceKind::Postgres, Some("Postgres CDC")),
            (ClickPipeSourceKind::MySql, Some("MySQL CDC")),
            (ClickPipeSourceKind::MongoDb, Some("MongoDB CDC")),
            (ClickPipeSourceKind::BigQuery, Some("BigQuery")),
            (ClickPipeSourceKind::Kafka, None),
            (ClickPipeSourceKind::Kinesis, None),
            (ClickPipeSourceKind::PubSub, None),
            (ClickPipeSourceKind::ObjectStorage, None),
            (ClickPipeSourceKind::Absent, None),
        ] {
            assert_eq!(kind.database_source_label(), label, "{kind:?}");
        }
    }

    #[test]
    fn settings_refusal_names_the_source_and_points_at_clickpipe_get() {
        use clickhouse_cloud_api::models::{
            ClickPipe, ClickPipeMySQLSource, ClickPipeObjectStorageSource, ClickPipeSource,
        };

        let mysql = ClickPipe {
            source: Some(ClickPipeSource {
                mysql: Some(ClickPipeMySQLSource::default()),
                ..Default::default()
            }),
            ..Default::default()
        };
        let error = ensure_clickpipe_has_ingestion_settings(&mysql, "svc-1", "pipe-1")
            .expect_err("a MySQL CDC pipe has no ingestion settings");
        let suggested = "clickhousectl cloud clickpipe get --clickhouse svc-1 --clickpipe pipe-1";
        assert_names(
            &error.message,
            &[
                "pipe-1",
                ClickPipeSourceKind::MySql.database_source_label().unwrap(),
                "`clickpipe settings get`",
                "`settings update`",
                &format!("`{suggested}`"),
            ],
        );
        Cli::try_parse_from(suggested.split_whitespace()).expect("suggested command parses");
        assert_eq!(error.kind, crate::cloud::client::CloudErrorKind::Generic);

        let object_storage = ClickPipe {
            source: Some(ClickPipeSource {
                object_storage: Some(ClickPipeObjectStorageSource::default()),
                ..Default::default()
            }),
            ..Default::default()
        };
        assert!(
            ensure_clickpipe_has_ingestion_settings(&object_storage, "svc-1", "pipe-1").is_ok()
        );
        assert!(
            ensure_clickpipe_has_ingestion_settings(&ClickPipe::default(), "svc-1", "pipe-1")
                .is_ok()
        );
    }
}

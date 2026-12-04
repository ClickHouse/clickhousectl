mod cli;
mod client;
mod create;
mod destination;
mod manage;
mod schema_discover;
mod settings;
mod sources;
mod table_mapping;
#[cfg(test)]
mod test_support;
mod update;

use super::permissions::{CLICKHOUSE_BY_NAME, Conditional, Declaration as Permission};
use clickhouse_cloud_api::meta::operations as op;

/// The ClickPipe list a `--clickpipe <NAME>` lookup reads.
const CLICKPIPE_BY_NAME: Conditional =
    Conditional::name_lookup("clickpipe", &[&op::CLICK_PIPE_GET_LIST]);

/// Service and ClickPipe name lookups, for commands that take `--clickpipe`.
const PIPE_BY_NAME: &[Conditional] = &[CLICKHOUSE_BY_NAME, CLICKPIPE_BY_NAME];

/// `--wait` on a pipe: the `clickpipe get` its `next` polls.
const WAIT_FOR_PIPE: Conditional = Conditional::flag("wait", &[&op::CLICK_PIPE_GET]);

/// [`PIPE_BY_NAME`] plus [`WAIT_FOR_PIPE`], for `start`, `stop` and `resync`.
const PIPE_WAIT: &[Conditional] = &[CLICKHOUSE_BY_NAME, CLICKPIPE_BY_NAME, WAIT_FOR_PIPE];

/// The service lookup plus [`WAIT_FOR_PIPE`], for every `clickpipe create`.
const CREATE_WAIT: &[Conditional] = &[CLICKHOUSE_BY_NAME, WAIT_FOR_PIPE];

pub(super) const PERMISSIONS: &[Permission] = &[
    Permission::api("clickpipe list", &[&op::CLICK_PIPE_GET_LIST]).when(&[CLICKHOUSE_BY_NAME]),
    Permission::api("clickpipe get", &[&op::CLICK_PIPE_GET]).when(PIPE_BY_NAME),
    Permission::api("clickpipe update", &[&op::CLICK_PIPE_UPDATE]).when(PIPE_BY_NAME),
    Permission::api("clickpipe delete", &[&op::CLICK_PIPE_DELETE]).when(PIPE_BY_NAME),
    Permission::api("clickpipe start", &[&op::CLICK_PIPE_STATE_UPDATE]).when(PIPE_WAIT),
    Permission::api("clickpipe stop", &[&op::CLICK_PIPE_STATE_UPDATE]).when(PIPE_WAIT),
    Permission::api("clickpipe resync", &[&op::CLICK_PIPE_STATE_UPDATE]).when(PIPE_WAIT),
    Permission::api("clickpipe scale", &[&op::CLICK_PIPE_SCALING_UPDATE]).when(PIPE_BY_NAME),
    Permission::api(
        "clickpipe cdc-scaling get",
        &[&op::CLICK_PIPE_CDC_SCALING_GET],
    )
    .when(&[CLICKHOUSE_BY_NAME]),
    Permission::api(
        "clickpipe cdc-scaling update",
        &[&op::CLICK_PIPE_CDC_SCALING_UPDATE],
    )
    .when(&[
        CLICKHOUSE_BY_NAME,
        Conditional::flag("wait", &[&op::CLICK_PIPE_CDC_SCALING_GET]),
    ]),
    Permission::api(
        "clickpipe settings get",
        &[&op::CLICK_PIPE_GET, &op::CLICK_PIPE_SETTINGS_GET],
    )
    .when(PIPE_BY_NAME),
    Permission::api(
        "clickpipe context get",
        &[&op::CLICK_PIPES_SERVICE_CONTEXT_GET],
    )
    .when(&[CLICKHOUSE_BY_NAME]),
    Permission::api(
        "clickpipe settings update",
        &[&op::CLICK_PIPE_GET, &op::CLICK_PIPE_SETTINGS_UPDATE],
    )
    .when(&[
        CLICKHOUSE_BY_NAME,
        CLICKPIPE_BY_NAME,
        Conditional::new(
            "Kafka: keep read-committed",
            &[&op::CLICK_PIPE_SETTINGS_GET],
        ),
    ]),
    Permission::api(
        "clickpipe schema-discover kafka",
        &[&op::CLICK_PIPE_SCHEMA_DISCOVERY],
    )
    .when(&[CLICKHOUSE_BY_NAME]),
    Permission::api(
        "clickpipe schema-discover kinesis",
        &[&op::CLICK_PIPE_SCHEMA_DISCOVERY],
    )
    .when(&[CLICKHOUSE_BY_NAME]),
    Permission::api(
        "clickpipe schema-discover object-storage",
        &[&op::CLICK_PIPE_SCHEMA_DISCOVERY],
    )
    .when(&[CLICKHOUSE_BY_NAME]),
    Permission::api(
        "clickpipe schema-discover pubsub",
        &[&op::CLICK_PIPE_SCHEMA_DISCOVERY],
    )
    .when(&[CLICKHOUSE_BY_NAME]),
    Permission::api("clickpipe create object-storage", &[&op::CLICK_PIPE_CREATE]).when(CREATE_WAIT),
    Permission::api("clickpipe create kafka", &[&op::CLICK_PIPE_CREATE]).when(CREATE_WAIT),
    Permission::api("clickpipe create kinesis", &[&op::CLICK_PIPE_CREATE]).when(CREATE_WAIT),
    Permission::api("clickpipe create postgres", &[&op::CLICK_PIPE_CREATE]).when(CREATE_WAIT),
    Permission::api("clickpipe create mysql", &[&op::CLICK_PIPE_CREATE]).when(CREATE_WAIT),
    Permission::api("clickpipe create mongodb", &[&op::CLICK_PIPE_CREATE]).when(CREATE_WAIT),
    Permission::api("clickpipe create bigquery", &[&op::CLICK_PIPE_CREATE]).when(CREATE_WAIT),
    Permission::api("clickpipe create pubsub", &[&op::CLICK_PIPE_CREATE]).when(CREATE_WAIT),
];

use crate::cloud::client::{CloudClient, CloudError, ResourceKind, Result as CloudResult, Scope};
use crate::cloud::selectors::{IdPattern, ResourceFlag};
use crate::cloud::shared::resolve_org_id;
pub use cli::ClickPipeCommands;
use cli::{
    ClickPipeCdcScalingCommands, ClickPipeContextCommands, ClickPipeCreateCommands,
    ClickPipeSettingsCommands, ClickPipeTarget,
};

/// `--clickpipe <ID_OR_NAME>`: ClickPipe IDs are UUIDs.
const CLICKPIPE: ResourceFlag =
    ResourceFlag::new("clickpipe", ResourceKind::ClickPipe, IdPattern::UUID);
use manage::{
    CdcScalingValues, ClickPipeLifecycleCommand, clickpipe_cdc_scaling_get,
    clickpipe_cdc_scaling_update, clickpipe_context_get, clickpipe_delete, clickpipe_get,
    clickpipe_list, clickpipe_scale, clickpipe_state,
};
use schema_discover::clickpipe_schema_discover;
use settings::{clickpipe_settings_get, clickpipe_settings_update};
use sources::bigquery::clickpipe_create_bigquery;
use sources::kafka::clickpipe_create_kafka;
use sources::kinesis::clickpipe_create_kinesis;
use sources::mongodb::clickpipe_create_mongodb;
use sources::mysql::clickpipe_create_mysql;
use sources::object_storage::clickpipe_create_object_storage;
use sources::postgres::clickpipe_create_postgres;
use sources::pubsub::clickpipe_create_pubsub;
use update::clickpipe_update;

pub async fn run(client: &CloudClient, command: ClickPipeCommands, json: bool) -> CloudResult<()> {
    match command {
        ClickPipeCommands::List { service } => {
            clickpipe_list(client, &service.resolve(client).await?, json).await
        }
        ClickPipeCommands::Get { target } => {
            let (service_id, clickpipe_id) = target.resolve(client).await?;
            clickpipe_get(client, &service_id, &clickpipe_id, json).await
        }
        ClickPipeCommands::Update {
            target,
            config_file,
        } => {
            let (service_id, clickpipe_id) = target.resolve(client).await?;
            clickpipe_update(client, &service_id, &clickpipe_id, &config_file, json).await
        }
        ClickPipeCommands::Delete { target } => {
            let (service_id, clickpipe_id) = target.resolve(client).await?;
            clickpipe_delete(client, &service_id, &clickpipe_id, json).await
        }
        ClickPipeCommands::Start { target, wait } => {
            let (service_id, clickpipe_id) = target.resolve(client).await?;
            let command = ClickPipeLifecycleCommand::Start;
            clickpipe_state(client, &service_id, &clickpipe_id, command, wait, json).await
        }
        ClickPipeCommands::Stop { target, wait } => {
            let (service_id, clickpipe_id) = target.resolve(client).await?;
            let command = ClickPipeLifecycleCommand::Stop;
            clickpipe_state(client, &service_id, &clickpipe_id, command, wait, json).await
        }
        ClickPipeCommands::Resync { target, wait } => {
            let (service_id, clickpipe_id) = target.resolve(client).await?;
            let command = ClickPipeLifecycleCommand::Resync;
            clickpipe_state(client, &service_id, &clickpipe_id, command, wait, json).await
        }
        ClickPipeCommands::Scale {
            target,
            replicas,
            cpu_millicores,
            memory_gb,
        } => {
            let (service_id, clickpipe_id) = target.resolve(client).await?;
            clickpipe_scale(
                client,
                &service_id,
                &clickpipe_id,
                replicas,
                cpu_millicores,
                memory_gb,
                json,
            )
            .await
        }
        ClickPipeCommands::CdcScaling { command } => match command {
            ClickPipeCdcScalingCommands::Get { service } => {
                clickpipe_cdc_scaling_get(client, &service.resolve(client).await?, json).await
            }
            ClickPipeCdcScalingCommands::Update {
                service,
                cpu_millicores,
                memory_gb,
                wait,
            } => {
                let values = CdcScalingValues {
                    cpu_millicores,
                    memory_gb,
                };
                let service_id = service.resolve(client).await?;
                clickpipe_cdc_scaling_update(client, &service_id, &values, wait, json).await
            }
        },
        ClickPipeCommands::Settings { command } => match command {
            ClickPipeSettingsCommands::Get { target } => {
                let (service_id, clickpipe_id) = target.resolve(client).await?;
                clickpipe_settings_get(client, &service_id, &clickpipe_id, json).await
            }
            ClickPipeSettingsCommands::Update { target, settings } => {
                let (service_id, clickpipe_id) = target.resolve(client).await?;
                clickpipe_settings_update(client, &service_id, &clickpipe_id, &settings, json).await
            }
        },
        ClickPipeCommands::Context { command } => match command {
            ClickPipeContextCommands::Get { service } => {
                clickpipe_context_get(client, &service.resolve(client).await?, json).await
            }
        },
        ClickPipeCommands::SchemaDiscover { command } => {
            clickpipe_schema_discover(client, &command, json).await
        }
        ClickPipeCommands::ReversePrivateEndpoint { command } => {
            crate::cloud::clickpipe_endpoints::run(client, command, json).await
        }
        ClickPipeCommands::Create { command } => match command {
            ClickPipeCreateCommands::ObjectStorage(args) => {
                clickpipe_create_object_storage(client, &args, json).await
            }
            ClickPipeCreateCommands::Kafka(args) => {
                clickpipe_create_kafka(client, &args, json).await
            }
            ClickPipeCreateCommands::Kinesis(args) => {
                clickpipe_create_kinesis(client, &args, json).await
            }
            ClickPipeCreateCommands::Postgres(args) => {
                clickpipe_create_postgres(client, &args, json).await
            }
            ClickPipeCreateCommands::MySQL(args) => {
                clickpipe_create_mysql(client, &args, json).await
            }
            ClickPipeCreateCommands::MongoDB(args) => {
                clickpipe_create_mongodb(client, &args, json).await
            }
            ClickPipeCreateCommands::BigQuery(args) => {
                clickpipe_create_bigquery(client, &args, json).await
            }
            ClickPipeCreateCommands::PubSub(args) => {
                clickpipe_create_pubsub(client, &args, json).await
            }
        },
    }
}

impl ClickPipeTarget {
    /// The service and ClickPipe IDs this target names.
    async fn resolve(&self, client: &CloudClient) -> CloudResult<(String, String)> {
        let service_id = self.service.resolve(client).await?;
        let org_id = resolve_org_id(client).await?;
        let scope = Scope::Service {
            org_id: &org_id,
            service_id: &service_id,
        };
        let clickpipe_id = CLICKPIPE
            .resolve(scope, &self.clickpipe, || async {
                let rows = client.list_clickpipes(&org_id, &service_id).await?;
                Ok(rows.into_iter().map(|row| (row.name, row.id)).collect())
            })
            .await?;
        Ok((service_id, clickpipe_id))
    }
}

/// Classified source of a fetched ClickPipe.
///
/// [`Self::Absent`] covers missing or unrecognized source arms: settings commands
/// defer to the API unless a Kafka-only setting was explicitly requested.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ClickPipeSourceKind {
    Kafka,
    Kinesis,
    PubSub,
    ObjectStorage,
    Postgres,
    MySql,
    MongoDb,
    BigQuery,
    Absent,
}

impl ClickPipeSourceKind {
    fn is_kafka(self) -> bool {
        self == Self::Kafka
    }

    fn database_source_label(self) -> Option<&'static str> {
        match self {
            Self::Postgres => Some("Postgres CDC"),
            Self::MySql => Some("MySQL CDC"),
            Self::MongoDb => Some("MongoDB CDC"),
            Self::BigQuery => Some("BigQuery"),
            Self::Kafka | Self::Kinesis | Self::PubSub | Self::ObjectStorage | Self::Absent => None,
        }
    }
}

/// Streaming and object-storage arms are checked before database arms so a
/// response with multiple arms stays eligible for settings commands.
fn classify_clickpipe_source(
    clickpipe: &clickhouse_cloud_api::models::ClickPipe,
) -> ClickPipeSourceKind {
    let Some(source) = clickpipe.source.as_ref() else {
        return ClickPipeSourceKind::Absent;
    };
    if source.kafka.is_some() {
        ClickPipeSourceKind::Kafka
    } else if source.kinesis.is_some() {
        ClickPipeSourceKind::Kinesis
    } else if source.pubsub.is_some() {
        ClickPipeSourceKind::PubSub
    } else if source.object_storage.is_some() {
        ClickPipeSourceKind::ObjectStorage
    } else if source.postgres.is_some() {
        ClickPipeSourceKind::Postgres
    } else if source.mysql.is_some() {
        ClickPipeSourceKind::MySql
    } else if source.mongodb.is_some() {
        ClickPipeSourceKind::MongoDb
    } else if source.bigquery.is_some() {
        ClickPipeSourceKind::BigQuery
    } else {
        ClickPipeSourceKind::Absent
    }
}

/// Deserialize a CLI string into a library enum; unknown values fall into
/// the enum's `Unknown(String)` variant unless the caller checks for it.
fn parse_enum<T: serde::de::DeserializeOwned>(value: &str) -> CloudResult<T> {
    serde_json::from_value(serde_json::Value::String(value.to_string()))
        .map_err(|error| CloudError::usage(format!("invalid value '{}': {}", value, error)))
}

/// `None` for an empty list, so an optional array field is omitted from the
/// request rather than sent as `[]`.
fn non_empty<T>(items: Vec<T>) -> Option<Vec<T>> {
    (!items.is_empty()).then_some(items)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_every_clickpipe_source_and_an_absent_one() {
        use clickhouse_cloud_api::models::{
            ClickPipe, ClickPipeBigQuerySource, ClickPipeKafkaSource, ClickPipeKinesisSource,
            ClickPipeMongoDBSource, ClickPipeMySQLSource, ClickPipeObjectStorageSource,
            ClickPipePostgresSource, ClickPipePubSubSource, ClickPipeSource,
        };

        fn pipe(source: ClickPipeSource) -> ClickPipe {
            ClickPipe {
                source: Some(source),
                ..Default::default()
            }
        }

        let cases: Vec<(ClickPipe, ClickPipeSourceKind)> = vec![
            (
                pipe(ClickPipeSource {
                    kafka: Some(ClickPipeKafkaSource::default()),
                    ..Default::default()
                }),
                ClickPipeSourceKind::Kafka,
            ),
            (
                pipe(ClickPipeSource {
                    kinesis: Some(ClickPipeKinesisSource::default()),
                    ..Default::default()
                }),
                ClickPipeSourceKind::Kinesis,
            ),
            (
                pipe(ClickPipeSource {
                    pubsub: Some(ClickPipePubSubSource::default()),
                    ..Default::default()
                }),
                ClickPipeSourceKind::PubSub,
            ),
            (
                pipe(ClickPipeSource {
                    object_storage: Some(ClickPipeObjectStorageSource::default()),
                    ..Default::default()
                }),
                ClickPipeSourceKind::ObjectStorage,
            ),
            (
                pipe(ClickPipeSource {
                    postgres: Some(ClickPipePostgresSource::default()),
                    ..Default::default()
                }),
                ClickPipeSourceKind::Postgres,
            ),
            (
                pipe(ClickPipeSource {
                    mysql: Some(ClickPipeMySQLSource::default()),
                    ..Default::default()
                }),
                ClickPipeSourceKind::MySql,
            ),
            (
                pipe(ClickPipeSource {
                    mongodb: Some(ClickPipeMongoDBSource::default()),
                    ..Default::default()
                }),
                ClickPipeSourceKind::MongoDb,
            ),
            (
                pipe(ClickPipeSource {
                    bigquery: Some(ClickPipeBigQuerySource::default()),
                    ..Default::default()
                }),
                ClickPipeSourceKind::BigQuery,
            ),
            (ClickPipe::default(), ClickPipeSourceKind::Absent),
            (
                pipe(ClickPipeSource::default()),
                ClickPipeSourceKind::Absent,
            ),
        ];

        for (clickpipe, expected) in &cases {
            assert_eq!(classify_clickpipe_source(clickpipe), *expected);
        }

        for (clickpipe, expected) in &cases {
            assert_eq!(
                classify_clickpipe_source(clickpipe).is_kafka(),
                *expected == ClickPipeSourceKind::Kafka,
            );
        }
    }
}

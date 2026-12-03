use super::permissions::{
    CLICKHOUSE_BY_NAME, CONFIRM_SERVICE, Conditional, Declaration as Permission,
};
use clickhouse_cloud_api::meta::operations as op;

/// The endpoint list an `--endpoint <NAME>` lookup reads.
const ENDPOINT_BY_NAME: Conditional =
    Conditional::name_lookup("endpoint", &[&op::QUERY_API_ENDPOINT_LIST]);

pub(super) const PERMISSIONS: &[Permission] = &[
    Permission::api("query-api-endpoint list", &[&op::QUERY_API_ENDPOINT_LIST])
        .when(&[CLICKHOUSE_BY_NAME]),
    Permission::api("query-api-endpoint get", &[&op::QUERY_API_ENDPOINT_GET]).when(&[
        CLICKHOUSE_BY_NAME,
        ENDPOINT_BY_NAME,
        CONFIRM_SERVICE,
    ]),
    Permission::api(
        "query-api-endpoint create",
        &[&op::QUERY_API_ENDPOINT_CREATE],
    )
    .when(&[CLICKHOUSE_BY_NAME, CONFIRM_SERVICE]),
    Permission::api(
        "query-api-endpoint update",
        &[&op::QUERY_API_ENDPOINT_UPDATE],
    )
    .when(&[CLICKHOUSE_BY_NAME, ENDPOINT_BY_NAME, CONFIRM_SERVICE]),
    Permission::api(
        "query-api-endpoint delete",
        &[&op::QUERY_API_ENDPOINT_DELETE],
    )
    .when(&[CLICKHOUSE_BY_NAME, ENDPOINT_BY_NAME, CONFIRM_SERVICE]),
];

/// `--endpoint <ID_OR_NAME>`: Query API endpoint IDs are UUIDs.
const ENDPOINT: ResourceFlag =
    ResourceFlag::new("endpoint", ResourceKind::QueryApiEndpoint, IdPattern::UUID);

use crate::cloud::client::{
    CloudClient, CloudError, LookupPage, ResourceKind, ResourceLookup, Result as CloudResult, Scope,
};
use crate::cloud::config::{deserialize_strict_config, read_config_value};
use crate::cloud::output::{ABSENT, or_absent, print_human};
use crate::cloud::selectors::{ClickHouseSelector, IdPattern, ResourceFlag};
use crate::cloud::shared::resolve_org_id;
use crate::cloud::types::DeleteResponse;
use clap::builder::NonEmptyStringValueParser;
use clap::{Args, Subcommand};
use clickhouse_cloud_api::models::{
    Pagination, PublicQueryApiEndpoint, PublicQueryApiEndpointListItem,
    PublicQueryApiEndpointRequest, QueryApiEndpointListResponse,
};
use serde::Serialize;
use serde_json::Value;
use tabled::{Table, Tabled, settings::Style};

#[derive(Args)]
pub struct QueryApiEndpointArgs {
    #[command(subcommand)]
    command: QueryApiEndpointCommands,
}

const ENDPOINT_BODY_CONTEXT: &str = "\
CONTEXT FOR AGENTS:
  Requires name, sql, database, apiKeyIds (management key IDs from `cloud key list`) and roles;
  parameters (placeholder name to default value) and allowedOrigins are optional.";

const ENDPOINT_UPDATE_CONTEXT: &str = "\
CONTEXT FOR AGENTS:
  Requires name, sql, database, apiKeyIds (management key IDs from `cloud key list`) and roles;
  parameters (placeholder name to default value) and allowedOrigins are optional.
  Supply the complete definition; omitted parameters and allowedOrigins reset to empty.";

#[derive(Subcommand)]
pub enum QueryApiEndpointCommands {
    /// List Query API endpoints
    List {
        #[command(flatten)]
        service: ClickHouseSelector,
        /// Cursor from pagination.nextCursor
        #[arg(long, allow_hyphen_values = true)]
        cursor: Option<String>,
        /// Maximum records per page (1–100)
        #[arg(long, allow_negative_numbers = true, value_parser = clap::value_parser!(i64).range(1..=100))]
        limit: Option<i64>,
    },
    /// Get Query API endpoint details
    Get(QueryApiEndpointTarget),
    /// Create a Query API endpoint
    #[command(after_help = ENDPOINT_BODY_CONTEXT)]
    Create(QueryApiEndpointCreateArgs),
    /// Update a Query API endpoint
    #[command(after_help = ENDPOINT_UPDATE_CONTEXT)]
    Update {
        #[command(flatten)]
        target: QueryApiEndpointTarget,
        #[command(flatten)]
        input: QueryApiEndpointConfigArgs,
    },
    /// Delete a Query API endpoint
    Delete(QueryApiEndpointTarget),
}

#[derive(Args)]
pub struct QueryApiEndpointTarget {
    #[command(flatten)]
    service: ClickHouseSelector,
    /// Query API endpoint ID or exact name (from `cloud query-api-endpoint list`)
    #[arg(
        long = "endpoint",
        value_name = "ID_OR_NAME",
        value_parser = NonEmptyStringValueParser::new()
    )]
    endpoint: String,
}

#[derive(Args)]
pub struct QueryApiEndpointConfigArgs {
    /// Complete JSON definition (file path or - for stdin)
    #[arg(long = "file", alias = "config-file", value_name = "PATH")]
    config_file: String,
}

#[derive(Args)]
pub struct QueryApiEndpointCreateArgs {
    #[command(flatten)]
    service: ClickHouseSelector,
    #[command(flatten)]
    input: QueryApiEndpointConfigArgs,
}

impl QueryApiEndpointArgs {
    pub fn is_write(&self) -> bool {
        match &self.command {
            QueryApiEndpointCommands::List { .. } | QueryApiEndpointCommands::Get(_) => false,
            QueryApiEndpointCommands::Create(_)
            | QueryApiEndpointCommands::Update { .. }
            | QueryApiEndpointCommands::Delete(_) => true,
        }
    }
}

pub async fn run(client: &CloudClient, args: QueryApiEndpointArgs, json: bool) -> CloudResult<()> {
    match args.command {
        QueryApiEndpointCommands::Create(input) => {
            let config_file = &input.input.config_file;
            let request =
                build_query_api_endpoint_request(read_config_value(config_file)?, config_file)?;
            let service = input.service.resolve(client).await?;
            let org = resolve_org_id(client).await?;
            output(
                &client
                    .create_query_api_endpoint(&org, &service, &request)
                    .await?,
                json,
            )
        }
        QueryApiEndpointCommands::Update { target, input } => {
            let config_file = &input.config_file;
            let request =
                build_query_api_endpoint_request(read_config_value(config_file)?, config_file)?;
            let (org, service, endpoint) = target.resolve(client).await?;
            output(
                &client
                    .update_query_api_endpoint(&org, &service, &endpoint, &request)
                    .await?,
                json,
            )
        }
        QueryApiEndpointCommands::List {
            service,
            cursor,
            limit,
        } => {
            let service = service.resolve(client).await?;
            let org = resolve_org_id(client).await?;
            let data = client
                .list_query_api_endpoints(&org, &service, cursor.as_deref(), limit)
                .await?;
            if json {
                output(&data, true)
            } else {
                print_endpoints(data);
                Ok(())
            }
        }
        QueryApiEndpointCommands::Get(target) => {
            let (org, service, endpoint) = target.resolve(client).await?;
            output(
                &client
                    .get_query_api_endpoint(&org, &service, &endpoint)
                    .await?,
                json,
            )
        }
        QueryApiEndpointCommands::Delete(target) => {
            let (org, service, endpoint) = target.resolve(client).await?;
            let data = client
                .delete_query_api_endpoint(&org, &service, &endpoint)
                .await?;
            if json {
                output(&data, true)
            } else {
                println!("Deleted Query API endpoint {endpoint}");
                Ok(())
            }
        }
    }
}

impl QueryApiEndpointTarget {
    /// The organization, service, and endpoint IDs this target names.
    async fn resolve(&self, client: &CloudClient) -> CloudResult<(String, String, String)> {
        let service = self.service.resolve(client).await?;
        let org = resolve_org_id(client).await?;
        let scope = Scope::Service {
            org_id: &org,
            service_id: &service,
        };
        let endpoint = ENDPOINT
            .resolve(scope, &self.endpoint, || async {
                let rows = CloudClient::collect_lookup_pages(
                    "endpoint",
                    |cursor| {
                        let (org, service) = (org.as_str(), service.as_str());
                        async move {
                            let page = client
                                .list_query_api_endpoints(
                                    org,
                                    service,
                                    cursor.as_deref(),
                                    Some(100),
                                )
                                .await?;
                            let items = page.items.ok_or_else(|| {
                                CloudError::new("endpoint list response is missing items")
                            })?;
                            let pagination = page.pagination.ok_or_else(|| {
                                CloudError::new("endpoint list response is missing pagination")
                            })?;
                            Ok(LookupPage {
                                items,
                                total_count: pagination.total_records,
                                next_cursor: pagination.next_cursor,
                            })
                        }
                    },
                    |item: &PublicQueryApiEndpointListItem| item.id,
                )
                .await?;
                Ok(rows.into_iter().map(|row| (row.name, row.id)).collect())
            })
            .await?;
        Ok((org, service, endpoint))
    }
}

fn output<T: Serialize>(data: &T, json: bool) -> CloudResult<()> {
    if json {
        println!("{}", serde_json::to_string_pretty(data)?);
    } else {
        print_human(data)?;
    }
    Ok(())
}

fn print_endpoints(data: QueryApiEndpointListResponse) {
    #[derive(Tabled)]
    struct Row {
        id: String,
        name: String,
        database: String,
        owner_type: String,
        url: String,
    }
    match data.items {
        Some(items) if items.is_empty() => println!("No Query API endpoints found"),
        Some(items) => {
            let rows = items.into_iter().map(|item| Row {
                id: or_absent(item.id),
                name: or_absent(item.name),
                database: or_absent(item.database),
                owner_type: or_absent(item.owner_type),
                url: or_absent(item.url),
            });
            println!("{}", Table::new(rows).with(Style::rounded()));
        }
        None => println!("Query API endpoints: {ABSENT}"),
    }
    if let Some(cursor) = data
        .pagination
        .and_then(|pagination| pagination.next_cursor)
    {
        println!("Next cursor: {cursor}");
    }
}

fn build_query_api_endpoint_request(
    value: Value,
    source: &str,
) -> CloudResult<PublicQueryApiEndpointRequest> {
    let request: PublicQueryApiEndpointRequest = deserialize_strict_config(value, source)?;
    for (field, value) in [
        ("name", &request.name),
        ("sql", &request.sql),
        ("database", &request.database),
    ] {
        if value.trim().is_empty() {
            return Err(CloudError::usage(format!(
                "`{field}` must contain a non-whitespace character"
            )));
        }
    }
    if request.sql.chars().count() > 4_194_304 {
        return Err(CloudError::usage(
            "`sql` must contain at most 4194304 characters",
        ));
    }
    if request.api_key_ids.is_empty() {
        return Err(CloudError::usage(
            "`apiKeyIds` must contain at least one API key ID",
        ));
    }
    if request.roles.is_empty() || request.roles.iter().any(String::is_empty) {
        return Err(CloudError::usage(
            "`roles` must contain at least one nonempty role and no empty roles",
        ));
    }
    Ok(request)
}

impl CloudClient {
    async fn create_query_api_endpoint(
        &self,
        org: &str,
        service: &str,
        body: &PublicQueryApiEndpointRequest,
    ) -> CloudResult<PublicQueryApiEndpoint> {
        let response = self
            .request_on_service(
                org,
                service,
                self.api().query_api_endpoint_create(org, service, body),
            )
            .await?;
        Self::unwrap_response(response)
    }
    async fn update_query_api_endpoint(
        &self,
        org: &str,
        service: &str,
        endpoint: &str,
        body: &PublicQueryApiEndpointRequest,
    ) -> CloudResult<PublicQueryApiEndpoint> {
        let response = self
            .request_in_service(
                ResourceLookup::in_service(ResourceKind::QueryApiEndpoint, endpoint, org, service),
                self.api()
                    .query_api_endpoint_update(org, service, endpoint, body),
            )
            .await?;
        Self::unwrap_response(response)
    }
    async fn get_query_api_endpoint(
        &self,
        org: &str,
        service: &str,
        endpoint: &str,
    ) -> CloudResult<PublicQueryApiEndpoint> {
        let response = self
            .request_in_service(
                ResourceLookup::in_service(ResourceKind::QueryApiEndpoint, endpoint, org, service),
                self.api().query_api_endpoint_get(org, service, endpoint),
            )
            .await?;
        Self::unwrap_response(response)
    }
    async fn list_query_api_endpoints(
        &self,
        org: &str,
        service: &str,
        cursor: Option<&str>,
        limit: Option<i64>,
    ) -> CloudResult<QueryApiEndpointListResponse> {
        let mut response = self
            .api()
            .query_api_endpoint_list(org, service, cursor, limit)
            .await
            .map_err(|error| {
                self.convert_error_for_resource(
                    error,
                    ResourceLookup::in_org(ResourceKind::Service, service, org),
                )
            })?;
        let pagination = Pagination {
            current_cursor: cursor.map(str::to_owned),
            limit: response.limit,
            next_cursor: response.next_cursor.take(),
            total_records: response.total_count,
        };
        Ok(QueryApiEndpointListResponse {
            items: Some(Self::unwrap_response(response)?),
            pagination: Some(pagination),
        })
    }
    async fn delete_query_api_endpoint(
        &self,
        org: &str,
        service: &str,
        endpoint: &str,
    ) -> CloudResult<DeleteResponse> {
        let response = self
            .request_in_service(
                ResourceLookup::in_service(ResourceKind::QueryApiEndpoint, endpoint, org, service),
                self.api().query_api_endpoint_delete(org, service, endpoint),
            )
            .await?;
        Ok(DeleteResponse {
            status: response.status,
            request_id: response.request_id,
        })
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn primary_json_file_argument_contract() {
        crate::cloud::config::assert_primary_json_input(
            &["cloud", "query-api-endpoint", "create"],
            "config_file",
            &["config-file"],
        );
        crate::cloud::config::assert_primary_json_input(
            &[
                "cloud",
                "query-api-endpoint",
                "update",
                "--endpoint",
                "endpoint-1",
            ],
            "config_file",
            &["config-file"],
        );
    }

    use super::*;
    use crate::cli::{Cli, Commands};
    use crate::cloud::cli::CloudCommands;
    use clap::Parser;
    use serde_json::json;

    fn minimal() -> Value {
        json!({"name": "daily totals", "sql": "SELECT 1", "database": "default", "apiKeyIds": ["00000000-0000-4000-8000-000000000001"], "roles": ["reader"]})
    }

    #[test]
    fn query_api_endpoint_builder_minimal() {
        let request = build_query_api_endpoint_request(minimal(), "definition.json").unwrap();
        assert_eq!(request.name, "daily totals");
        assert_eq!(request.sql, "SELECT 1");
        assert_eq!(request.database, "default");
        assert_eq!(
            request.api_key_ids,
            vec![uuid::Uuid::parse_str("00000000-0000-4000-8000-000000000001").unwrap()]
        );
        assert_eq!(request.roles, vec!["reader"]);
        assert!(request.parameters.is_none());
        assert!(request.allowed_origins.is_none());
    }

    #[test]
    fn query_api_endpoint_builder_maximal() {
        let mut value = minimal();
        value["parameters"] = json!({"kind": "page view", "limit": "10"});
        value["allowedOrigins"] = json!(["https://example.com", "https://other.example.com"]);
        value["roles"] = json!(["reader", "analyst"]);
        value["apiKeyIds"] = json!([
            "00000000-0000-4000-8000-000000000001",
            "00000000-0000-4000-8000-000000000002"
        ]);
        let request = build_query_api_endpoint_request(value, "definition.json").unwrap();
        assert_eq!(request.name, "daily totals");
        assert_eq!(request.sql, "SELECT 1");
        assert_eq!(request.database, "default");
        assert_eq!(request.api_key_ids.len(), 2);
        assert_eq!(
            request.api_key_ids[1].to_string(),
            "00000000-0000-4000-8000-000000000002"
        );
        assert_eq!(request.roles, vec!["reader", "analyst"]);
        let parameters = request.parameters.unwrap();
        assert_eq!(parameters.len(), 2);
        assert_eq!(parameters["kind"], "page view");
        assert_eq!(parameters["limit"], "10");
        assert_eq!(
            request.allowed_origins.unwrap(),
            vec!["https://example.com", "https://other.example.com"]
        );
    }

    #[test]
    fn query_api_endpoint_builder_rejects_invalid_definitions() {
        for field in ["name", "sql", "database", "apiKeyIds", "roles"] {
            let mut value = minimal();
            value.as_object_mut().unwrap().remove(field);
            assert!(
                build_query_api_endpoint_request(value, "definition.json").is_err(),
                "missing {field}"
            );
        }
        for (field, replacement) in [
            ("name", json!(" \n")),
            ("sql", json!("\t")),
            ("database", json!("")),
            ("apiKeyIds", json!([])),
            ("apiKeyIds", json!(["invalid"])),
            ("roles", json!([])),
            ("roles", json!(["reader", ""])),
            ("parameters", json!({"limit": 10})),
            ("allowedOrigins", json!([true])),
            ("unknownField", json!(true)),
        ] {
            let mut value = minimal();
            value[field] = replacement;
            assert!(
                build_query_api_endpoint_request(value, "definition.json").is_err(),
                "invalid {field}"
            );
        }
    }

    #[test]
    fn query_api_endpoint_body_errors_name_the_file_and_path() {
        let mut value = minimal();
        value["allowedOrigins"] = json!([true]);
        let error = build_query_api_endpoint_request(value, "private/definition.json").unwrap_err();
        assert_eq!(error.kind, crate::cloud::client::CloudErrorKind::Usage);
        assert!(error.message.contains("private/definition.json"), "{error}");
        assert!(error.message.contains("`allowedOrigins[0]`"), "{error}");
    }

    #[test]
    fn query_api_endpoint_builder_counts_sql_characters() {
        let mut value = minimal();
        value["sql"] = json!("é".repeat(4_194_304));
        assert!(build_query_api_endpoint_request(value.clone(), "definition.json").is_ok());
        value["sql"] = json!("é".repeat(4_194_305));
        assert!(build_query_api_endpoint_request(value, "definition.json").is_err());
    }

    fn try_parse(extra: &[&str]) -> Result<Cli, clap::Error> {
        let mut args = vec!["chctl", "cloud", "query-api-endpoint"];
        args.extend_from_slice(extra);
        Cli::try_parse_from(args)
    }

    fn parse(extra: &[&str]) -> QueryApiEndpointArgs {
        let cli = try_parse(extra).unwrap();
        let Commands::Cloud(cloud) = cli.command else {
            panic!("cloud command")
        };
        crate::cloud::cli::tests::assert_org_selector(&cloud, extra);
        let CloudCommands::QueryApiEndpoint(args) = cloud.command else {
            panic!("endpoint command")
        };
        args
    }

    #[test]
    fn query_api_endpoint_clap_classifies_reads_and_writes() {
        for (args, write) in [
            (vec!["list"], false),
            (vec!["get", "--endpoint", "endpoint"], false),
            (vec!["create", "--file", "definition.json"], true),
            (
                vec!["update", "--endpoint", "endpoint", "--file", "-"],
                true,
            ),
            (vec!["delete", "--endpoint", "endpoint"], true),
        ] {
            assert_eq!(parse(&args).is_write(), write);
        }
    }

    #[test]
    fn query_api_endpoint_clap_parses_config_targets_and_org_placement() {
        use clap::error::ErrorKind;
        let args = parse(&[
            "--org",
            "org",
            "create",
            "--clickhouse",
            "svc",
            "--file",
            "definition.json",
        ]);
        let QueryApiEndpointCommands::Create(input) = args.command else {
            panic!("create")
        };
        assert_eq!(input.service.clickhouse.as_deref(), Some("svc"));
        assert_eq!(input.input.config_file, "definition.json");
        let QueryApiEndpointCommands::Create(input) =
            parse(&["create", "--file", "definition.json"]).command
        else {
            panic!("create")
        };
        assert!(input.service.clickhouse.is_none());

        let args = parse(&[
            "update",
            "--endpoint",
            "daily totals",
            "--file",
            "-",
            "--org",
            "org",
        ]);
        let QueryApiEndpointCommands::Update { target, input } = args.command else {
            panic!("update")
        };
        assert!(target.service.clickhouse.is_none());
        assert_eq!(target.endpoint, "daily totals");
        assert_eq!(input.config_file, "-");
        for command in ["get", "delete"] {
            let args = parse(&[command, "--clickhouse", "svc", "--endpoint", "endpoint"]);
            let target = match args.command {
                QueryApiEndpointCommands::Get(target)
                | QueryApiEndpointCommands::Delete(target) => target,
                _ => panic!("target"),
            };
            assert_eq!(target.service.clickhouse.as_deref(), Some("svc"));
            assert_eq!(target.endpoint, "endpoint");
            for (args, kind) in [
                (vec![command], ErrorKind::MissingRequiredArgument),
                (vec![command, "endpoint"], ErrorKind::UnknownArgument),
                (
                    vec![command, "--endpoint", "e", "--name", "e"],
                    ErrorKind::UnknownArgument,
                ),
            ] {
                assert_eq!(try_parse(&args).err().unwrap().kind(), kind, "{args:?}");
            }
        }
    }

    #[test]
    fn query_api_endpoint_clap_pagination_defaults_and_bounds() {
        let QueryApiEndpointCommands::List {
            service,
            cursor,
            limit,
        } = parse(&["list"]).command
        else {
            panic!("list")
        };
        assert!(service.clickhouse.is_none());
        assert!(cursor.is_none());
        assert!(limit.is_none());
        for limit_value in ["1", "100"] {
            let QueryApiEndpointCommands::List {
                service,
                cursor,
                limit,
            } = parse(&[
                "list",
                "--clickhouse",
                "svc",
                "--cursor",
                "-next+/=",
                "--limit",
                limit_value,
            ])
            .command
            else {
                panic!("list")
            };
            assert_eq!(service.clickhouse.as_deref(), Some("svc"));
            assert_eq!(cursor.as_deref(), Some("-next+/="));
            assert_eq!(limit, Some(limit_value.parse().unwrap()));
        }
        for value in ["-1", "0", "101", "not-a-number"] {
            let error = try_parse(&["list", "--limit", value]).err().unwrap();
            assert_eq!(error.kind(), clap::error::ErrorKind::ValueValidation);
        }
        let negative_equals = try_parse(&["list", "--limit=-1"]).err().unwrap();
        assert_eq!(
            negative_equals.kind(),
            clap::error::ErrorKind::ValueValidation
        );
        for args in [vec!["create"], vec!["update", "--endpoint", "endpoint"]] {
            assert_eq!(
                try_parse(&args).err().unwrap().kind(),
                clap::error::ErrorKind::MissingRequiredArgument
            );
        }
    }

    #[tokio::test]
    async fn an_endpoint_target_uses_the_service_pin_and_resolves_an_id_or_exact_name() {
        use crate::cloud::context::PinSlot;
        use crate::cloud::context::tests::{pin, pin_service};
        use wiremock::matchers::{method, path};
        use wiremock::{Mock, MockServer, ResponseTemplate};

        const ORG: &str = "00000000-0000-4000-8000-0000000000a1";
        const PINNED: &str = "00000000-0000-4000-8000-0000000000c1";
        const FLAGGED: &str = "00000000-0000-4000-8000-0000000000c2";
        const DAILY: &str = "00000000-0000-4000-8000-0000000000e1";
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path(format!(
                "/v1/organizations/{ORG}/services/{PINNED}/query-api-endpoints"
            )))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "result": [{"id": DAILY, "name": "daily"}]
            })))
            .expect(2)
            .mount(&server)
            .await;
        let tmp = tempfile::tempdir().unwrap();
        pin(tmp.path(), &server.uri(), ORG);
        pin_service(tmp.path(), &server.uri(), PinSlot::Clickhouse, PINNED);
        let client = || CloudClient::for_tests(&server.uri(), None).with_pin_dir(tmp.path());
        let target = |service: Option<&str>, endpoint: &str| QueryApiEndpointTarget {
            service: ClickHouseSelector {
                clickhouse: service.map(str::to_owned),
            },
            endpoint: endpoint.to_owned(),
        };

        let pinned = client();
        assert_eq!(
            target(None, "daily").resolve(&pinned).await.unwrap(),
            (ORG.to_owned(), PINNED.to_owned(), DAILY.to_owned())
        );
        assert_eq!(pinned.used_pins(), [PinSlot::Org, PinSlot::Clickhouse]);

        // An ID needs no list, and an explicit --clickhouse beats the pin.
        let flagged = client();
        assert_eq!(
            target(Some(FLAGGED), DAILY)
                .resolve(&flagged)
                .await
                .unwrap(),
            (ORG.to_owned(), FLAGGED.to_owned(), DAILY.to_owned())
        );
        assert_eq!(flagged.used_pins(), [PinSlot::Org]);

        let missing = target(None, "weekly").resolve(&client()).await.unwrap_err();
        assert_eq!(
            missing.details.unwrap().command.as_deref(),
            Some(
                format!(
                    "clickhousectl cloud query-api-endpoint list --clickhouse {PINNED} --org {ORG}"
                )
                .as_str()
            )
        );
    }
}

use super::lifecycle::postgres_subject;
use crate::cloud::client::{CloudClient, Result as CloudResult};
use crate::cloud::output::{NextStep, json_with_next, or_absent};
use crate::cloud::shared::{format_rfc3339, resolve_org_id};
use crate::cloud::wait::{Completion, WaitArgs};
use clickhouse_cloud_api::models::{
    PostgresDataApi, PostgresDataApiPatchRequest, PostgresDataApiPostRequest,
};

pub(super) struct DataApiCreateInput<'a> {
    pub database: &'a str,
    pub keys_url: &'a str,
    pub issuer: &'a str,
    pub audience: Option<&'a str>,
    pub role_claim: Option<&'a str>,
}

pub(super) struct DataApiUpdateInput<'a> {
    pub keys_url: Option<&'a str>,
    pub issuer: Option<&'a str>,
    pub audience: Option<&'a str>,
    pub role_claim: Option<&'a str>,
}

pub(super) fn build_data_api_create_request(
    input: &DataApiCreateInput<'_>,
) -> PostgresDataApiPostRequest {
    PostgresDataApiPostRequest {
        database: input.database.to_string(),
        keys_url: input.keys_url.to_string(),
        issuer: input.issuer.to_string(),
        audience: input.audience.map(str::to_string),
        role_claim: input.role_claim.map(str::to_string),
    }
}

pub(super) fn build_data_api_update_request(
    input: &DataApiUpdateInput<'_>,
) -> PostgresDataApiPatchRequest {
    PostgresDataApiPatchRequest {
        keys_url: input.keys_url.map(str::to_string),
        issuer: input.issuer.map(str::to_string),
        audience: input.audience.map(str::to_string),
        role_claim: input.role_claim.map(str::to_string),
    }
}

fn print_human(data_api: &PostgresDataApi) {
    println!("State: {}", or_absent(data_api.state.as_deref()));
    println!("Database: {}", or_absent(data_api.database.as_deref()));
    println!("URL: {}", or_absent(data_api.url.as_deref()));
    println!("Keys URL: {}", or_absent(data_api.keys_url.as_deref()));
    println!("Issuer: {}", or_absent(data_api.issuer.as_deref()));
    println!(
        "Audience: {}",
        or_absent(data_api.audience.as_deref().filter(|s| !s.is_empty()))
    );
    println!("Role claim: {}", or_absent(data_api.role_claim.as_deref()));
    println!(
        "Created: {}",
        or_absent(data_api.created_at.map(format_rfc3339))
    );
}

fn print_data_api(data_api: &PostgresDataApi, json: bool) -> CloudResult<()> {
    if json {
        println!("{}", serde_json::to_string_pretty(data_api)?);
    } else {
        print_human(data_api);
    }
    Ok(())
}

/// The Data API is `provisioning` for a few minutes after it is turned on,
/// then `ready` once it serves requests, or `failed` / `deleting` if it will not.
fn data_api_create_next(org_id: &str, postgres_id: &str) -> NextStep {
    NextStep::poll(
        &["postgres", "data-api", "get", "--postgres", postgres_id],
        org_id,
        "state",
    )
    .until(&["ready"])
    .fail_on(&["failed", "deleting"])
    .every(15)
}

pub(super) async fn data_api_get(
    client: &CloudClient,
    postgres_id: &str,
    json: bool,
) -> CloudResult<()> {
    let org_id = resolve_org_id(client).await?;
    let data_api = client.get_postgres_data_api(&org_id, postgres_id).await?;
    print_data_api(&data_api, json)
}

pub(super) async fn data_api_create(
    client: &CloudClient,
    postgres_id: &str,
    input: &DataApiCreateInput<'_>,
    wait: WaitArgs,
    json: bool,
) -> CloudResult<()> {
    let org_id = resolve_org_id(client).await?;
    let waiter = wait.waiter(json);
    let request = build_data_api_create_request(input);
    let data_api = client
        .create_postgres_data_api(&org_id, postgres_id, &request)
        .await?;
    let completion = Completion::new(
        postgres_subject(postgres_id, "data-api create", "the Data API creation"),
        data_api_create_next(&org_id, postgres_id),
        || client.get_postgres_data_api(&org_id, postgres_id),
    );
    waiter
        .settle(data_api, completion)
        .await
        .print(|data_api, next| {
            if json {
                println!("{}", json_with_next(&data_api, next)?);
                return Ok(());
            }
            print_human(&data_api);
            if next.is_some() {
                println!(
                    "Next: clickhousectl cloud postgres data-api get --postgres {postgres_id} \
                     (wait for state=ready)"
                );
            }
            Ok(())
        })
}

pub(super) async fn data_api_update(
    client: &CloudClient,
    postgres_id: &str,
    input: &DataApiUpdateInput<'_>,
    json: bool,
) -> CloudResult<()> {
    let org_id = resolve_org_id(client).await?;
    let request = build_data_api_update_request(input);
    let data_api = client
        .update_postgres_data_api(&org_id, postgres_id, &request)
        .await?;
    print_data_api(&data_api, json)
}

pub(super) async fn data_api_delete(
    client: &CloudClient,
    postgres_id: &str,
    json: bool,
) -> CloudResult<()> {
    let org_id = resolve_org_id(client).await?;
    // The delete endpoint returns no resource; fetch beforehand to print with `--json`.
    let data_api = client.get_postgres_data_api(&org_id, postgres_id).await?;
    client
        .delete_postgres_data_api(&org_id, postgres_id)
        .await?;
    if json {
        println!("{}", serde_json::to_string_pretty(&data_api)?);
    } else {
        println!("Data API of Postgres service {postgres_id} deleted");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn data_api_create_next_polls_the_data_api_state() {
        let next = data_api_create_next("org-1", "pg-1");
        assert_eq!(
            next.command,
            "clickhousectl cloud postgres data-api get --postgres pg-1 --org org-1 --json"
        );
        let data_api = |state: &str| {
            serde_json::to_value(PostgresDataApi {
                state: Some(state.into()),
                ..PostgresDataApi::default()
            })
            .unwrap()[next.field]
                .clone()
        };
        assert_eq!(next.until, [data_api("ready")]);
        assert_eq!(next.fail_on, [data_api("failed"), data_api("deleting")]);
        assert_eq!(next.interval_seconds, 15);
        assert_eq!(next.until_error_code, None);
    }

    #[test]
    fn create_request_supports_minimal_and_maximal_inputs() {
        let minimal = build_data_api_create_request(&DataApiCreateInput {
            database: "app",
            keys_url: "https://auth.example.com/.well-known/jwks.json",
            issuer: "https://auth.example.com/",
            audience: None,
            role_claim: None,
        });
        assert_eq!(
            serde_json::to_value(&minimal).unwrap(),
            serde_json::json!({
                "database": "app",
                "keysUrl": "https://auth.example.com/.well-known/jwks.json",
                "issuer": "https://auth.example.com/"
            })
        );

        let maximal = build_data_api_create_request(&DataApiCreateInput {
            database: "app",
            keys_url: "https://auth.example.com/.well-known/jwks.json",
            issuer: "https://auth.example.com/",
            audience: Some("my-app"),
            role_claim: Some(".app.\"role\""),
        });
        assert_eq!(
            serde_json::to_value(&maximal).unwrap(),
            serde_json::json!({
                "database": "app",
                "keysUrl": "https://auth.example.com/.well-known/jwks.json",
                "issuer": "https://auth.example.com/",
                "audience": "my-app",
                "roleClaim": ".app.\"role\""
            })
        );
    }

    #[test]
    fn update_request_omits_unset_fields_and_serializes_empty_audience_to_clear() {
        let partial = build_data_api_update_request(&DataApiUpdateInput {
            keys_url: None,
            issuer: Some("https://new-auth.example.com/"),
            audience: None,
            role_claim: None,
        });
        assert_eq!(
            serde_json::to_value(&partial).unwrap(),
            serde_json::json!({
                "issuer": "https://new-auth.example.com/"
            })
        );

        let clear_audience = build_data_api_update_request(&DataApiUpdateInput {
            keys_url: None,
            issuer: None,
            audience: Some(""),
            role_claim: None,
        });
        assert_eq!(
            serde_json::to_value(&clear_audience).unwrap(),
            serde_json::json!({
                "audience": ""
            })
        );

        let maximal = build_data_api_update_request(&DataApiUpdateInput {
            keys_url: Some("https://new-auth.example.com/.well-known/jwks.json"),
            issuer: Some("https://new-auth.example.com/"),
            audience: Some("new-aud"),
            role_claim: Some(".custom_role"),
        });
        assert_eq!(
            serde_json::to_value(&maximal).unwrap(),
            serde_json::json!({
                "keysUrl": "https://new-auth.example.com/.well-known/jwks.json",
                "issuer": "https://new-auth.example.com/",
                "audience": "new-aud",
                "roleClaim": ".custom_role"
            })
        );
    }
}

use crate::cloud::client::{CloudClient, CloudError, Result as CloudResult};
use crate::cloud::output::{or_absent, print_human};
use crate::cloud::shared::resolve_org_id;
use clickhouse_cloud_api::models::{
    PostgresJwtProvider, PostgresJwtProviderPatchRequest, PostgresJwtProviderPostRequest,
    PostgresJwtProviderSubjects,
};
use tabled::{Table, Tabled, settings::Style};

/// `SUBJECT=ROLE`, split at the last `=` so a subject may contain `=`
/// (Postgres role names in `chpg_jwt` rarely do).
pub(super) fn parse_jwt_subject(value: &str) -> Result<(String, String), String> {
    match value.rsplit_once('=') {
        Some((subject, role)) if !subject.is_empty() && !role.is_empty() => {
            Ok((subject.to_string(), role.to_string()))
        }
        _ => Err(format!("invalid subject '{value}': expected SUBJECT=ROLE")),
    }
}

/// `None` when no entry is given; a subject given twice is refused rather
/// than silently keeping one of its roles.
fn subject_map(subjects: &[(String, String)]) -> CloudResult<Option<PostgresJwtProviderSubjects>> {
    if subjects.is_empty() {
        return Ok(None);
    }
    let mut map = PostgresJwtProviderSubjects::new();
    for (subject, role) in subjects {
        if map.insert(subject.clone(), role.clone()).is_some() {
            return Err(CloudError::usage(format!(
                "--subject '{subject}' is given more than once"
            )));
        }
    }
    Ok(Some(map))
}

pub(super) struct JwtProviderCreateInput<'a> {
    pub issuer: &'a str,
    pub audience: &'a str,
    pub jwks_url: &'a str,
    pub subjects: &'a [(String, String)],
}

pub(super) struct JwtProviderUpdateInput<'a> {
    pub audience: Option<&'a str>,
    pub jwks_url: Option<&'a str>,
    pub subjects: &'a [(String, String)],
    pub clear_subjects: bool,
}

pub(super) fn build_jwt_provider_create_request(
    input: &JwtProviderCreateInput<'_>,
) -> CloudResult<PostgresJwtProviderPostRequest> {
    Ok(PostgresJwtProviderPostRequest {
        issuer: input.issuer.to_string(),
        audience: input.audience.to_string(),
        jwks_url: input.jwks_url.to_string(),
        subjects: subject_map(input.subjects)?,
    })
}

/// A PATCH: omitted fields keep their value, `--subject` replaces the whole
/// map, and `--clear-subjects` sends `null` to remove it.
pub(super) fn build_jwt_provider_update_request(
    input: &JwtProviderUpdateInput<'_>,
) -> CloudResult<PostgresJwtProviderPatchRequest> {
    let subjects = if input.clear_subjects {
        Some(None)
    } else {
        subject_map(input.subjects)?.map(Some)
    };
    Ok(PostgresJwtProviderPatchRequest {
        audience: input.audience.map(str::to_string),
        jwks_url: input.jwks_url.map(str::to_string),
        subjects,
    })
}

fn print_jwt_provider(provider: &PostgresJwtProvider, json: bool) -> CloudResult<()> {
    if json {
        println!("{}", serde_json::to_string_pretty(provider)?);
    } else {
        print_human(provider)?;
    }
    Ok(())
}

pub(super) async fn jwt_provider_list(
    client: &CloudClient,
    postgres_id: &str,
    json: bool,
) -> CloudResult<()> {
    let org_id = resolve_org_id(client).await?;
    let providers = client
        .list_postgres_jwt_providers(&org_id, postgres_id)
        .await?;

    if json {
        println!("{}", serde_json::to_string_pretty(&providers)?);
        return Ok(());
    }
    if providers.is_empty() {
        println!("No JWT providers configured");
        return Ok(());
    }
    #[derive(Tabled)]
    struct Row {
        #[tabled(rename = "ID")]
        id: String,
        #[tabled(rename = "Issuer")]
        issuer: String,
        #[tabled(rename = "Audience")]
        audience: String,
        #[tabled(rename = "JWKS URL")]
        jwks_url: String,
        #[tabled(rename = "Subjects")]
        subjects: String,
    }
    let rows = providers
        .into_iter()
        .map(|provider| Row {
            id: or_absent(provider.id),
            issuer: or_absent(provider.issuer),
            audience: or_absent(provider.audience),
            jwks_url: or_absent(provider.jwks_url),
            subjects: or_absent(provider.subjects.map(|subjects| subjects.len())),
        })
        .collect::<Vec<_>>();
    println!("{}", Table::new(rows).with(Style::markdown()));
    Ok(())
}

pub(super) async fn jwt_provider_get(
    client: &CloudClient,
    postgres_id: &str,
    jwt_provider_id: &str,
    json: bool,
) -> CloudResult<()> {
    let org_id = resolve_org_id(client).await?;
    let provider = client
        .get_postgres_jwt_provider(&org_id, postgres_id, jwt_provider_id)
        .await?;
    print_jwt_provider(&provider, json)
}

/// Takes the built request so a usage error surfaces before `--postgres` is resolved.
pub(super) async fn jwt_provider_create(
    client: &CloudClient,
    postgres_id: &str,
    request: &PostgresJwtProviderPostRequest,
    json: bool,
) -> CloudResult<()> {
    let org_id = resolve_org_id(client).await?;
    let provider = client
        .create_postgres_jwt_provider(&org_id, postgres_id, request)
        .await?;
    print_jwt_provider(&provider, json)
}

/// Takes the built request so a usage error surfaces before `--postgres` is resolved.
pub(super) async fn jwt_provider_update(
    client: &CloudClient,
    postgres_id: &str,
    jwt_provider_id: &str,
    request: &PostgresJwtProviderPatchRequest,
    json: bool,
) -> CloudResult<()> {
    let org_id = resolve_org_id(client).await?;
    let provider = client
        .update_postgres_jwt_provider(&org_id, postgres_id, jwt_provider_id, request)
        .await?;
    print_jwt_provider(&provider, json)
}

pub(super) async fn jwt_provider_delete(
    client: &CloudClient,
    postgres_id: &str,
    jwt_provider_id: &str,
    json: bool,
) -> CloudResult<()> {
    let org_id = resolve_org_id(client).await?;
    let response = client
        .delete_postgres_jwt_provider(&org_id, postgres_id, jwt_provider_id)
        .await?;

    if json {
        println!("{}", serde_json::to_string_pretty(&response)?);
    } else {
        println!("JWT provider {jwt_provider_id} deleted from Postgres service {postgres_id}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cloud::client::CloudErrorKind;

    fn subjects(entries: &[(&str, &str)]) -> Vec<(String, String)> {
        entries
            .iter()
            .map(|(subject, role)| (subject.to_string(), role.to_string()))
            .collect()
    }

    #[test]
    fn create_request_supports_minimal_and_maximal_inputs() {
        let minimal = build_jwt_provider_create_request(&JwtProviderCreateInput {
            issuer: "https://auth.example.com/",
            audience: "pg-1",
            jwks_url: "https://auth.example.com/jwks.json",
            subjects: &[],
        })
        .unwrap();
        assert_eq!(
            serde_json::to_value(&minimal).unwrap(),
            serde_json::json!({
                "issuer": "https://auth.example.com/",
                "audience": "pg-1",
                "jwksUrl": "https://auth.example.com/jwks.json"
            })
        );

        let maximal = build_jwt_provider_create_request(&JwtProviderCreateInput {
            issuer: "https://auth.example.com/",
            audience: "pg-1",
            jwks_url: "https://auth.example.com/jwks.json",
            subjects: &subjects(&[("user-1", "app_reader"), ("user-2", "app_writer")]),
        })
        .unwrap();
        assert_eq!(
            serde_json::to_value(&maximal).unwrap(),
            serde_json::json!({
                "issuer": "https://auth.example.com/",
                "audience": "pg-1",
                "jwksUrl": "https://auth.example.com/jwks.json",
                "subjects": {"user-1": "app_reader", "user-2": "app_writer"}
            })
        );
    }

    #[test]
    fn update_request_omits_unset_fields_replaces_or_clears_subjects() {
        let update = |audience, jwks_url, entries: &[(&str, &str)], clear_subjects| {
            let request = build_jwt_provider_update_request(&JwtProviderUpdateInput {
                audience,
                jwks_url,
                subjects: &subjects(entries),
                clear_subjects,
            })
            .unwrap();
            serde_json::to_value(&request).unwrap()
        };

        assert_eq!(
            update(Some("pg-2"), None, &[], false),
            serde_json::json!({"audience": "pg-2"})
        );
        assert_eq!(
            update(None, None, &[], true),
            serde_json::json!({"subjects": null})
        );
        assert_eq!(
            update(
                Some("pg-2"),
                Some("https://auth2.example.com/jwks.json"),
                &[("user-1", "app_reader")],
                false
            ),
            serde_json::json!({
                "audience": "pg-2",
                "jwksUrl": "https://auth2.example.com/jwks.json",
                "subjects": {"user-1": "app_reader"}
            })
        );
    }

    #[test]
    fn a_subject_given_twice_is_a_usage_error() {
        let error = build_jwt_provider_create_request(&JwtProviderCreateInput {
            issuer: "https://auth.example.com/",
            audience: "pg-1",
            jwks_url: "https://auth.example.com/jwks.json",
            subjects: &subjects(&[("user-1", "app_reader"), ("user-1", "app_writer")]),
        })
        .unwrap_err();
        assert_eq!(error.kind, CloudErrorKind::Usage);
        assert!(error.message.contains("user-1"), "{}", error.message);
    }
}

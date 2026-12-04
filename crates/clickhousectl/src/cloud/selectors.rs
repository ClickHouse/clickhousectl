//! Flag selectors for Cloud resources (#1510).
//!
//! Every existing resource is selected by a flag, never a positional:
//!
//! - A parent service is `--clickhouse` or `--postgres`, given an ID or an exact name.
//!   Flatten [`ClickHouseSelector`] / [`PostgresSelector`] where the `cloud use` pin may
//!   supply it, or [`ExplicitClickHouseSelector`] / [`ExplicitPostgresSelector`] on
//!   destructive and disruptive commands, which require the flag and ignore the pin.
//! - A child resource that has a name is `--<resource> <ID_OR_NAME>`: declare a
//!   [`ResourceFlag`] for it and call [`ResourceFlag::resolve`] with its list call.
//! - An ID-only child is `--<resource>-id <ID>`, and a natural key is a plain flag
//!   (`--setting`); both only need [`NonEmptyStringValueParser`].
//!
//! Nothing is ever auto-detected: without the flag or a pin, resolving the organization
//! or a service fails.

use crate::cloud::client::{
    CloudClient, CloudError, ResourceKind, Result as CloudResult, Scope, name_not_found,
};
use crate::cloud::context::PinSlot;
use clap::builder::NonEmptyStringValueParser;
use std::fmt::Display;
use std::future::Future;

/// How a resource's IDs look, so one flag can take an ID or a name.
#[derive(Clone, Copy, Debug)]
pub(crate) struct IdPattern(fn(&str) -> bool);

impl IdPattern {
    /// A hyphenated UUID, the ID shape of most Cloud resources.
    pub(crate) const UUID: Self = Self(is_uuid);

    /// A resource whose IDs have another consistent shape.
    pub(crate) const fn new(matches: fn(&str) -> bool) -> Self {
        Self(matches)
    }

    pub(crate) fn matches(self, value: &str) -> bool {
        (self.0)(value)
    }
}

/// Only the canonical 36-character form: braced, URN and unhyphenated forms are names.
pub(crate) fn is_uuid(value: &str) -> bool {
    value.len() == 36 && uuid::Uuid::try_parse(value).is_ok()
}

/// A `--<flag> <ID_OR_NAME>` selector: an ID-shaped value is used as is, anything else
/// is looked up by exact name.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ResourceFlag {
    /// Flag name without dashes, as the user passes it.
    pub flag: &'static str,
    pub kind: ResourceKind,
    pub id_pattern: IdPattern,
}

pub(crate) const ORG: ResourceFlag =
    ResourceFlag::new("org", ResourceKind::Organization, IdPattern::UUID);
pub(crate) const CLICKHOUSE: ResourceFlag =
    ResourceFlag::new("clickhouse", ResourceKind::Service, IdPattern::UUID);
pub(crate) const POSTGRES: ResourceFlag =
    ResourceFlag::new("postgres", ResourceKind::PostgresService, IdPattern::UUID);

impl ResourceFlag {
    pub(crate) const fn new(flag: &'static str, kind: ResourceKind, id_pattern: IdPattern) -> Self {
        Self {
            flag,
            kind,
            id_pattern,
        }
    }

    pub(crate) fn is_id(&self, value: &str) -> bool {
        self.id_pattern.matches(value)
    }

    /// Select `name` from the complete list of `(name, id)` records in `scope`;
    /// duplicates name every match and tell the user to pass its ID to this flag.
    /// An incomplete list could hide a duplicate, so callers pass every page.
    pub(crate) fn select<'a, I: Display>(
        &self,
        scope: Scope<'_>,
        name: &str,
        records: impl IntoIterator<Item = (Option<&'a str>, Option<I>)>,
    ) -> CloudResult<String> {
        let noun = self.kind.noun();
        let mut matches = Vec::new();
        for (candidate, id) in records {
            let candidate = candidate.ok_or_else(|| {
                CloudError::new(format!(
                    "cannot resolve {noun}: list contains an entry without a name or email"
                ))
            })?;
            if candidate == name {
                let id = id
                    .map(|id| id.to_string())
                    .filter(|id| !id.trim().is_empty())
                    .ok_or_else(|| CloudError::new(format!("matching {noun} has no usable ID")))?;
                matches.push(id);
            }
        }
        match matches.len() {
            0 => Err(name_not_found(self.kind, scope, name)),
            1 => Ok(matches.remove(0)),
            count => Err(CloudError::new(format!(
                "found {count} {noun} resources matching '{name}'; pass its ID to --{}: {}",
                self.flag,
                matches.join(", ")
            ))),
        }
    }

    /// `value` itself when it has this resource's ID shape, else the ID of the one
    /// record `list` returns with exactly that name. `list` must return every page.
    pub(crate) async fn resolve<N, I, Fut>(
        &self,
        scope: Scope<'_>,
        value: &str,
        list: impl FnOnce() -> Fut,
    ) -> CloudResult<String>
    where
        N: AsRef<str>,
        I: Display,
        Fut: Future<Output = CloudResult<Vec<(Option<N>, Option<I>)>>>,
    {
        if self.is_id(value) {
            return Ok(value.to_string());
        }
        let records = list().await?;
        self.select(
            scope,
            value,
            records
                .iter()
                .map(|(name, id)| (name.as_ref().map(AsRef::as_ref), id.as_ref())),
        )
    }
}

/// The two service kinds a command can be scoped to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ServiceKind {
    ClickHouse,
    Postgres,
}

impl ServiceKind {
    const fn flag(self) -> ResourceFlag {
        match self {
            Self::ClickHouse => CLICKHOUSE,
            Self::Postgres => POSTGRES,
        }
    }

    const fn slot(self) -> PinSlot {
        match self {
            Self::ClickHouse => PinSlot::Clickhouse,
            Self::Postgres => PinSlot::Postgres,
        }
    }

    /// The service ID for `value` (an ID, else an exact name in `org_id`).
    async fn lookup(self, client: &CloudClient, org_id: &str, value: &str) -> CloudResult<String> {
        let scope = Scope::Organization(org_id);
        match self {
            Self::ClickHouse => {
                CLICKHOUSE
                    .resolve(scope, value, || async {
                        let rows = client.list_services(org_id).await?;
                        Ok(rows.into_iter().map(|row| (row.name, row.id)).collect())
                    })
                    .await
            }
            Self::Postgres => {
                POSTGRES
                    .resolve(scope, value, || async {
                        let rows = client.list_postgres_services(org_id).await?;
                        Ok(rows.into_iter().map(|row| (row.name, row.id)).collect())
                    })
                    .await
            }
        }
    }

    /// Like [`Self::lookup`], but an ID is confirmed to exist with a GET (for `cloud use`).
    pub(crate) async fn verify(
        self,
        client: &CloudClient,
        org_id: &str,
        value: &str,
    ) -> CloudResult<String> {
        if !self.flag().is_id(value) {
            return self.lookup(client, org_id, value).await;
        }
        let id = match self {
            Self::ClickHouse => client.get_service(org_id, value).await?.id,
            Self::Postgres => client.get_postgres_service(org_id, value).await?.id,
        };
        Ok(id.map_or_else(|| value.to_string(), |id| id.to_string()))
    }

    /// What is selected, without a request: the flag (an ID, else a name), else the pin
    /// when `use_pin`, else a usage error naming the flag and `cloud use`.
    fn selection(
        self,
        client: &CloudClient,
        value: Option<&str>,
        use_pin: bool,
    ) -> CloudResult<ServiceSelection> {
        if let Some(value) = value {
            return Ok(if self.flag().is_id(value) {
                ServiceSelection::Id(value.to_string())
            } else {
                ServiceSelection::Name(value.to_string())
            });
        }
        if use_pin && let Some(id) = client.pinned(self.slot())? {
            return Ok(ServiceSelection::Id(id));
        }
        Err(missing_service(self))
    }

    /// Resolve the service: [`Self::selection`], with a name looked up in the resolved org.
    async fn resolve(
        self,
        client: &CloudClient,
        value: Option<&str>,
        use_pin: bool,
    ) -> CloudResult<String> {
        match self.selection(client, value, use_pin)? {
            ServiceSelection::Id(id) => Ok(id),
            ServiceSelection::Name(name) => {
                let org_id = client.resolve_organization_id().await?;
                self.lookup(client, &org_id, &name).await
            }
        }
    }
}

/// The service a selector names, known before any request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ServiceSelection {
    /// An ID, from the flag or the `cloud use` pin.
    Id(String),
    /// A name from the flag, to look up in the resolved organization.
    Name(String),
}

fn missing_service(service: ServiceKind) -> CloudError {
    let flag = service.flag().flag;
    CloudError::usage(format!(
        "no {} selected: pass --{flag} <ID_OR_NAME>, or pin one for this project with \
         `clickhousectl cloud use --{flag} <ID_OR_NAME>`",
        service.slot().noun()
    ))
}

/// No `--org` and no usable pin: name the flag, the pin command and where the IDs are.
pub(crate) fn missing_organization() -> CloudError {
    CloudError::usage(
        "no organization selected: pass --org <ID_OR_NAME>, or pin one for this project with \
         `clickhousectl cloud use --org <ID_OR_NAME>`; `clickhousectl cloud org list` shows \
         the organizations you can use",
    )
}

/// `--clickhouse`, defaulting to the `cloud use` pin.
#[derive(clap::Args, Debug, Clone, Default)]
#[group(skip)]
pub struct ClickHouseSelector {
    /// ClickHouse service ID or exact name (else the `cloud use` pin)
    #[arg(
        long = "clickhouse",
        value_name = "ID_OR_NAME",
        value_parser = NonEmptyStringValueParser::new()
    )]
    pub clickhouse: Option<String>,
}

impl ClickHouseSelector {
    /// The selected ID or name without resolving a name, so a command that needs the
    /// service record can fail on a missing selection before any request.
    pub(crate) fn selection(&self, client: &CloudClient) -> CloudResult<ServiceSelection> {
        ServiceKind::ClickHouse.selection(client, self.clickhouse.as_deref(), true)
    }

    pub(crate) async fn resolve(&self, client: &CloudClient) -> CloudResult<String> {
        ServiceKind::ClickHouse
            .resolve(client, self.clickhouse.as_deref(), true)
            .await
    }
}

/// `--clickhouse` on a destructive or disruptive command: required, never the pin.
#[derive(clap::Args, Debug, Clone)]
#[group(skip)]
pub struct ExplicitClickHouseSelector {
    /// ClickHouse service ID or exact name (required: the pin is ignored)
    #[arg(
        long = "clickhouse",
        value_name = "ID_OR_NAME",
        required = true,
        value_parser = NonEmptyStringValueParser::new()
    )]
    pub clickhouse: String,
}

impl ExplicitClickHouseSelector {
    pub(crate) async fn resolve(&self, client: &CloudClient) -> CloudResult<String> {
        ServiceKind::ClickHouse
            .resolve(client, Some(&self.clickhouse), false)
            .await
    }
}

/// `--postgres`, defaulting to the `cloud use` pin.
#[derive(clap::Args, Debug, Clone, Default)]
#[group(skip)]
pub struct PostgresSelector {
    /// Postgres service ID or exact name (else the `cloud use` pin)
    #[arg(
        long = "postgres",
        value_name = "ID_OR_NAME",
        value_parser = NonEmptyStringValueParser::new()
    )]
    pub postgres: Option<String>,
}

impl PostgresSelector {
    pub(crate) async fn resolve(&self, client: &CloudClient) -> CloudResult<String> {
        ServiceKind::Postgres
            .resolve(client, self.postgres.as_deref(), true)
            .await
    }
}

/// `--postgres` on a destructive or disruptive command: required, never the pin.
#[derive(clap::Args, Debug, Clone)]
#[group(skip)]
pub struct ExplicitPostgresSelector {
    /// Postgres service ID or exact name (required: the pin is ignored)
    #[arg(
        long = "postgres",
        value_name = "ID_OR_NAME",
        required = true,
        value_parser = NonEmptyStringValueParser::new()
    )]
    pub postgres: String,
}

impl ExplicitPostgresSelector {
    pub(crate) async fn resolve(&self, client: &CloudClient) -> CloudResult<String> {
        ServiceKind::Postgres
            .resolve(client, Some(&self.postgres), false)
            .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cloud::client::CloudErrorKind;
    use crate::cloud::context::tests::{pin, pin_service};
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    const ORG_ID: &str = "00000000-0000-4000-8000-0000000000a1";
    const PINNED: &str = "00000000-0000-4000-8000-0000000000c1";
    const FLAGGED: &str = "00000000-0000-4000-8000-0000000000c2";
    const NAMED: &str = "00000000-0000-4000-8000-0000000000c3";

    #[test]
    fn only_canonical_uuids_are_ids() {
        assert!(is_uuid(PINNED));
        assert!(is_uuid(&PINNED.to_uppercase()));
        for name in [
            "analytics",
            "",
            "00000000000040008000000000000c1",
            "000000000000400080000000000000c1",
            "{00000000-0000-4000-8000-0000000000c1}",
            "urn:uuid:00000000-0000-4000-8000-0000000000c1",
            "00000000-0000-4000-8000-0000000000cg",
        ] {
            assert!(!is_uuid(name), "{name}");
        }
        let numeric = IdPattern::new(|value| value.bytes().all(|byte| byte.is_ascii_digit()));
        assert!(numeric.matches("42"));
        assert!(!numeric.matches(PINNED));
    }

    #[tokio::test]
    async fn a_resource_flag_uses_an_id_as_is_and_looks_up_anything_else_by_exact_name() {
        const QUERY: ResourceFlag =
            ResourceFlag::new("saved-query", ResourceKind::SavedQuery, IdPattern::UUID);
        let scope = Scope::Service {
            org_id: ORG_ID,
            service_id: PINNED,
        };
        let listed = || async {
            Ok(vec![
                (Some("daily"), Some(NAMED)),
                (Some("Daily"), Some(FLAGGED)),
                (Some("twice"), Some(PINNED)),
                (Some("twice"), Some(FLAGGED)),
            ])
        };
        let never = || async {
            Err::<Vec<(Option<&str>, Option<&str>)>, _>(CloudError::new("an ID needs no list"))
        };
        assert_eq!(QUERY.resolve(scope, FLAGGED, never).await.unwrap(), FLAGGED);
        assert_eq!(QUERY.resolve(scope, "daily", listed).await.unwrap(), NAMED);

        let missing = QUERY.resolve(scope, "weekly", listed).await.unwrap_err();
        let detail = missing.details.unwrap();
        assert_eq!(
            detail.code,
            crate::cloud::output::CloudErrorCode::ResourceNotFound
        );
        assert_eq!(
            detail.command.as_deref(),
            Some(ResourceKind::SavedQuery.list_command(scope).as_str())
        );

        let ambiguous = QUERY.resolve(scope, "twice", listed).await.unwrap_err();
        for identifier in ["--saved-query", PINNED, FLAGGED] {
            assert!(ambiguous.message.contains(identifier), "{ambiguous}");
        }
    }

    #[test]
    fn select_rejects_incomplete_or_ambiguous_collections() {
        let select = |rows: Vec<(Option<&str>, Option<&str>)>| {
            CLICKHOUSE.select(Scope::Organization("org-1"), "analytics", rows)
        };
        let rows = vec![
            (Some("Analytics"), Some("id-1")),
            (Some("analytics"), Some("opaque-id")),
        ];
        assert_eq!(select(rows).unwrap(), "opaque-id");
        for (rows, missing) in [
            (vec![], true),
            (vec![(Some("other"), Some("id"))], true),
            (vec![(Some("analytics"), None)], false),
            (vec![(Some("analytics"), Some(" "))], false),
            (vec![(None, Some("id"))], false),
            (
                vec![
                    (Some("analytics"), Some("one")),
                    (Some("analytics"), Some("two")),
                ],
                false,
            ),
        ] {
            let error = select(rows).unwrap_err();
            let detail = error.details.as_deref();
            assert_eq!(
                detail.map(|detail| detail.code),
                missing.then_some(crate::cloud::output::CloudErrorCode::ResourceNotFound)
            );
            if missing {
                assert_eq!(
                    detail.unwrap().command.as_deref(),
                    Some("clickhousectl cloud clickhouse list --org org-1")
                );
            }
        }
    }

    async fn org_with_services(server: &MockServer) {
        Mock::given(method("GET"))
            .and(path(format!("/v1/organizations/{ORG_ID}/services")))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "result": [{"id": NAMED, "name": "analytics"}]
            })))
            .mount(server)
            .await;
    }

    #[tokio::test]
    async fn a_service_comes_from_the_flag_then_the_pin_then_fails_as_usage() {
        let server = MockServer::start().await;
        org_with_services(&server).await;
        let tmp = tempfile::tempdir().unwrap();
        pin(tmp.path(), &server.uri(), ORG_ID);
        pin_service(tmp.path(), &server.uri(), PinSlot::Clickhouse, PINNED);
        let client = || CloudClient::for_tests(&server.uri(), None).with_pin_dir(tmp.path());
        let selector = |value: Option<&str>| ClickHouseSelector {
            clickhouse: value.map(str::to_string),
        };

        let flagged = client();
        assert_eq!(
            selector(Some(FLAGGED)).resolve(&flagged).await.unwrap(),
            FLAGGED
        );
        assert!(flagged.used_pins().is_empty());
        assert!(server.received_requests().await.unwrap().is_empty());

        let named = client();
        assert_eq!(
            selector(Some("analytics")).resolve(&named).await.unwrap(),
            NAMED
        );
        assert_eq!(named.used_pins(), [PinSlot::Org]);

        let pinned = client();
        assert_eq!(selector(None).resolve(&pinned).await.unwrap(), PINNED);
        assert_eq!(pinned.used_pins(), [PinSlot::Clickhouse]);

        let unpinned = CloudClient::for_tests(&server.uri(), None);
        let error = selector(None).resolve(&unpinned).await.unwrap_err();
        assert_eq!(error.kind, CloudErrorKind::Usage);
        for identifier in ["--clickhouse", "clickhousectl cloud use --clickhouse"] {
            assert!(error.message.contains(identifier), "{error}");
        }
        let error = PostgresSelector::default()
            .resolve(&client())
            .await
            .unwrap_err();
        assert_eq!(error.kind, CloudErrorKind::Usage);
        assert!(error.message.contains("--postgres"), "{error}");
    }

    #[test]
    fn a_selection_is_the_flag_then_the_pin_without_a_request() {
        let tmp = tempfile::tempdir().unwrap();
        // Any request would fail: nothing listens here.
        let api = "http://127.0.0.1:1";
        pin(tmp.path(), api, ORG_ID);
        pin_service(tmp.path(), api, PinSlot::Clickhouse, PINNED);
        let client = || CloudClient::for_tests(api, None).with_pin_dir(tmp.path());
        let selection = |value: Option<&str>, client: &CloudClient| {
            ClickHouseSelector {
                clickhouse: value.map(str::to_string),
            }
            .selection(client)
        };

        let flagged = client();
        assert_eq!(
            selection(Some(FLAGGED), &flagged).unwrap(),
            ServiceSelection::Id(FLAGGED.into())
        );
        assert_eq!(
            selection(Some("analytics"), &flagged).unwrap(),
            ServiceSelection::Name("analytics".into())
        );
        assert!(flagged.used_pins().is_empty());

        let pinned = client();
        assert_eq!(
            selection(None, &pinned).unwrap(),
            ServiceSelection::Id(PINNED.into())
        );
        assert_eq!(pinned.used_pins(), [PinSlot::Clickhouse]);

        let error = selection(None, &CloudClient::for_tests(api, None)).unwrap_err();
        assert_eq!(error.kind, CloudErrorKind::Usage);
        assert!(error.message.contains("--clickhouse"), "{error}");
    }

    #[tokio::test]
    async fn an_explicit_selector_never_reads_the_pin() {
        let server = MockServer::start().await;
        org_with_services(&server).await;
        let tmp = tempfile::tempdir().unwrap();
        pin(tmp.path(), &server.uri(), ORG_ID);
        pin_service(tmp.path(), &server.uri(), PinSlot::Clickhouse, PINNED);
        pin_service(tmp.path(), &server.uri(), PinSlot::Postgres, PINNED);
        let client = CloudClient::for_tests(&server.uri(), None).with_pin_dir(tmp.path());
        let explicit = ExplicitClickHouseSelector {
            clickhouse: FLAGGED.into(),
        };
        assert_eq!(explicit.resolve(&client).await.unwrap(), FLAGGED);
        let explicit = ExplicitPostgresSelector {
            postgres: FLAGGED.into(),
        };
        assert_eq!(explicit.resolve(&client).await.unwrap(), FLAGGED);
        let named = ExplicitClickHouseSelector {
            clickhouse: "analytics".into(),
        };
        assert_eq!(named.resolve(&client).await.unwrap(), NAMED);
        assert_eq!(client.used_pins(), [PinSlot::Org]);
    }
}

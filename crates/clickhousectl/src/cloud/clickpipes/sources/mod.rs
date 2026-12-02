pub(super) mod bigquery;
pub(super) mod kafka;
pub(super) mod kinesis;
pub(super) mod mongodb;
pub(super) mod mysql;
pub(super) mod object_storage;
pub(super) mod postgres;
pub(super) mod pubsub;

use crate::cloud::client::{
    CloudError, Result as CloudResult, read_flag_file, read_flag_file_bytes,
};
use clap::builder::{PossibleValue, TypedValueParser};

pub(super) const DB_AUTHS: &[&str] = &["basic", "IAM_ROLE"];
pub(super) const REPLICATION_MODES: &[&str] = &["cdc", "snapshot", "cdc_only"];

/// Validate `--auth` rules shared by Postgres and MySQL creates that depend
/// on the value of `--auth` rather than flag presence.
pub(super) fn validate_db_auth_args(
    auth: &str,
    iam_role: Option<&str>,
    username: Option<&str>,
    password: Option<&str>,
) -> CloudResult<()> {
    // Clap enforces this via `required_if_eq`; kept for hand-built args.
    if auth == "IAM_ROLE" && iam_role.is_none() {
        return Err(CloudError::usage(
            "--auth IAM_ROLE requires --iam-role <IAM_ROLE>",
        ));
    }
    if auth == "basic" && iam_role.is_some() {
        return Err(CloudError::usage(
            "--iam-role cannot be used with --auth basic; use --auth IAM_ROLE",
        ));
    }
    if auth == "IAM_ROLE" && (username.is_some() || password.is_some()) {
        return Err(CloudError::usage(
            "--username and --password cannot be used with --auth IAM_ROLE; use --auth basic",
        ));
    }
    if auth == "basic" && (username.is_none() || password.is_none()) {
        return Err(CloudError::usage(
            "--auth basic requires --username <USERNAME> and --password <PASSWORD>",
        ));
    }
    Ok(())
}

pub(super) fn basic_auth_credentials(
    username: Option<&str>,
    password: Option<&str>,
) -> Option<clickhouse_cloud_api::models::PLAIN> {
    username
        .zip(password)
        .map(|(username, password)| clickhouse_cloud_api::models::PLAIN {
            username: username.to_string(),
            password: password.to_string(),
        })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum GcpAuthentication {
    ServiceAccount,
    WorkloadIdentity,
}

/// Clap value parser that advertises canonical choices while delegating
/// validation to a custom parser function.
#[derive(Clone)]
pub(super) struct AuthenticationValueParser {
    parse: fn(&str) -> Result<String, String>,
    values: &'static [&'static str],
}

impl TypedValueParser for AuthenticationValueParser {
    type Value = String;

    fn parse_ref(
        &self,
        command: &clap::Command,
        argument: Option<&clap::Arg>,
        value: &std::ffi::OsStr,
    ) -> Result<Self::Value, clap::Error> {
        (self.parse).parse_ref(command, argument, value)
    }

    fn possible_values(&self) -> Option<Box<dyn Iterator<Item = PossibleValue> + '_>> {
        Some(Box::new(
            self.values.iter().copied().map(PossibleValue::new),
        ))
    }
}

// Encoded schema size limits are enforced by the API.
pub(super) fn read_protobuf_schema_file(path: &str) -> CloudResult<String> {
    let contents = if path == "-" {
        use std::io::Read as _;
        let mut contents = Vec::new();
        std::io::stdin().read_to_end(&mut contents)?;
        contents
    } else {
        read_flag_file_bytes("--protobuf-schema-file", path)?
    };
    if contents.is_empty() {
        return Err(CloudError::usage(if path == "-" {
            "no Protobuf schema received on stdin".to_string()
        } else {
            format!("Protobuf schema file '{path}' was empty")
        }));
    }

    Ok(base64::Engine::encode(
        &base64::engine::general_purpose::STANDARD,
        contents,
    ))
}

/// Read a GCP service-account JSON key from `path` (or stdin for `-`) and
/// return it base64-encoded. Errors only include the path, never key contents.
pub(super) fn read_gcp_service_account_file(path: &str) -> CloudResult<String> {
    let contents = if path == "-" {
        use std::io::Read as _;
        let mut contents = String::new();
        std::io::stdin().read_to_string(&mut contents)?;
        contents
    } else {
        read_flag_file("--service-account-file", path)?
    };
    if contents.trim().is_empty() {
        return Err(CloudError::usage(if path == "-" {
            "no service account key received on stdin".to_string()
        } else {
            format!("service account key file '{path}' was empty")
        }));
    }
    Ok(base64::Engine::encode(
        &base64::engine::general_purpose::STANDARD,
        contents.as_bytes(),
    ))
}

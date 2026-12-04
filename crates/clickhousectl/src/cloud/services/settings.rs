use crate::cloud::client::{CloudClient, CloudError, Result as CloudResult, read_flag_file};
use crate::cloud::output::{or_absent, print_human};
use crate::cloud::shared::resolve_org_id;
use crate::failure::{ApiFailure, FailureKind};
use clickhouse_cloud_api::models::{
    ServiceClickhouseSettingsPatchRequest, ServiceClickhouseSettingsPatchResponse,
};
use std::collections::{BTreeMap, BTreeSet};
use tabled::{Table, Tabled, settings::Style};

// `serde_json` falls back to f64 for decimals, exponents, and i64/u64 overflow;
// reject f64 recursively so values are never silently rounded.
fn validate_setting_numbers(value: &serde_json::Value, source: &str) -> CloudResult<()> {
    match value {
        serde_json::Value::Number(number) if number.is_f64() => Err(CloudError::usage(format!(
            "{source}: numeric settings must be integers from {} to {}; decimal and exponent values must be JSON strings",
            i64::MIN,
            u64::MAX
        ))),
        serde_json::Value::Array(values) => {
            for value in values {
                validate_setting_numbers(value, source)?;
            }
            Ok(())
        }
        serde_json::Value::Object(values) => {
            for value in values.values() {
                validate_setting_numbers(value, source)?;
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

fn parse_settings_map_document(
    raw: &str,
    source: &str,
) -> CloudResult<BTreeMap<String, serde_json::Value>> {
    let value: serde_json::Value = serde_json::from_str(raw)
        .map_err(|error| CloudError::usage(format!("invalid JSON in {source}: {error}")))?;
    validate_setting_numbers(&value, source)?;
    let object = value.as_object().ok_or_else(|| {
        CloudError::usage(format!(
            "{source} must contain a JSON object mapping setting names to values"
        ))
    })?;
    if object.is_empty() {
        return Err(CloudError::usage(format!(
            "{source} must contain at least one setting"
        )));
    }
    let has_settings_wrapper = object
        .get("settings")
        .is_some_and(|value| value.is_string() || value.is_object());
    let has_reset_wrapper = object
        .get("resetSettings")
        .is_some_and(serde_json::Value::is_array);
    if (object.len() == 1 && (has_settings_wrapper || has_reset_wrapper))
        || (object.len() == 2 && has_settings_wrapper && has_reset_wrapper)
    {
        return Err(CloudError::usage(format!(
            "{source} looks like the API request wrapper; pass an unwrapped settings map to --file (for example {{\"compatibility\":\"24.8\"}}) and use --reset for settings to reset"
        )));
    }
    Ok(object
        .iter()
        .map(|(name, value)| (name.clone(), value.clone()))
        .collect())
}

fn parse_setting_assignments(
    assignments: &[String],
) -> CloudResult<BTreeMap<String, serde_json::Value>> {
    let mut settings = BTreeMap::new();
    for (index, assignment) in assignments.iter().enumerate() {
        let position = index + 1;
        let (raw_name, raw_value) = assignment.split_once('=').ok_or_else(|| {
            CloudError::usage(format!("--setting #{position} must use NAME=JSON_VALUE"))
        })?;
        let name = raw_name.trim();
        if name.is_empty() {
            return Err(CloudError::usage(format!(
                "--setting #{position} has an empty setting name"
            )));
        }
        let value = serde_json::from_str(raw_value).map_err(|error| {
            CloudError::usage(format!(
                "--setting #{position} value is not valid JSON: {error}; quote string values, for example compatibility=\"24.8\""
            ))
        })?;
        validate_setting_numbers(&value, &format!("--setting #{position} ('{name}')"))?;
        if settings.insert(name.to_string(), value).is_some() {
            return Err(CloudError::usage(format!(
                "setting '{name}' was provided more than once"
            )));
        }
    }
    Ok(settings)
}

fn read_service_settings(
    assignments: &[String],
    settings_file: Option<&str>,
) -> CloudResult<BTreeMap<String, serde_json::Value>> {
    if let Some(path) = settings_file {
        use std::io::Read as _;

        let (raw, source) = if path == "-" {
            let mut raw = String::new();
            std::io::stdin().read_to_string(&mut raw).map_err(|error| {
                CloudError::new(format!("failed to read --file from stdin: {error}"))
                    .with_failure(ApiFailure::new(FailureKind::Io))
            })?;
            (raw, "stdin".to_string())
        } else {
            (
                read_flag_file("--file", path)?,
                format!("settings file '{path}'"),
            )
        };
        return parse_settings_map_document(&raw, &source);
    }

    parse_setting_assignments(assignments)
}

fn parse_reset_settings(resets: &[String]) -> CloudResult<Option<Vec<String>>> {
    if resets.is_empty() {
        return Ok(None);
    }
    let mut seen = BTreeSet::new();
    let mut names = Vec::with_capacity(resets.len());
    for (index, raw_name) in resets.iter().enumerate() {
        let name = raw_name.trim();
        if name.is_empty() {
            return Err(CloudError::usage(format!(
                "--reset #{} has an empty setting name",
                index + 1
            )));
        }
        if !seen.insert(name.to_string()) {
            return Err(CloudError::usage(format!(
                "--reset setting '{name}' was provided more than once"
            )));
        }
        names.push(name.to_string());
    }
    Ok(Some(names))
}

fn build_service_settings_patch_request(
    settings: Option<&BTreeMap<String, serde_json::Value>>,
    reset_settings: Option<&[String]>,
) -> CloudResult<ServiceClickhouseSettingsPatchRequest> {
    let settings = settings.filter(|map| !map.is_empty()).cloned();
    let reset_settings = reset_settings
        .filter(|names| !names.is_empty())
        .map(<[String]>::to_vec);
    if settings.is_none() && reset_settings.is_none() {
        return Err(CloudError::usage(
            "provide at least one ClickHouse setting to set or reset",
        ));
    }
    if let (Some(settings_map), Some(reset_names)) = (&settings, &reset_settings) {
        let reset_set: BTreeSet<&str> = reset_names.iter().map(String::as_str).collect();
        let overlapping: Vec<&str> = settings_map
            .keys()
            .map(String::as_str)
            .filter(|name| reset_set.contains(name))
            .collect();
        if !overlapping.is_empty() {
            let names = overlapping
                .iter()
                .map(|name| format!("'{name}'"))
                .collect::<Vec<_>>()
                .join(", ");
            return Err(CloudError::usage(format!(
                "cannot both set and reset ClickHouse setting(s): {names}"
            )));
        }
    }
    Ok(ServiceClickhouseSettingsPatchRequest {
        reset_settings,
        settings,
    })
}

pub(super) async fn service_settings_list(
    client: &CloudClient,
    service_id: &str,
    json: bool,
) -> CloudResult<()> {
    let org_id = resolve_org_id(client).await?;
    let response = client.list_clickhouse_settings(&org_id, service_id).await?;

    if json {
        println!("{}", serde_json::to_string_pretty(&response)?);
    } else {
        let Some(settings) = response.settings else {
            println!("No ClickHouse settings returned");
            return Ok(());
        };
        if settings.is_empty() {
            println!("No ClickHouse settings configured");
            return Ok(());
        }
        #[derive(Tabled)]
        struct Row {
            #[tabled(rename = "Name")]
            name: String,
            #[tabled(rename = "Value")]
            value: String,
        }
        let rows = settings
            .into_iter()
            .map(|setting| Row {
                name: or_absent(setting.name),
                value: or_absent(setting.value.map(|value| match value {
                    serde_json::Value::String(value) => value,
                    value => value.to_string(),
                })),
            })
            .collect::<Vec<_>>();
        println!("{}", Table::new(rows).with(Style::markdown()));
    }
    Ok(())
}

pub(super) async fn service_setting_get(
    client: &CloudClient,
    service_id: &str,
    setting_name: &str,
    json: bool,
) -> CloudResult<()> {
    let org_id = resolve_org_id(client).await?;
    let setting = client
        .get_clickhouse_setting(&org_id, service_id, setting_name)
        .await?;
    if json {
        println!("{}", serde_json::to_string_pretty(&setting)?);
    } else {
        print_human(&setting)?;
    }
    Ok(())
}

pub(super) async fn service_settings_schema(
    client: &CloudClient,
    service_id: &str,
    json: bool,
) -> CloudResult<()> {
    let org_id = resolve_org_id(client).await?;
    let schema = client
        .get_clickhouse_settings_schema(&org_id, service_id)
        .await?;
    if json {
        println!("{}", serde_json::to_string_pretty(&schema)?);
    } else {
        print_human(&schema)?;
    }
    Ok(())
}

fn format_reset_only_confirmation(
    request: &ServiceClickhouseSettingsPatchRequest,
    response: &ServiceClickhouseSettingsPatchResponse,
) -> Option<String> {
    if response.settings.is_some() || !response.warnings.as_deref().is_none_or(<[_]>::is_empty) {
        return None;
    }
    let names = request
        .reset_settings
        .as_deref()
        .filter(|names| !names.is_empty())?;
    let confirmation = match names {
        [name] => format!("Reset ClickHouse setting '{name}' to its platform default"),
        names => {
            let list = names
                .iter()
                .map(|name| format!("'{name}'"))
                .collect::<Vec<_>>()
                .join(", ");
            format!("Reset ClickHouse settings {list} to their platform defaults")
        }
    };
    Some(confirmation)
}

pub(super) async fn service_settings_set(
    client: &CloudClient,
    service_id: &str,
    assignments: &[String],
    settings_file: Option<&str>,
    resets: &[String],
    json: bool,
) -> CloudResult<()> {
    // Parse before organization discovery so malformed local input never
    // causes an HTTP request, even when --org-id was omitted.
    let settings = if !assignments.is_empty() || settings_file.is_some() {
        Some(read_service_settings(assignments, settings_file)?)
    } else {
        None
    };
    let reset_settings = parse_reset_settings(resets)?;
    let request =
        build_service_settings_patch_request(settings.as_ref(), reset_settings.as_deref())?;
    let org_id = resolve_org_id(client).await?;
    let response = client
        .update_clickhouse_settings(&org_id, service_id, &request)
        .await?;
    if json {
        println!("{}", serde_json::to_string_pretty(&response)?);
    } else if let Some(confirmation) = format_reset_only_confirmation(&request, &response) {
        println!("{confirmation}");
    } else {
        print_human(&response)?;
    }
    Ok(())
}

pub(super) async fn service_setting_unset(
    client: &CloudClient,
    service_id: &str,
    setting_name: &str,
    json: bool,
) -> CloudResult<()> {
    let org_id = resolve_org_id(client).await?;
    let response = client
        .reset_clickhouse_setting(&org_id, service_id, setting_name)
        .await?;
    if json {
        println!("{}", serde_json::to_string_pretty(&response)?);
    } else {
        println!("Reset ClickHouse setting '{setting_name}' to its platform default");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cloud::client::CloudErrorKind;

    #[test]
    fn builds_settings_patch_with_object_and_preserved_types() {
        let minimal = BTreeMap::from([("compatibility".to_string(), serde_json::json!("24.8"))]);
        let request = build_service_settings_patch_request(Some(&minimal), None).unwrap();
        assert_eq!(request.settings, Some(minimal));
        assert_eq!(request.reset_settings, None);

        let reset_only = build_service_settings_patch_request(
            None,
            Some(&[
                "compatibility".to_string(),
                "keep_alive_timeout".to_string(),
            ]),
        )
        .unwrap();
        assert_eq!(
            serde_json::to_value(&reset_only).unwrap(),
            serde_json::json!({"resetSettings": ["compatibility", "keep_alive_timeout"]})
        );

        let maximal = BTreeMap::from([
            ("bool_setting".to_string(), serde_json::json!(false)),
            ("null_setting".to_string(), serde_json::Value::Null),
            ("number_setting".to_string(), serde_json::json!(42)),
            ("string_setting".to_string(), serde_json::json!("literal")),
            (
                "unknown_future_setting".to_string(),
                serde_json::json!([1, 2]),
            ),
        ]);
        let request = build_service_settings_patch_request(
            Some(&maximal),
            Some(&["keep_alive_timeout".to_string()]),
        )
        .unwrap();
        assert_eq!(request.settings, Some(maximal.clone()));
        assert_eq!(
            request.reset_settings,
            Some(vec!["keep_alive_timeout".to_string()])
        );
        assert_eq!(
            serde_json::to_value(&request).unwrap()["settings"],
            serde_json::json!({
                "bool_setting": false,
                "null_setting": null,
                "number_setting": 42,
                "string_setting": "literal",
                "unknown_future_setting": [1, 2]
            })
        );
    }

    #[test]
    fn parses_dynamic_setting_assignments_without_a_name_allowlist() {
        let settings = parse_setting_assignments(&[
            "future_setting={\"nested\":true}".to_string(),
            "compatibility=\"24.8\"".to_string(),
        ])
        .unwrap();
        assert_eq!(
            settings["future_setting"],
            serde_json::json!({"nested": true})
        );
        assert_eq!(settings["compatibility"], serde_json::json!("24.8"));
    }

    #[test]
    fn settings_file_rejects_api_wrapper_shape() {
        let error = parse_settings_map_document(
            r#"{"settings":"{\"compatibility\":\"24.8\"}"}"#,
            "settings file",
        )
        .unwrap_err();
        assert!(error.message.starts_with("settings file"), "{error}");
        assert!(
            error.message.contains(r#"{"compatibility":"24.8"}"#),
            "{error}"
        );
    }

    #[test]
    fn setting_numbers_keep_integer_boundaries_and_decimal_strings_exact() {
        let assignments = parse_setting_assignments(&[
            "minimum=-9223372036854775808".to_string(),
            "signed_maximum=9223372036854775807".to_string(),
            "maximum=18446744073709551615".to_string(),
            "decimal_string=\"0.5\"".to_string(),
            "exponent_string=\"1e3\"".to_string(),
        ])
        .unwrap();
        let document = parse_settings_map_document(
            r#"{"minimum":-9223372036854775808,"signed_maximum":9223372036854775807,"maximum":18446744073709551615,"decimal_string":"0.5","exponent_string":"1e3"}"#,
            "settings file",
        )
        .unwrap();
        assert_eq!(assignments, document);

        let wire = serde_json::to_value(
            build_service_settings_patch_request(Some(&document), None).unwrap(),
        )
        .unwrap();
        let settings = &wire["settings"];
        assert_eq!(settings["minimum"].as_i64(), Some(i64::MIN));
        assert_eq!(settings["signed_maximum"].as_i64(), Some(i64::MAX));
        assert_eq!(settings["maximum"].as_u64(), Some(u64::MAX));
        assert_eq!(settings["decimal_string"], "0.5");
        assert_eq!(settings["exponent_string"], "1e3");
    }

    #[test]
    fn setting_numbers_reject_inexact_values_from_assignments_and_documents() {
        for literal in [
            "18446744073709551616",
            "99999999999999999999",
            "-9223372036854775809",
            "1e3",
            "1E3",
            "1e-3",
            "1.5",
            "18446744073709551615.0",
            "[99999999999999999999]",
            r#"{"nested":1e3}"#,
        ] {
            let assignment = parse_setting_assignments(&[format!("value={literal}")])
                .expect_err(literal)
                .to_string();
            let document =
                parse_settings_map_document(&format!("{{\"value\":{literal}}}"), "stdin")
                    .expect_err(literal)
                    .to_string();
            for (source, message) in [("--setting #1 ('value')", assignment), ("stdin", document)] {
                assert!(message.starts_with(source), "{literal}: {message}");
                for bound in [i64::MIN.to_string(), u64::MAX.to_string()] {
                    assert!(message.contains(&bound), "{literal}: {message}");
                }
            }
        }
    }

    #[test]
    fn settings_inputs_reject_malformed_documents_and_assignments() {
        for document in [
            "{broken",
            "[]",
            "null",
            "42",
            "{}",
            r#"{"settings":{"compatibility":"26.2"}}"#,
        ] {
            let error = parse_settings_map_document(document, "settings file").unwrap_err();
            assert_eq!(error.kind, CloudErrorKind::Usage, "{document}");
        }
        for assignments in [
            vec!["compatibility"],
            vec!["=1"],
            vec!["compatibility=unquoted"],
            vec!["max_query_size=1", "max_query_size=2"],
        ] {
            let assignments: Vec<String> = assignments.iter().map(|a| a.to_string()).collect();
            let error = parse_setting_assignments(&assignments).unwrap_err();
            assert_eq!(error.kind, CloudErrorKind::Usage, "{assignments:?}");
        }
    }

    #[test]
    fn settings_file_errors_name_the_unreadable_path() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("settings.json");
        let path = path.to_str().unwrap();
        for contents in [None, Some([0xff])] {
            if let Some(contents) = contents {
                std::fs::write(path, contents).unwrap();
            }
            let error = read_service_settings(&[], Some(path)).unwrap_err();
            assert!(error.to_string().contains(path), "{error}");
            assert!(error.to_string().contains("--file"), "{error}");
            assert_eq!(error.failure, Some(ApiFailure::new(FailureKind::Io)));
        }
    }

    #[test]
    fn settings_file_reads_a_plain_dynamic_map() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("settings.json");
        std::fs::write(&path, r#"{"compatibility":"24.8","future_setting":false}"#).unwrap();
        let settings = read_service_settings(&[], Some(path.to_str().unwrap())).unwrap();
        assert_eq!(settings["compatibility"], serde_json::json!("24.8"));
        assert_eq!(settings["future_setting"], serde_json::json!(false));
    }

    #[test]
    fn parse_reset_settings_rejects_empty_and_duplicate_names() {
        for resets in [
            vec!["   ".to_string()],
            vec!["compatibility".to_string(), "compatibility".to_string()],
        ] {
            let error = parse_reset_settings(&resets).unwrap_err();
            assert_eq!(error.kind, CloudErrorKind::Usage, "{resets:?}");
        }
        assert_eq!(
            parse_reset_settings(&["compatibility".into(), "keep_alive_timeout".into()]).unwrap(),
            Some(vec!["compatibility".into(), "keep_alive_timeout".into()])
        );
    }

    #[test]
    fn parse_setting_assignments_trims_names_and_rejects_padded_duplicates() {
        let settings = parse_setting_assignments(&[" compatibility =\"24.8\"".into()]).unwrap();
        assert_eq!(
            settings.get("compatibility"),
            Some(&serde_json::json!("24.8"))
        );
        assert_eq!(settings.len(), 1);

        let error =
            parse_setting_assignments(&["compatibility=1".into(), " compatibility =2".into()])
                .unwrap_err();
        assert_eq!(error.kind, CloudErrorKind::Usage);
        assert!(error.message.contains("compatibility"), "{error}");
    }

    #[test]
    fn patch_request_rejects_overlapping_set_and_reset_names() {
        // --setting + --reset (including whitespace-padded names)
        let from_assignments = parse_setting_assignments(&[
            " compatibility =\"24.8\"".into(),
            "enable_analyzer=1".into(),
        ])
        .unwrap();
        let resets = parse_reset_settings(&[" compatibility ".into()]).unwrap();
        let error =
            build_service_settings_patch_request(Some(&from_assignments), resets.as_deref())
                .unwrap_err();
        assert_eq!(error.kind, CloudErrorKind::Usage);
        assert!(error.message.contains("compatibility"), "{error}");
        assert!(!error.message.contains("enable_analyzer"), "{error}");

        // --file + --reset (multiple overlapping names)
        let from_file = parse_settings_map_document(
            r#"{"compatibility":"24.8","keep_alive_timeout":300,"enable_analyzer":1}"#,
            "settings file",
        )
        .unwrap();
        let resets =
            parse_reset_settings(&["keep_alive_timeout".into(), "compatibility".into()]).unwrap();
        let error =
            build_service_settings_patch_request(Some(&from_file), resets.as_deref()).unwrap_err();
        assert_eq!(error.kind, CloudErrorKind::Usage);
        assert!(error.message.contains("compatibility"), "{error}");
        assert!(error.message.contains("keep_alive_timeout"), "{error}");
        assert!(!error.message.contains("enable_analyzer"), "{error}");
    }

    #[test]
    fn settings_file_rejects_reset_settings_api_wrappers() {
        for document in [
            r#"{"resetSettings":["compatibility"]}"#,
            r#"{"settings":{"compatibility":"24.8"},"resetSettings":["keep_alive_timeout"]}"#,
            r#"{"settings":"{\"compatibility\":\"24.8\"}","resetSettings":["keep_alive_timeout"]}"#,
        ] {
            let error = parse_settings_map_document(document, "settings file").unwrap_err();
            assert_eq!(error.kind, CloudErrorKind::Usage, "{document}");
            assert!(error.message.starts_with("settings file"), "{error}");
            assert!(error.message.contains("--reset"), "{error}");
            assert!(error.message.contains("--file"), "{error}");
        }

        // Non-array resetSettings value is not treated as the PATCH wrapper.
        let allowed =
            parse_settings_map_document(r#"{"resetSettings":"literal"}"#, "settings file").unwrap();
        assert_eq!(allowed["resetSettings"], serde_json::json!("literal"));
    }

    #[test]
    fn reset_only_human_confirmation_renders_names_only_when_response_has_no_body_or_warnings() {
        use clickhouse_cloud_api::models::ServiceClickhouseSettingWarning;

        let single_request =
            build_service_settings_patch_request(None, Some(&["compatibility".into()])).unwrap();
        let empty_response = ServiceClickhouseSettingsPatchResponse::default();
        let single_output =
            format_reset_only_confirmation(&single_request, &empty_response).unwrap();
        assert!(single_output.contains("compatibility"), "{single_output}");
        assert_ne!(single_output.trim(), "{}");

        let multi_request = build_service_settings_patch_request(
            None,
            Some(&["compatibility".into(), "keep_alive_timeout".into()]),
        )
        .unwrap();
        let empty_warnings_response = ServiceClickhouseSettingsPatchResponse {
            settings: None,
            warnings: Some(Vec::new()),
        };
        let multi_output =
            format_reset_only_confirmation(&multi_request, &empty_warnings_response).unwrap();
        assert!(multi_output.contains("compatibility"), "{multi_output}");
        assert!(
            multi_output.contains("keep_alive_timeout"),
            "{multi_output}"
        );
        assert_ne!(multi_output.trim(), "{}");

        let with_warnings = ServiceClickhouseSettingsPatchResponse {
            settings: None,
            warnings: Some(vec![ServiceClickhouseSettingWarning {
                name: Some("compatibility".into()),
                message: Some("warning".into()),
            }]),
        };
        assert_eq!(
            format_reset_only_confirmation(&single_request, &with_warnings),
            None
        );

        let with_settings = ServiceClickhouseSettingsPatchResponse {
            settings: Some(BTreeMap::from([(
                "enable_analyzer".into(),
                serde_json::json!(1),
            )])),
            warnings: None,
        };
        assert_eq!(
            format_reset_only_confirmation(&single_request, &with_settings),
            None
        );

        let set_only_request = build_service_settings_patch_request(
            Some(&BTreeMap::from([(
                "compatibility".into(),
                serde_json::json!("24.8"),
            )])),
            None,
        )
        .unwrap();
        assert_eq!(
            format_reset_only_confirmation(&set_only_request, &empty_response),
            None
        );
    }
}

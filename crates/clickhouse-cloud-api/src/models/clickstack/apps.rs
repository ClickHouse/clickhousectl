use serde::{Deserialize, Serialize};

/// `ClickStackApp` from the ClickHouse Cloud API (Beta).
///
/// Full ClickStack app record including TSX source, purpose, and compiled manifest.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ClickStackApp {
    /// Whether the caller may change `is_shared` (true only for the creator).
    #[serde(rename = "canChangeIsShared", skip_serializing_if = "Option::is_none")]
    pub can_change_is_shared: Option<bool>,
    /// Current version's TSX source; `None` if the app has no version yet.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    #[serde(rename = "createdAt", skip_serializing_if = "Option::is_none")]
    pub created_at: Option<jiff::Timestamp>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// Whether the whole team can see and edit the app.
    #[serde(rename = "isShared", skip_serializing_if = "Option::is_none")]
    pub is_shared: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub manifest: Option<ClickStackAppManifest>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Current version's purpose; `None` if the app has no version yet.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub purpose: Option<String>,
    /// The app's tags.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tags: Option<Vec<String>>,
    #[serde(rename = "updatedAt", skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<jiff::Timestamp>,
    /// ID of the current version; changes whenever `code` or `purpose` changes.
    #[serde(rename = "versionId", skip_serializing_if = "Option::is_none")]
    pub version_id: Option<String>,
}

/// `ClickStackAppListItem` from the ClickHouse Cloud API (Beta).
///
/// Summary item returned by `click_stack_list_apps` (omits `code`, `purpose`, and `manifest`).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ClickStackAppListItem {
    #[serde(rename = "createdAt", skip_serializing_if = "Option::is_none")]
    pub created_at: Option<jiff::Timestamp>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(rename = "isShared", skip_serializing_if = "Option::is_none")]
    pub is_shared: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// The app's tags.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tags: Option<Vec<String>>,
    #[serde(rename = "updatedAt", skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<jiff::Timestamp>,
    #[serde(rename = "versionId", skip_serializing_if = "Option::is_none")]
    pub version_id: Option<String>,
}

/// `ClickStackAppManifest` from the ClickHouse Cloud API (Beta).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ClickStackAppManifest {
    #[serde(rename = "builtAt", skip_serializing_if = "Option::is_none")]
    pub built_at: Option<jiff::Timestamp>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub purpose: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub queries: Option<Vec<ClickStackAppManifestQuery>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub requests: Option<Vec<String>>,
    #[serde(rename = "runtimeVersion", skip_serializing_if = "Option::is_none")]
    pub runtime_version: Option<i64>,
}

/// `ClickStackAppManifestQuery` from the ClickHouse Cloud API (Beta).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ClickStackAppManifestQuery {
    #[serde(rename = "connectionId", skip_serializing_if = "Option::is_none")]
    pub connection_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub query: Option<String>,
    #[serde(rename = "sourceId", skip_serializing_if = "Option::is_none")]
    pub source_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unresolved: Option<bool>,
}

/// `ClickStackAppInput` from the ClickHouse Cloud API (Beta).
///
/// Request payload for `click_stack_create_app` and `click_stack_validate_app`.
/// The response variant returned in `ClickStackAppValidateResponse.normalized`
/// is [`ClickStackAppInputResponse`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ClickStackAppInput {
    pub code: String,
    #[serde(rename = "isShared", skip_serializing_if = "Option::is_none")]
    pub is_shared: Option<bool>,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub purpose: Option<String>,
    /// Tags for finding the app, as on dashboards; exact duplicates are removed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tags: Option<Vec<String>>,
}

/// `ClickStackAppInput` from the ClickHouse Cloud API, in response position.
///
/// Response variant of [`ClickStackAppInput`]; convert it with `TryFrom` to
/// send the normalized body back to create or validate an app.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ClickStackAppInputResponse {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    #[serde(rename = "isShared", skip_serializing_if = "Option::is_none")]
    pub is_shared: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub purpose: Option<String>,
    /// Tags for finding the app, as on dashboards; exact duplicates are removed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tags: Option<Vec<String>>,
}

/// `ClickStackAppUpdateInput` from the ClickHouse Cloud API (Beta).
///
/// Request payload for `click_stack_update_app`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ClickStackAppUpdateInput {
    pub code: String,
    #[serde(rename = "isShared")]
    pub is_shared: bool,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub purpose: Option<String>,
    /// Tags for finding the app, as on dashboards; exact duplicates are removed.
    /// `None` omits the field, which clears the app's existing tags.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tags: Option<Vec<String>>,
}

/// `ClickStackAppValidateResponse` from the ClickHouse Cloud API (Beta).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ClickStackAppValidateResponse {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub errors: Option<Vec<ClickStackAppValidateResponseErrorsItem>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub normalized: Option<ClickStackAppInputResponse>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub valid: Option<bool>,
}

/// `ClickStackAppValidateResponseErrorsItem` from the ClickHouse Cloud API (Beta).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ClickStackAppValidateResponseErrorsItem {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
}

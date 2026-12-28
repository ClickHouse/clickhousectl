use super::{ByocConfig, OrganizationPrivateEndpoint, OrganizationPrivateEndpointsPatch};
use serde::{Deserialize, Serialize};

/// `ActiveBalance` from the ClickHouse Cloud API.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ActiveBalance {
    #[serde(rename = "amountSpent", skip_serializing_if = "Option::is_none")]
    pub amount_spent: Option<f64>,
    #[serde(rename = "expirationDate", skip_serializing_if = "Option::is_none")]
    pub expiration_date: Option<jiff::Timestamp>,
    #[serde(rename = "id", skip_serializing_if = "Option::is_none")]
    pub id: Option<uuid::Uuid>,
    #[serde(
        rename = "remainingPrepaidCredits",
        skip_serializing_if = "Option::is_none"
    )]
    pub remaining_prepaid_credits: Option<f64>,
    #[serde(rename = "startDate", skip_serializing_if = "Option::is_none")]
    pub start_date: Option<jiff::Timestamp>,
    #[serde(rename = "totalAmount", skip_serializing_if = "Option::is_none")]
    pub total_amount: Option<f64>,
}

/// `ActiveBalances` from the ClickHouse Cloud API.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ActiveBalances {
    #[serde(rename = "prepaidBalances", skip_serializing_if = "Option::is_none")]
    pub prepaid_balances: Option<Vec<ActiveBalance>>,
    #[serde(
        rename = "totalRemainingPrepaidCredits",
        skip_serializing_if = "Option::is_none"
    )]
    pub total_remaining_prepaid_credits: Option<f64>,
}

/// `PrometheusDiscoveryLabels` from the ClickHouse Cloud API.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct PrometheusDiscoveryLabels {
    #[serde(
        rename = "__meta_clickhouse_provider",
        skip_serializing_if = "Option::is_none"
    )]
    pub meta_clickhouse_provider: Option<String>,
    #[serde(
        rename = "__meta_clickhouse_region",
        skip_serializing_if = "Option::is_none"
    )]
    pub meta_clickhouse_region: Option<String>,
    /// Type of service the target scrapes: `clickhouse` or `postgres`.
    #[serde(
        rename = "__meta_clickhouse_service_type",
        skip_serializing_if = "Option::is_none"
    )]
    pub meta_clickhouse_service_type: Option<String>,
    #[serde(rename = "__metrics_path__", skip_serializing_if = "Option::is_none")]
    pub metrics_path: Option<String>,
    #[serde(
        rename = "__param_filtered_metrics",
        skip_serializing_if = "Option::is_none"
    )]
    pub param_filtered_metrics: Option<String>,
    #[serde(rename = "__scheme__", skip_serializing_if = "Option::is_none")]
    pub scheme: Option<String>,
    #[serde(
        rename = "clickhouse_discovery_service_name",
        skip_serializing_if = "Option::is_none"
    )]
    pub clickhouse_discovery_service_name: Option<String>,
    #[serde(rename = "clickhouse_org_id", skip_serializing_if = "Option::is_none")]
    pub clickhouse_org_id: Option<uuid::Uuid>,
    #[serde(
        rename = "clickhouse_service_id",
        skip_serializing_if = "Option::is_none"
    )]
    pub clickhouse_service_id: Option<uuid::Uuid>,
    /// Labels the spec allows beyond the named ones (`additionalProperties`).
    #[serde(
        flatten,
        deserialize_with = "crate::serde_helpers::deserialize_flattened_string_map",
        skip_serializing_if = "Option::is_none"
    )]
    pub additional_labels: Option<std::collections::BTreeMap<String, String>>,
}

/// `PrometheusDiscoveryTargetGroup` from the ClickHouse Cloud API.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct PrometheusDiscoveryTargetGroup {
    #[serde(rename = "labels", skip_serializing_if = "Option::is_none")]
    pub labels: Option<PrometheusDiscoveryLabels>,
    #[serde(rename = "targets", skip_serializing_if = "Option::is_none")]
    pub targets: Option<Vec<String>>,
}

/// `Organization` from the ClickHouse Cloud API.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Organization {
    /// Whether the organization settings allow AI inputs, outputs and related
    /// metadata to be used for product improvement and support. Read-only.
    #[serde(
        rename = "aiDataUseForProductImprovementEnabled",
        skip_serializing_if = "Option::is_none"
    )]
    pub ai_data_use_for_product_improvement_enabled: Option<bool>,
    #[serde(rename = "byocConfig", skip_serializing_if = "Option::is_none")]
    pub byoc_config: Option<Vec<ByocConfig>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub capabilities: Option<OrganizationCapabilities>,
    #[serde(rename = "createdAt", skip_serializing_if = "Option::is_none")]
    pub created_at: Option<jiff::Timestamp>,
    #[serde(rename = "enableCoreDumps", skip_serializing_if = "Option::is_none")]
    pub enable_core_dumps: Option<bool>,
    /// Status of the organization's HIPAA business associate agreement
    /// (`not_requested`, `in_progress`, `signed`, or future values). Read-only.
    #[serde(
        rename = "hipaaContractStatus",
        skip_serializing_if = "Option::is_none"
    )]
    pub hipaa_contract_status: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<uuid::Uuid>,
    /// Whether the organization has a signed HIPAA business associate
    /// agreement, which creating a service with `complianceType` `hipaa`
    /// requires. Read-only.
    #[serde(rename = "isHipaaEnabled", skip_serializing_if = "Option::is_none")]
    pub is_hipaa_enabled: Option<bool>,
    /// Whether PCI compliance is enabled for the organization.
    #[serde(rename = "isPciEnabled", skip_serializing_if = "Option::is_none")]
    pub is_pci_enabled: Option<bool>,
    /// Whether knowledge-based AI support, which answers support questions
    /// with a model trained on public documentation, is turned on in the
    /// organization settings. Read-only.
    #[serde(
        rename = "knowledgeBasedAiSupportEnabled",
        skip_serializing_if = "Option::is_none"
    )]
    pub knowledge_based_ai_support_enabled: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(rename = "privateEndpoints", skip_serializing_if = "Option::is_none")]
    pub private_endpoints: Option<Vec<OrganizationPrivateEndpoint>>,
}

/// `OrganizationCapabilities` from the ClickHouse Cloud API.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct OrganizationCapabilities {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub snapshots: Option<bool>,
}

/// `OrganizationPatchRequest` from the ClickHouse Cloud API.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct OrganizationPatchRequest {
    #[serde(rename = "enableCoreDumps", skip_serializing_if = "Option::is_none")]
    pub enable_core_dumps: Option<bool>,
    /// Turn PCI compliance on or off for the organization.
    #[serde(rename = "isPciEnabled", skip_serializing_if = "Option::is_none")]
    pub is_pci_enabled: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(rename = "privateEndpoints", skip_serializing_if = "Option::is_none")]
    pub private_endpoints: Option<OrganizationPrivateEndpointsPatch>,
}

/// Values of `CreditBalanceType` in the Cloud API.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub enum CreditBalanceType {
    #[serde(rename = "prepaid")]
    #[default]
    Prepaid,
    #[serde(rename = "trial")]
    Trial,
    #[serde(untagged)]
    Unknown(String),
}
impl std::fmt::Display for CreditBalanceType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Prepaid => write!(f, "prepaid"),
            Self::Trial => write!(f, "trial"),
            Self::Unknown(value) => write!(f, "{value}"),
        }
    }
}

/// Values of `NotificationType.severity` in the Cloud API.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub enum NotificationTypeSeverity {
    #[serde(rename = "info")]
    #[default]
    Info,
    #[serde(rename = "warning")]
    Warning,
    #[serde(rename = "critical")]
    Critical,
    /// Catch-all for unknown or newly-added values.
    #[serde(untagged)]
    Unknown(String),
}
impl std::fmt::Display for NotificationTypeSeverity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Info => write!(f, "info"),
            Self::Warning => write!(f, "warning"),
            Self::Critical => write!(f, "critical"),
            Self::Unknown(value) => write!(f, "{value}"),
        }
    }
}

/// A retained organization notification (Beta).
///
/// Notification types, severities and resource kinds remain open strings.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Notification {
    #[serde(rename = "id", skip_serializing_if = "Option::is_none")]
    pub id: Option<uuid::Uuid>,
    #[serde(rename = "type", skip_serializing_if = "Option::is_none")]
    pub r#type: Option<String>,
    #[serde(rename = "severity", skip_serializing_if = "Option::is_none")]
    pub severity: Option<String>,
    #[serde(rename = "resourceType", skip_serializing_if = "Option::is_none")]
    pub resource_type: Option<String>,
    #[serde(rename = "resourceId", skip_serializing_if = "Option::is_none")]
    pub resource_id: Option<String>,
    #[serde(rename = "resourceName", skip_serializing_if = "Option::is_none")]
    pub resource_name: Option<String>,
    #[serde(rename = "createdAt", skip_serializing_if = "Option::is_none")]
    pub created_at: Option<jiff::Timestamp>,
    #[serde(rename = "title", skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(rename = "description", skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

/// `NotificationType` from the ClickHouse Cloud API.
///
/// A notification type the organization is entitled to. `category` and
/// `resource_type` are open sets on the wire, so they stay strings.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct NotificationType {
    /// Stable identifier of the notification type.
    #[serde(rename = "name", skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(rename = "title", skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(rename = "description", skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(rename = "category", skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
    #[serde(rename = "severity", skip_serializing_if = "Option::is_none")]
    pub severity: Option<NotificationTypeSeverity>,
    #[serde(rename = "resourceType", skip_serializing_if = "Option::is_none")]
    pub resource_type: Option<String>,
    /// Whether the per-role delivery default can be changed.
    #[serde(rename = "isConfigurable", skip_serializing_if = "Option::is_none")]
    pub is_configurable: Option<bool>,
    /// `false` when the caller lacks the permission this type requires.
    #[serde(rename = "isAvailable", skip_serializing_if = "Option::is_none")]
    pub is_available: Option<bool>,
}

/// `CreditBalance` from the ClickHouse Cloud API.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct CreditBalance {
    #[serde(rename = "id", skip_serializing_if = "Option::is_none")]
    pub id: Option<uuid::Uuid>,
    #[serde(rename = "type", skip_serializing_if = "Option::is_none")]
    pub r#type: Option<CreditBalanceType>,
    #[serde(rename = "remainingCredits", skip_serializing_if = "Option::is_none")]
    pub remaining_credits: Option<f64>,
    #[serde(rename = "totalAmount", skip_serializing_if = "Option::is_none")]
    pub total_amount: Option<f64>,
    #[serde(rename = "amountSpent", skip_serializing_if = "Option::is_none")]
    pub amount_spent: Option<f64>,
    #[serde(rename = "startDate", skip_serializing_if = "Option::is_none")]
    pub start_date: Option<jiff::Timestamp>,
    #[serde(rename = "expirationDate", skip_serializing_if = "Option::is_none")]
    pub expiration_date: Option<jiff::Timestamp>,
}

/// `CreditBalances` from the ClickHouse Cloud API.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct CreditBalances {
    #[serde(
        rename = "totalRemainingCredits",
        skip_serializing_if = "Option::is_none"
    )]
    pub total_remaining_credits: Option<f64>,
    #[serde(rename = "balances", skip_serializing_if = "Option::is_none")]
    pub balances: Option<Vec<CreditBalance>>,
}

/// `PublicPreview` from the ClickHouse Cloud API (Beta).
///
/// A preview feature and whether it is on for the organization.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct PublicPreview {
    /// Whether the caller may switch the preview feature on or off.
    #[serde(rename = "canToggle", skip_serializing_if = "Option::is_none")]
    pub can_toggle: Option<bool>,
    #[serde(rename = "description", skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(rename = "docsUrl", skip_serializing_if = "Option::is_none")]
    pub docs_url: Option<String>,
    #[serde(rename = "enabled", skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
    /// Stable identifier, used as the preview ID when patching.
    #[serde(rename = "id", skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(rename = "name", skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

/// `PublicPreviewPatchRequest` from the ClickHouse Cloud API (Beta).
///
/// The server requires `enabled`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct PublicPreviewPatchRequest {
    #[serde(rename = "enabled", skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
}

/// `Region` from the ClickHouse Cloud API: a region the organization can see,
/// and whether it takes new services from the organization.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Region {
    /// Whether this region takes new services from the organization. False
    /// when the region has limited capacity and the organization has no
    /// access, or when a marketplace subscription limits the organization to
    /// another cloud provider. Organization-wide limits are not checked.
    #[serde(rename = "canCreateService", skip_serializing_if = "Option::is_none")]
    pub can_create_service: Option<bool>,
    /// Region ID to pass as `region` when creating a service. A private region
    /// ID may not be a known `ServicePostRequestRegion` value; the API still
    /// accepts it through `ServicePostRequestRegion::Unknown`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// Display name of the region.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Cloud provider: `aws`, `gcp`, or `azure`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
}

/// `WarehouseSettings` from the ClickHouse Cloud API (Beta).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct WarehouseSettings {
    /// Release channel configured for the warehouse (e.g. `slow`, `default`, `fast`). Read-only.
    #[serde(rename = "releaseChannel", skip_serializing_if = "Option::is_none")]
    pub release_channel: Option<String>,
}

/// `WarehouseService` from the ClickHouse Cloud API (Beta).
///
/// Summary of a service belonging to a [`Warehouse`]. Use the services
/// endpoints for full service details.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct WarehouseService {
    /// Unique service ID.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<uuid::Uuid>,
    /// Name of the service.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// True if this is the primary service of the warehouse.
    #[serde(rename = "isPrimary", skip_serializing_if = "Option::is_none")]
    pub is_primary: Option<bool>,
    /// True if this service is read-only.
    #[serde(rename = "isReadonly", skip_serializing_if = "Option::is_none")]
    pub is_readonly: Option<bool>,
    /// Current state of the service (open string on the wire, e.g. `running`, `stopped`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub state: Option<String>,
}

/// `Warehouse` from the ClickHouse Cloud API (Beta).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Warehouse {
    /// Unique warehouse ID.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<uuid::Uuid>,
    /// Name of the warehouse.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Cloud provider the warehouse runs on (e.g. `aws`, `gcp`, `azure`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
    /// Region the warehouse and all of its services run in.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub region: Option<String>,
    /// Creation timestamp of the warehouse.
    #[serde(rename = "createdAt", skip_serializing_if = "Option::is_none")]
    pub created_at: Option<jiff::Timestamp>,
    /// Warehouse settings.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub settings: Option<WarehouseSettings>,
    /// All services in the warehouse that the caller can view: the primary
    /// service first, then by creation date, oldest first.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub services: Option<Vec<WarehouseService>>,
}

/// `WarehousePatchRequest` from the ClickHouse Cloud API (Beta).
///
/// Request body for [`crate::Client::warehouse_update`]. Every field is
/// optional; only the fields sent are changed.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct WarehousePatchRequest {
    /// New name of the warehouse: alphanumerical with whitespace, 1 to 50
    /// characters, unique within the organization ignoring case.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

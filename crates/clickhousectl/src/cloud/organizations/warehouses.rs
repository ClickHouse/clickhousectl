use super::cli::WarehouseTarget;
use crate::cloud::client::{CloudClient, ResourceKind, Result as CloudResult, Scope};
use crate::cloud::output::{ABSENT, or_absent, yes_no};
use crate::cloud::selectors::{IdPattern, ResourceFlag};
use crate::cloud::shared::{format_rfc3339, resolve_org_id};
use clickhouse_cloud_api::models::{Warehouse, WarehousePatchRequest, WarehouseService};
use tabled::{Table, Tabled, settings::Style};

/// `--warehouse <ID_OR_NAME>`: warehouse IDs are UUIDs.
const WAREHOUSE_FLAG: ResourceFlag =
    ResourceFlag::new("warehouse", ResourceKind::Warehouse, IdPattern::UUID);

pub(super) async fn warehouse_list(client: &CloudClient, json: bool) -> CloudResult<()> {
    let org_id = resolve_org_id(client).await?;
    let warehouses = client.list_warehouses(&org_id).await?;

    if json {
        println!("{}", serde_json::to_string_pretty(&warehouses)?);
    } else if warehouses.is_empty() {
        println!("No warehouses found.");
    } else {
        println!("{}", warehouses_table(&warehouses));
    }
    Ok(())
}

pub(super) async fn warehouse_get(
    client: &CloudClient,
    target: &WarehouseTarget,
    json: bool,
) -> CloudResult<()> {
    let org_id = resolve_org_id(client).await?;
    let warehouse_id = resolve_warehouse_id(client, &org_id, target).await?;
    let warehouse = client.get_warehouse(&org_id, &warehouse_id).await?;
    print_warehouse(&warehouse, json)
}

pub(super) fn build_warehouse_update_request(new_name: String) -> WarehousePatchRequest {
    WarehousePatchRequest {
        name: Some(new_name),
    }
}

pub(super) async fn warehouse_update(
    client: &CloudClient,
    target: &WarehouseTarget,
    request: &WarehousePatchRequest,
    json: bool,
) -> CloudResult<()> {
    let org_id = resolve_org_id(client).await?;
    let warehouse_id = resolve_warehouse_id(client, &org_id, target).await?;
    let warehouse = client
        .update_warehouse(&org_id, &warehouse_id, request)
        .await?;
    print_warehouse(&warehouse, json)
}

async fn resolve_warehouse_id(
    client: &CloudClient,
    org_id: &str,
    target: &WarehouseTarget,
) -> CloudResult<String> {
    WAREHOUSE_FLAG
        .resolve(Scope::Organization(org_id), &target.warehouse, || async {
            let rows = client.list_warehouses(org_id).await?;
            Ok(rows.into_iter().map(|w| (w.name, w.id)).collect())
        })
        .await
}

fn print_warehouse(warehouse: &Warehouse, json: bool) -> CloudResult<()> {
    if json {
        println!("{}", serde_json::to_string_pretty(warehouse)?);
    } else {
        print!("{}", render_warehouse_details(warehouse));
    }
    Ok(())
}

fn warehouses_table(warehouses: &[Warehouse]) -> String {
    #[derive(Tabled)]
    struct Row {
        #[tabled(rename = "ID")]
        id: String,
        #[tabled(rename = "Name")]
        name: String,
        #[tabled(rename = "Provider")]
        provider: String,
        #[tabled(rename = "Region")]
        region: String,
        #[tabled(rename = "Services")]
        services: String,
        #[tabled(rename = "Release Channel")]
        release_channel: String,
        #[tabled(rename = "Created")]
        created: String,
    }
    let rows: Vec<Row> = warehouses
        .iter()
        .map(|warehouse| Row {
            id: or_absent(warehouse.id),
            name: or_absent(warehouse.name.as_deref()),
            provider: or_absent(warehouse.provider.as_deref()),
            region: or_absent(warehouse.region.as_deref()),
            services: or_absent(warehouse.services.as_ref().map(Vec::len)),
            release_channel: or_absent(
                warehouse
                    .settings
                    .as_ref()
                    .and_then(|settings| settings.release_channel.as_deref()),
            ),
            created: or_absent(warehouse.created_at.map(format_rfc3339)),
        })
        .collect();
    Table::new(rows).with(Style::markdown()).to_string()
}

fn render_warehouse_details(warehouse: &Warehouse) -> String {
    let mut out = String::new();
    out.push_str(&format!("ID: {}\n", or_absent(warehouse.id)));
    out.push_str(&format!("Name: {}\n", or_absent(warehouse.name.as_deref())));
    out.push_str(&format!(
        "Provider: {}\n",
        or_absent(warehouse.provider.as_deref())
    ));
    out.push_str(&format!(
        "Region: {}\n",
        or_absent(warehouse.region.as_deref())
    ));
    out.push_str(&format!(
        "Release channel: {}\n",
        or_absent(
            warehouse
                .settings
                .as_ref()
                .and_then(|settings| settings.release_channel.as_deref())
        )
    ));
    out.push_str(&format!(
        "Created: {}\n",
        or_absent(warehouse.created_at.map(format_rfc3339))
    ));

    match warehouse.services.as_deref() {
        Some(services) if !services.is_empty() => {
            out.push_str("\nServices:\n");
            out.push_str(&warehouse_services_table(services));
            out.push('\n');
        }
        Some(_) => {
            out.push_str("\nServices: none\n");
        }
        None => {
            out.push_str(&format!("\nServices: {ABSENT}\n"));
        }
    }
    out
}

fn warehouse_services_table(services: &[WarehouseService]) -> String {
    #[derive(Tabled)]
    struct Row {
        #[tabled(rename = "ID")]
        id: String,
        #[tabled(rename = "Name")]
        name: String,
        #[tabled(rename = "Primary")]
        is_primary: String,
        #[tabled(rename = "Read-only")]
        is_readonly: String,
        #[tabled(rename = "State")]
        state: String,
    }
    let rows: Vec<Row> = services
        .iter()
        .map(|service| Row {
            id: or_absent(service.id),
            name: or_absent(service.name.as_deref()),
            is_primary: yes_no(service.is_primary),
            is_readonly: yes_no(service.is_readonly),
            state: or_absent(service.state.as_deref()),
        })
        .collect();
    Table::new(rows).with(Style::markdown()).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_warehouse_update_request_sends_only_the_new_name() {
        let request = build_warehouse_update_request("Analytics Warehouse".to_string());
        assert_eq!(
            serde_json::to_value(&request).unwrap(),
            serde_json::json!({"name": "Analytics Warehouse"})
        );
    }

    #[test]
    fn warehouses_table_renders_full_and_sparse_rows() {
        let full: Warehouse = serde_json::from_value(serde_json::json!({
            "id": "a1b2c3d4-e5f6-7890-abcd-ef1234567890",
            "name": "analytics-wh",
            "provider": "gcp",
            "region": "us-central1",
            "createdAt": "2026-03-14T09:21:00Z",
            "settings": {"releaseChannel": "fast"},
            "services": [
                {"id": "b1b2c3d4-e5f6-7890-abcd-ef1234567890", "name": "primary"},
                {"id": "c1b2c3d4-e5f6-7890-abcd-ef1234567890", "name": "replica"}
            ]
        }))
        .unwrap();
        let table = warehouses_table(&[full, Warehouse::default()]);
        let rows: Vec<Vec<&str>> = table
            .lines()
            .skip(2)
            .map(|line| line.trim_matches('|').split('|').map(str::trim).collect())
            .collect();
        assert_eq!(
            rows,
            [
                vec![
                    "a1b2c3d4-e5f6-7890-abcd-ef1234567890",
                    "analytics-wh",
                    "gcp",
                    "us-central1",
                    "2",
                    "fast",
                    "2026-03-14T09:21:00Z",
                ],
                vec![ABSENT; 7],
            ],
            "{table}"
        );
    }

    #[test]
    fn render_warehouse_details_handles_full_empty_and_absent_services() {
        let full: Warehouse = serde_json::from_value(serde_json::json!({
            "id": "a1b2c3d4-e5f6-7890-abcd-ef1234567890",
            "name": "analytics-wh",
            "provider": "aws",
            "region": "us-east-1",
            "createdAt": "2026-03-14T09:21:00Z",
            "settings": {"releaseChannel": "default"},
            "services": [
                {
                    "id": "b1b2c3d4-e5f6-7890-abcd-ef1234567890",
                    "name": "primary-svc",
                    "isPrimary": true,
                    "isReadonly": false,
                    "state": "running"
                },
                {}
            ]
        }))
        .unwrap();
        let rendered = render_warehouse_details(&full);
        for expected in [
            "a1b2c3d4-e5f6-7890-abcd-ef1234567890",
            "analytics-wh",
            "aws",
            "us-east-1",
            "default",
            "2026-03-14T09:21:00Z",
            "b1b2c3d4-e5f6-7890-abcd-ef1234567890",
            "primary-svc",
            "yes",
            "no",
            "running",
        ] {
            assert!(rendered.contains(expected), "{expected}: {rendered}");
        }

        let empty_services = Warehouse {
            services: Some(vec![]),
            ..Warehouse::default()
        };
        assert!(render_warehouse_details(&empty_services).contains("Services: none"));

        let absent = render_warehouse_details(&Warehouse::default());
        assert!(absent.contains(&format!("ID: {ABSENT}")));
        assert!(absent.contains(&format!("Services: {ABSENT}")));
    }
}

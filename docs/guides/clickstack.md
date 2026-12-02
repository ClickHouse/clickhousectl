# Configure ClickStack dashboards and alerts

[All documentation](../README.md)

Use an existing Managed ClickStack service with a configured source. Only `list` and `get` support OAuth; `validate`, `create`, `update`, `delete`, `silence`, and `unsilence` require an [API key](../reference/authentication.md). The CLI manages `source`, `role`, `saved-search`, `dashboard`, `alert`, `webhook`, and `app` (Beta) resources via JSON files (`--file -` reads stdin).

## Select a source

```bash
clickhousectl cloud clickstack source list <service-id>
clickhousectl cloud clickstack source get <service-id> <source-id>
```

- `<service-id>` comes from `cloud clickhouse list`. All 7 resource families accept `--name <resource-name>` in place of a child ID; a child `--name` never selects the parent service.
- Log and trace sources accept `rowKeyExpression`, `mapKeyIndexMaxParts`, and `mapKeyIndexPartSelection`; PromQL sources accept `promqlBackend`. Role updates require `permissions` (`name` and `description` are optional).

## Validate and create a dashboard

Save as `dashboard.json`, replacing `<source-id>`:

```json
{
  "name": "Event volume",
  "tiles": [
    {
      "name": "Event count",
      "x": 0,
      "y": 0,
      "w": 6,
      "h": 3,
      "config": {
        "displayType": "line",
        "sourceId": "<source-id>",
        "select": [{"aggFn": "count"}]
      }
    }
  ]
}
```

```bash
clickhousectl cloud clickstack dashboard validate <service-id> --file dashboard.json
clickhousectl cloud clickstack dashboard create <service-id> --file dashboard.json
clickhousectl cloud clickstack dashboard get <service-id> <dashboard-id>
```

- **Chart types:** Omitting `configType` creates a builder chart (`select`); `sql` uses `connectionId` and `sqlTemplate`; `promql` queries `expressions` against a `promql` source. Inline alert charts support the same three kinds.
- **Filters:** Supported `type` values are `QUERY_EXPRESSION`, `STATIC_LIST`, `PROMETHEUS_LABEL`, `SOURCE_FILTER`, `DATA_SOURCE`, `CONNECTION`, `SQL_QUERY`, and `ADHOC` (store `ADHOC` selections in `savedFilterValues` as `{"type":"adhoc","name":"<variable-name>","conditions":[...]}`).
- **Validation:** `validate` checks a **create** body without saving (not the update body). The CLI validates JSON structure, required top-level fields, and known keys locally (exit 2), while open enum values and unrecognized union variants are passed to the API.

## Safely update an existing resource

**Every ClickStack update replaces the complete resource** (and concurrent updates can overwrite each other). Read the current resource first:

```bash
clickhousectl cloud clickstack dashboard get <service-id> <dashboard-id> --json > dashboard-before.json
clickhousectl cloud clickstack dashboard update <service-id> <dashboard-id> --file dashboard-update.json
clickhousectl cloud clickstack dashboard get <service-id> <dashboard-id>
```

Build the update body from the complete writable fields (do not resubmit raw `get` output or send a partial diff). For dashboards, preserve every existing filter `id` and include every tile, filter, container, tag, `savedQuery`/`savedQueryLanguage`, and `savedFilterValues` to retain. Apply the same rule to sources, roles, saved searches (`name` and `sourceId` required), alerts, and webhooks. Note: `webhook` has no `get` subcommand; inspect current webhooks with `cloud clickstack webhook list <service-id> --json`.

## Add webhooks and alerts

Create a webhook (`service`: `generic`, `slack`, or `incidentio`; `slack` rejects `body`), then reference it in an alert:

```json
{
  "name": "Incident receiver",
  "service": "generic",
  "url": "https://alerts.example.com/clickstack"
}
```

```bash
clickhousectl cloud clickstack webhook validate <service-id> --file webhook.json
clickhousectl cloud clickstack webhook create <service-id> --file webhook.json
```

`webhook validate` checks the body, URL, and template without checking name uniqueness. Protect files containing auth headers or secrets.

Alerts require `threshold`, `thresholdType`, and `interval` (`30s` requires team enablement). Specify destinations with `channels` (1 to 10 distinct entries) or single-destination `channel`:

```json
{
  "source": "tile",
  "dashboardId": "<dashboard-id>",
  "tileId": "<tile-id>",
  "threshold": 100,
  "thresholdType": "above",
  "interval": "5m",
  "channels": [{"type": "webhook", "webhookId": "<webhook-id>", "webhookService": "generic"}]
}
```

```bash
clickhousectl cloud clickstack alert create <service-id> --file alert.json
clickhousectl cloud clickstack alert get <service-id> <alert-id>
```

- Inspect `state` and `executionErrors` after creation.
- `saved_search` alerts use `savedSearchId` instead of `dashboardId`/`tileId`.
- `inline` alerts carry their own `chartConfig` (`line`, `stacked_bar`, `stacked_line`, or `number`), optional `displayName`, and explicit `tags` (inline alerts inherit no tags):

```json
{
  "source": "inline",
  "displayName": "API errors",
  "tags": ["api"],
  "chartConfig": {
    "displayType": "line",
    "sourceId": "<source-id>",
    "select": [{"aggFn": "count"}],
    "where": "ServiceName:api",
    "whereLanguage": "lucene"
  },
  "threshold": 100,
  "thresholdType": "above",
  "interval": "5m",
  "channels": [{"type": "webhook", "webhookId": "<webhook-id>", "webhookService": "generic"}]
}
```

## Silence and filter alerts

- `displayName` is shown in the UI and `alert list` (defaulting to the tile/saved-search/chart name); optional `name` is a Handlebars notification title template. `--name` on `alert` commands matches either `displayName` or `name` and fails on ambiguity.
- Pause notifications with `alert silence` (Beta; requires API key) using a future RFC 3339 `--until` or a duration `--for` (such as `30m`, `2h`, `1d`), and end early with `alert unsilence`. `alert get` shows `silenced.{until,by,at}`:

```bash
clickhousectl cloud clickstack alert silence <service-id> <alert-id> --for 2h
clickhousectl cloud clickstack alert silence <service-id> --name "API errors" --until <RFC3339-future-time>
clickhousectl cloud clickstack alert unsilence <service-id> <alert-id>
```

- `alert list` filters server-side with repeatable `--tag`, `--source`, `--state`, and case-insensitive `--search` (see `alert list --help` for values and limits). Different filter types are ANDed. Note that `--tag` and `--search` match only tags and `displayName` stored directly on the alert, not those inherited from its dashboard or saved search:

```bash
clickhousectl cloud clickstack alert list <service-id> --state ALERT --state PENDING --tag checkout
```

## Manage ClickStack apps (Beta)

Apps are TSX React components compiled on save. Validate a create body (`name`, `code`, optional `isShared` and `purpose`) before creating, and send `name`, `isShared`, and `code` when replacing with `update`:

```bash
clickhousectl cloud clickstack app validate <service-id> --file app.json
clickhousectl cloud clickstack app create <service-id> --file app.json
clickhousectl cloud clickstack app list <service-id>
clickhousectl cloud clickstack app get <service-id> <app-id>
clickhousectl cloud clickstack app update <service-id> <app-id> --file app-update.json
clickhousectl cloud clickstack app delete <service-id> <app-id>
```

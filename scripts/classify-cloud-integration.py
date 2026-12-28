#!/usr/bin/env python3
"""Select live Cloud integration suites for an exact Git revision diff."""

import argparse
import subprocess
import sys
from dataclasses import dataclass
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parent.parent
SUITES = ("service", "postgres", "organization", "clickpipes")
ALL_SUITES = frozenset(SUITES)
NO_SUITES = frozenset()

# Retain mappings when files are deleted or renamed so old diff paths stay classified.
SOURCE_PATH_SUITES = {
    "crates/clickhousectl/src/stdout.rs": NO_SUITES,
    "crates/clickhousectl/src/client_facts.rs": NO_SUITES,
    "crates/clickhousectl/src/feedback.rs": NO_SUITES,
    "crates/clickhousectl/src/search.rs": NO_SUITES,
    "crates/clickhousectl/src/cloud/clickstack.rs": NO_SUITES,
    "crates/clickhousectl/src/cloud/config.rs": NO_SUITES,
    "crates/clickhousectl/src/cloud/permissions.rs": NO_SUITES,
    "crates/clickhousectl/src/cloud/query_api_endpoints.rs": NO_SUITES,
    "crates/clickhousectl/src/cloud/saved_queries.rs": NO_SUITES,
    "crates/clickhousectl/src/cloud/services/jwt_provider.rs": NO_SUITES,
    "crates/clickhousectl/src/cloud/postgres/jwt_provider.rs": NO_SUITES,
    # Exercised live by `live_clickpipe_postgres_cdc_test` (`cloud clickpipe create postgres`).
    "crates/clickhousectl/src/cloud/clickpipes/create.rs": frozenset({"clickpipes"}),
    "crates/clickhousectl/src/cloud/clickpipes/destination.rs": frozenset(
        {"clickpipes"}
    ),
    "crates/clickhousectl/src/cloud/clickpipes/sources/mod.rs": frozenset(
        {"clickpipes"}
    ),
    "crates/clickhousectl/src/cloud/clickpipes/sources/postgres.rs": frozenset(
        {"clickpipes"}
    ),
    "crates/clickhousectl/src/cloud/clickpipes/table_mapping.rs": frozenset(
        {"clickpipes"}
    ),
    # `live_service_query_bind_test` drives `cloud service query` live.
    "crates/clickhousectl/src/cloud/services/query.rs": frozenset({"service"}),
    "crates/clickhousectl/src/cloud/services/query_key.rs": frozenset({"service"}),
    "crates/clickhousectl/src/cloud/udfs.rs": frozenset({"service"}),
    "scripts/check-release-versions.py": NO_SUITES,
    "scripts/tests/test_check_release_versions.py": NO_SUITES,
    "crates/clickhouse-cloud-api/src/client.rs": ALL_SUITES,
    "crates/clickhouse-cloud-api/src/client/activity.rs": frozenset({"organization"}),
    "crates/clickhouse-cloud-api/src/client/api_keys.rs": frozenset(
        {"service", "organization"}
    ),
    "crates/clickhouse-cloud-api/src/client/backups.rs": frozenset({"service"}),
    "crates/clickhouse-cloud-api/src/client/byoc.rs": frozenset({"organization"}),
    # `/v1/claimable` (experimental `cloud trial`) has no live suite.
    "crates/clickhouse-cloud-api/src/client/claimable.rs": NO_SUITES,
    "crates/clickhouse-cloud-api/src/client/clickpipes.rs": frozenset(
        {"clickpipes"}
    ),
    "crates/clickhouse-cloud-api/src/client/clickstack.rs": NO_SUITES,
    "crates/clickhouse-cloud-api/src/client/invitations.rs": frozenset({"organization"}),
    "crates/clickhouse-cloud-api/src/client/jwt_providers.rs": frozenset({"service"}),
    "crates/clickhouse-cloud-api/src/client/members.rs": frozenset({"organization"}),
    "crates/clickhouse-cloud-api/src/client/organizations.rs": frozenset(
        {"service", "organization"}
    ),
    "crates/clickhouse-cloud-api/src/client/postgres.rs": frozenset(
        {"postgres", "clickpipes"}
    ),
    "crates/clickhouse-cloud-api/src/client/query.rs": frozenset({"service"}),
    "crates/clickhouse-cloud-api/src/client/query_advisor.rs": frozenset({"service"}),
    "crates/clickhouse-cloud-api/src/client/query_api_endpoints.rs": frozenset({"service"}),
    "crates/clickhouse-cloud-api/src/client/rbac.rs": frozenset({"organization"}),
    "crates/clickhouse-cloud-api/src/client/saved_queries.rs": frozenset({"service"}),
    "crates/clickhouse-cloud-api/src/client/schema_advisor.rs": frozenset({"service"}),
    "crates/clickhouse-cloud-api/src/client/services.rs": frozenset(
        {"service", "clickpipes"}
    ),
    "crates/clickhouse-cloud-api/src/client/udfs.rs": frozenset({"service"}),
    "crates/clickhouse-cloud-api/src/client/whoami.rs": frozenset({"organization"}),
    "crates/clickhouse-cloud-api/src/convert.rs": ALL_SUITES,
    "crates/clickhouse-cloud-api/src/convert/byoc.rs": frozenset({"organization"}),
    "crates/clickhouse-cloud-api/src/convert/clickstack.rs": NO_SUITES,
    "crates/clickhouse-cloud-api/src/convert/clickpipes.rs": frozenset(
        {"clickpipes"}
    ),
    "crates/clickhouse-cloud-api/src/convert/postgres.rs": frozenset(
        {"postgres", "clickpipes"}
    ),
    "crates/clickhouse-cloud-api/src/convert/service.rs": frozenset(
        {"service", "clickpipes"}
    ),
    "crates/clickhouse-cloud-api/src/convert/services.rs": frozenset(
        {"service", "clickpipes"}
    ),
    "crates/clickhouse-cloud-api/src/convert/shared.rs": ALL_SUITES,
    "crates/clickhouse-cloud-api/src/error.rs": ALL_SUITES,
    "crates/clickhouse-cloud-api/src/lib.rs": ALL_SUITES,
    "crates/clickhouse-cloud-api/src/meta.rs": NO_SUITES,
    "crates/clickhouse-cloud-api/src/meta/operations.rs": NO_SUITES,
    "crates/clickhouse-openapi-analyzer/src/permissions.rs": NO_SUITES,
    "crates/clickhouse-openapi-analyzer/src/responses.rs": NO_SUITES,
    "crates/clickhouse-cloud-api/src/models.rs": ALL_SUITES,
    "crates/clickhouse-cloud-api/src/models/activity.rs": frozenset(
        {"organization"}
    ),
    "crates/clickhouse-cloud-api/src/models/api_keys.rs": frozenset(
        {"service", "organization"}
    ),
    "crates/clickhouse-cloud-api/src/models/backups.rs": frozenset({"service"}),
    "crates/clickhouse-cloud-api/src/models/byoc.rs": frozenset(
        {"service", "organization"}
    ),
    "crates/clickhouse-cloud-api/src/models/clickpipes.rs": frozenset(
        {"clickpipes"}
    ),
    "crates/clickhouse-cloud-api/src/models/clickpipes/bigquery.rs": frozenset(
        {"clickpipes"}
    ),
    "crates/clickhouse-cloud-api/src/models/clickpipes/kafka.rs": frozenset(
        {"clickpipes"}
    ),
    "crates/clickhouse-cloud-api/src/models/clickpipes/kinesis.rs": frozenset(
        {"clickpipes"}
    ),
    "crates/clickhouse-cloud-api/src/models/clickpipes/mod.rs": frozenset(
        {"clickpipes"}
    ),
    "crates/clickhouse-cloud-api/src/models/clickpipes/mongodb.rs": frozenset(
        {"clickpipes"}
    ),
    "crates/clickhouse-cloud-api/src/models/clickpipes/mysql.rs": frozenset(
        {"clickpipes"}
    ),
    "crates/clickhouse-cloud-api/src/models/clickpipes/object_storage.rs": frozenset(
        {"clickpipes"}
    ),
    "crates/clickhouse-cloud-api/src/models/clickpipes/postgres.rs": frozenset(
        {"clickpipes"}
    ),
    "crates/clickhouse-cloud-api/src/models/clickpipes/pubsub.rs": frozenset(
        {"clickpipes"}
    ),
    "crates/clickhouse-cloud-api/src/models/clickpipes/reverse_private_endpoints.rs": frozenset(
        {"clickpipes"}
    ),
    "crates/clickhouse-cloud-api/src/models/clickpipes/schema_discovery.rs": frozenset(
        {"clickpipes"}
    ),
    "crates/clickhouse-cloud-api/src/models/clickstack.rs": NO_SUITES,
    "crates/clickhouse-cloud-api/src/models/clickstack/alerts.rs": NO_SUITES,
    "crates/clickhouse-cloud-api/src/models/clickstack/apps.rs": NO_SUITES,
    "crates/clickhouse-cloud-api/src/models/claimable.rs": NO_SUITES,
    "crates/clickhouse-cloud-api/src/models/clickstack/dashboards.rs": NO_SUITES,
    "crates/clickhouse-cloud-api/src/models/clickstack/enums.rs": NO_SUITES,
    "crates/clickhouse-cloud-api/src/models/clickstack/mod.rs": NO_SUITES,
    "crates/clickhouse-cloud-api/src/models/clickstack/roles.rs": NO_SUITES,
    "crates/clickhouse-cloud-api/src/models/clickstack/saved_searches.rs": NO_SUITES,
    "crates/clickhouse-cloud-api/src/models/clickstack/sources.rs": NO_SUITES,
    "crates/clickhouse-cloud-api/src/models/clickstack/tiles.rs": NO_SUITES,
    "crates/clickhouse-cloud-api/src/models/clickstack/webhooks.rs": NO_SUITES,
    "crates/clickhouse-cloud-api/src/models/clickstack_enums.rs": NO_SUITES,
    "crates/clickhouse-cloud-api/src/models/invitations.rs": frozenset(
        {"organization"}
    ),
    "crates/clickhouse-cloud-api/src/models/jwt_providers.rs": frozenset({"service"}),
    "crates/clickhouse-cloud-api/src/models/members.rs": frozenset(
        {"organization"}
    ),
    "crates/clickhouse-cloud-api/src/models/organization_private_endpoints.rs": frozenset(
        {"service", "organization"}
    ),
    "crates/clickhouse-cloud-api/src/models/organizations.rs": frozenset(
        {"service", "organization"}
    ),
    "crates/clickhouse-cloud-api/src/models/postgres.rs": frozenset(
        {"postgres", "clickpipes"}
    ),
    "crates/clickhouse-cloud-api/src/models/query_advisor.rs": frozenset({"service"}),
    "crates/clickhouse-cloud-api/src/models/query_api_endpoints.rs": frozenset({"service"}),
    "crates/clickhouse-cloud-api/src/models/quotas.rs": NO_SUITES,
    "crates/clickhouse-cloud-api/src/models/rbac.rs": frozenset({"organization"}),
    "crates/clickhouse-cloud-api/src/models/saved_queries.rs": frozenset({"service"}),
    "crates/clickhouse-cloud-api/src/models/schema_advisor.rs": frozenset({"service"}),
    "crates/clickhouse-cloud-api/src/models/scim.rs": NO_SUITES,
    "crates/clickhouse-cloud-api/src/models/services.rs": frozenset(
        {"service", "clickpipes"}
    ),
    "crates/clickhouse-cloud-api/src/models/shared.rs": ALL_SUITES,
    "crates/clickhouse-cloud-api/src/models/udfs.rs": frozenset({"service"}),
    "crates/clickhouse-cloud-api/src/models/whoami.rs": frozenset({"organization"}),
    "crates/clickhouse-cloud-api/src/serde_helpers.rs": ALL_SUITES,
}

TEST_PATH_SUITES = {
    "crates/clickhouse-cloud-api/tests/integration_udf_test.rs": frozenset({"service"}),
    "crates/clickhouse-cloud-api/tests/fixtures/udf_source.zip": frozenset({"service"}),
    "crates/clickhousectl/tests/local_stdout_test.rs": NO_SUITES,
    "crates/clickhouse-openapi-analyzer/tests/fixtures/operation_contracts/before.json": NO_SUITES,
    "crates/clickhouse-openapi-analyzer/tests/fixtures/udf_contracts/before.json": NO_SUITES,
    "crates/clickhouse-openapi-analyzer/tests/fixtures/operation_contracts/after.json": NO_SUITES,
    "crates/clickhousectl/tests/local_docker_status_test.rs": NO_SUITES,
    "crates/clickhousectl/tests/local_engine_lists_test.rs": NO_SUITES,
    "crates/clickhousectl/tests/skills_usage_test.rs": NO_SUITES,
    "crates/clickhousectl/tests/management_json_errors_test.rs": NO_SUITES,
    "crates/clickhousectl/tests/feedback_test.rs": NO_SUITES,
    "crates/clickhousectl/tests/local_client_output_contract_test.rs": NO_SUITES,
    "crates/clickhousectl/tests/local_postgres_client_input_test.rs": NO_SUITES,
    "crates/clickhousectl/tests/local_readonly_no_project_state_test.rs": NO_SUITES,
    "crates/clickhousectl/tests/live_clickpipe_postgres_cdc_test.rs": frozenset(
        {"clickpipes"}
    ),
    "crates/clickhousectl/tests/live_service_query_bind_test.rs": frozenset(
        {"service"}
    ),
    "crates/clickhouse-cloud-api/tests/clickpipes/driver.rs": NO_SUITES,
    "crates/clickhouse-cloud-api/tests/clickpipes/e2e_test.rs": NO_SUITES,
    "crates/clickhouse-cloud-api/tests/clickpipes/kafka_test.rs": NO_SUITES,
    "crates/clickhouse-cloud-api/tests/clickpipes/kinesis_test.rs": NO_SUITES,
    "crates/clickhouse-cloud-api/tests/clickpipes/mongo_test.rs": NO_SUITES,
    "crates/clickhouse-cloud-api/tests/clickpipes/mysql_test.rs": NO_SUITES,
    "crates/clickhouse-cloud-api/tests/clickpipes/postgres_cdc_test.rs": frozenset(
        {"clickpipes"}
    ),
    "crates/clickhouse-cloud-api/tests/clickpipes/postgres_cli_cdc_test.rs": frozenset(
        {"clickpipes"}
    ),
    "crates/clickhouse-cloud-api/tests/clickpipes/postgres_ec2_test.rs": NO_SUITES,
    "crates/clickhouse-cloud-api/tests/clickpipes/s3_test.rs": NO_SUITES,
    "crates/clickhouse-cloud-api/tests/clickpipes/smoke_test.rs": frozenset(
        {"clickpipes"}
    ),
    "crates/clickhouse-cloud-api/tests/clickpipes/stages/kafka.rs": NO_SUITES,
    "crates/clickhouse-cloud-api/tests/clickpipes/stages/kinesis.rs": NO_SUITES,
    "crates/clickhouse-cloud-api/tests/clickpipes/stages/mod.rs": NO_SUITES,
    "crates/clickhouse-cloud-api/tests/clickpipes/stages/mongo.rs": NO_SUITES,
    "crates/clickhouse-cloud-api/tests/clickpipes/stages/mongo_user_data.sh.template": NO_SUITES,
    "crates/clickhouse-cloud-api/tests/clickpipes/stages/mysql.rs": NO_SUITES,
    "crates/clickhouse-cloud-api/tests/clickpipes/stages/mysql_user_data.sh.template": NO_SUITES,
    "crates/clickhouse-cloud-api/tests/clickpipes/stages/postgres.rs": NO_SUITES,
    "crates/clickhouse-cloud-api/tests/clickpipes/stages/postgres_user_data.sh.template": NO_SUITES,
    "crates/clickhouse-cloud-api/tests/clickpipes/stages/redpanda_user_data_mtls.sh.template": NO_SUITES,
    "crates/clickhouse-cloud-api/tests/clickpipes/stages/redpanda_user_data_scram_tls.sh.template": NO_SUITES,
    "crates/clickhouse-cloud-api/tests/clickpipes/stages/s3.rs": NO_SUITES,
    "crates/clickhouse-cloud-api/tests/clickpipes/support.rs": frozenset(
        {"clickpipes"}
    ),
    "crates/clickhouse-cloud-api/tests/client/activity.rs": NO_SUITES,
    "crates/clickhouse-cloud-api/tests/client/api_keys.rs": NO_SUITES,
    "crates/clickhouse-cloud-api/tests/client/backups.rs": NO_SUITES,
    "crates/clickhouse-cloud-api/tests/client/byoc.rs": NO_SUITES,
    "crates/clickhouse-cloud-api/tests/client/claimable.rs": NO_SUITES,
    "crates/clickhouse-cloud-api/tests/client/clickpipes.rs": NO_SUITES,
    "crates/clickhouse-cloud-api/tests/client/clickstack.rs": NO_SUITES,
    "crates/clickhouse-cloud-api/tests/client/client.rs": NO_SUITES,
    "crates/clickhouse-cloud-api/tests/client/invitations.rs": NO_SUITES,
    "crates/clickhouse-cloud-api/tests/client/main.rs": NO_SUITES,
    "crates/clickhouse-cloud-api/tests/client/jwt_providers.rs": NO_SUITES,
    "crates/clickhouse-cloud-api/tests/client/members.rs": NO_SUITES,
    "crates/clickhouse-cloud-api/tests/client/organizations.rs": NO_SUITES,
    "crates/clickhouse-cloud-api/tests/client/postgres.rs": NO_SUITES,
    "crates/clickhouse-cloud-api/tests/client/query_advisor.rs": NO_SUITES,
    "crates/clickhouse-cloud-api/tests/client/query_api_endpoints.rs": NO_SUITES,
    "crates/clickhouse-cloud-api/tests/client/rbac.rs": NO_SUITES,
    "crates/clickhouse-cloud-api/tests/client/saved_queries.rs": NO_SUITES,
    "crates/clickhouse-cloud-api/tests/client/schema_advisor.rs": NO_SUITES,
    "crates/clickhouse-cloud-api/tests/client/services.rs": NO_SUITES,
    "crates/clickhouse-cloud-api/tests/client/udfs.rs": NO_SUITES,
    "crates/clickhouse-cloud-api/tests/client/whoami.rs": NO_SUITES,
    "crates/clickhouse-cloud-api/tests/client_test.rs": NO_SUITES,
    "crates/clickhouse-cloud-api/tests/common/mod.rs": ALL_SUITES,
    "crates/clickhouse-cloud-api/tests/common/support.rs": ALL_SUITES,
    "crates/clickhouse-cloud-api/tests/integration_org_test.rs": frozenset(
        {"organization"}
    ),
    "crates/clickhouse-cloud-api/tests/integration_postgres_test.rs": frozenset(
        {"postgres"}
    ),
    "crates/clickhouse-cloud-api/tests/integration_test.rs": frozenset({"service"}),
    "crates/clickhouse-cloud-api/tests/model_facade_test.rs": NO_SUITES,
    "crates/clickhouse-cloud-api/tests/models/activity.rs": NO_SUITES,
    "crates/clickhouse-cloud-api/tests/models/api_keys.rs": NO_SUITES,
    "crates/clickhouse-cloud-api/tests/models/backups.rs": NO_SUITES,
    "crates/clickhouse-cloud-api/tests/models/byoc.rs": NO_SUITES,
    "crates/clickhouse-cloud-api/tests/models/clickpipes.rs": NO_SUITES,
    "crates/clickhouse-cloud-api/tests/models/clickstack.rs": NO_SUITES,
    "crates/clickhouse-cloud-api/tests/models/cross_domain.rs": NO_SUITES,
    "crates/clickhouse-cloud-api/tests/models/jwt_providers.rs": NO_SUITES,
    "crates/clickhouse-cloud-api/tests/models/main.rs": NO_SUITES,
    "crates/clickhouse-cloud-api/tests/models/organizations.rs": NO_SUITES,
    "crates/clickhouse-cloud-api/tests/models/postgres.rs": NO_SUITES,
    "crates/clickhouse-cloud-api/tests/models/query_advisor.rs": NO_SUITES,
    "crates/clickhouse-cloud-api/tests/models/query_api_endpoints.rs": NO_SUITES,
    "crates/clickhouse-cloud-api/tests/models/saved_queries.rs": NO_SUITES,
    "crates/clickhouse-cloud-api/tests/models/schema_advisor.rs": NO_SUITES,
    "crates/clickhouse-cloud-api/tests/models/scim.rs": NO_SUITES,
    "crates/clickhouse-cloud-api/tests/models/services.rs": NO_SUITES,
    "crates/clickhouse-cloud-api/tests/models/shared.rs": NO_SUITES,
    "crates/clickhouse-cloud-api/tests/models/udfs.rs": NO_SUITES,
    "crates/clickhouse-cloud-api/tests/models/whoami.rs": NO_SUITES,
    "crates/clickhouse-cloud-api/tests/models_test.rs": NO_SUITES,
    "crates/clickhouse-cloud-api/tests/run_query_test.rs": NO_SUITES,
    "crates/clickhouse-cloud-api/tests/service_query_key_cli_test.rs": frozenset(
        {"service"}
    ),
    "crates/clickhouse-cloud-api/tests/spec_coverage_test.rs": NO_SUITES,
}

API_SOURCE_PREFIX = "crates/clickhouse-cloud-api/src/"
API_TEST_PREFIX = "crates/clickhouse-cloud-api/tests/"
API_CRATE_PREFIX = "crates/clickhouse-cloud-api/"
ALWAYS_ALL_PATHS = {
    ".github/workflows/cloud-integration.yml",
    "Cargo.lock",
    "scripts/classify-cloud-integration.py",
    "scripts/tests/test_classify_cloud_integration.py",
}
RUST_CONFIG_PATHS = {
    ".cargo/config",
    ".cargo/config.toml",
    ".rustfmt.toml",
    "clippy.toml",
    "rust-toolchain",
    "rust-toolchain.toml",
    "rustfmt.toml",
}


class DiffFormatError(ValueError):
    """The name-status stream cannot be classified safely."""


@dataclass(frozen=True)
class Selection:
    suites: tuple[str, ...]
    failed_closed: bool = False
    reason: str | None = None


def classify_path(path: str) -> frozenset[str] | None:
    """Return mapped suites, an empty known mapping, or None for unknown API code."""
    if path in SOURCE_PATH_SUITES:
        return SOURCE_PATH_SUITES[path]
    if path in TEST_PATH_SUITES:
        return TEST_PATH_SUITES[path]
    if (
        path.startswith(API_SOURCE_PREFIX)
        or path.startswith(API_TEST_PREFIX)
        or (path.startswith(API_CRATE_PREFIX) and path.endswith(".rs"))
    ):
        return None
    if (
        path in ALWAYS_ALL_PATHS
        or path in RUST_CONFIG_PATHS
        or path == "Cargo.toml"
        or path.endswith("/Cargo.toml")
    ):
        return ALL_SUITES
    return NO_SUITES


def parse_name_status(data: bytes) -> list[tuple[str, tuple[str, ...]]]:
    """Parse `git diff --name-status -z`, rejecting anything unexpected."""
    if not data:
        return []
    fields = data.split(b"\0")
    if fields[-1] != b"":
        raise DiffFormatError("name-status output is not NUL terminated")
    fields.pop()

    records = []
    index = 0
    while index < len(fields):
        try:
            status = fields[index].decode("ascii")
        except UnicodeDecodeError as error:
            raise DiffFormatError("non-ASCII diff status") from error
        index += 1

        if status in {"A", "M", "D"}:
            path_count = 1
        elif (
            len(status) > 1
            and status[0] in {"R", "C"}
            and status[1:].isdigit()
            and 0 <= int(status[1:]) <= 100
        ):
            path_count = 2
        else:
            raise DiffFormatError(f"unsupported diff status: {status!r}")

        if index + path_count > len(fields):
            raise DiffFormatError(f"missing path for diff status {status!r}")
        try:
            paths = tuple(
                field.decode("utf-8") for field in fields[index : index + path_count]
            )
        except UnicodeDecodeError as error:
            raise DiffFormatError("non-UTF-8 diff path") from error
        if any(not path for path in paths):
            raise DiffFormatError(f"empty path for diff status {status!r}")
        records.append((status, paths))
        index += path_count
    return records


def select_records(records: list[tuple[str, tuple[str, ...]]]) -> Selection:
    selected = set()
    for _status, paths in records:
        for path in paths:
            suites = classify_path(path)
            if suites is None:
                return Selection(
                    SUITES,
                    failed_closed=True,
                    reason=f"unknown Cloud API source/test path: {path}",
                )
            unknown_suites = set(suites) - ALL_SUITES
            if unknown_suites:
                return Selection(
                    SUITES,
                    failed_closed=True,
                    reason=f"unknown suite mapping for {path}: {sorted(unknown_suites)}",
                )
            selected.update(suites)
    return Selection(tuple(suite for suite in SUITES if suite in selected))


def select_name_status(data: bytes) -> Selection:
    try:
        return select_records(parse_name_status(data))
    except DiffFormatError as error:
        return Selection(SUITES, failed_closed=True, reason=str(error))


def select_revisions(base_sha: str, head_sha: str) -> Selection:
    command = [
        "git",
        "diff",
        "--name-status",
        "-z",
        "--find-renames",
        "--find-copies",
        "--find-copies-harder",
        f"{base_sha}...{head_sha}",
        "--",
    ]
    try:
        result = subprocess.run(command, cwd=REPO_ROOT, capture_output=True)
    except OSError as error:
        return Selection(SUITES, failed_closed=True, reason=f"git diff failed: {error}")
    if result.returncode != 0:
        detail = result.stderr.decode("utf-8", errors="replace").strip()
        return Selection(
            SUITES,
            failed_closed=True,
            reason=f"git diff failed: {detail or f'exit {result.returncode}'}",
        )
    return select_name_status(result.stdout)


def format_suites(suites: tuple[str, ...]) -> str:
    return ",".join(suites) if suites else "none"


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("base_sha")
    parser.add_argument("head_sha")
    args = parser.parse_args()

    selection = select_revisions(args.base_sha, args.head_sha)
    if selection.failed_closed:
        print(f"warning: {selection.reason}; selecting all suites", file=sys.stderr)
    print(format_suites(selection.suites))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

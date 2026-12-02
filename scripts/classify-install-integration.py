#!/usr/bin/env python3
"""Classify paths that can affect live local ClickHouse install checks."""

from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parent.parent

# Keep this exact: local Docker/Postgres changes must not start the live install
# matrix. The static test inventories shared/local Rust sources and every
# subprocess test file, so a new or renamed candidate fails closed until it is
# classified here.
INSTALL_EXACT_PATHS = frozenset(
    {
        ".github/workflows/test-cli.yml",
        ".github/workflows/test-install.yml",
        "Cargo.lock",
        "Cargo.toml",
        "crates/clickhousectl/Cargo.toml",
        "crates/clickhousectl/src/build_info.rs",
        "crates/clickhousectl/src/cli.rs",
        "crates/clickhousectl/src/error.rs",
        "crates/clickhousectl/src/http.rs",
        "crates/clickhousectl/src/init.rs",
        "crates/clickhousectl/src/local/cli.rs",
        "crates/clickhousectl/src/local/discovery.rs",
        "crates/clickhousectl/src/local/mod.rs",
        "crates/clickhousectl/src/local/output.rs",
        "crates/clickhousectl/src/local/procinfo.rs",
        "crates/clickhousectl/src/local/server.rs",
        "crates/clickhousectl/src/local/symlink.rs",
        "crates/clickhousectl/src/main.rs",
        "crates/clickhousectl/src/paths.rs",
        "crates/clickhousectl/src/stdout.rs",
        "crates/clickhousectl/src/timing.rs",
        "crates/clickhousectl/src/user_agent.rs",
        "crates/clickhousectl/tests/local_install_binary_test.rs",
        "crates/clickhousectl/tests/local_install_local_first_test.rs",
        "scripts/classify-install-integration.py",
        "scripts/tests/test_classify_install_integration.py",
    }
)

INSTALL_PREFIXES = ("crates/clickhousectl/src/version_manager/",)

# Explicit non-install mappings make the scope reviewable while allowing the
# inventory test to reject an unclassified new shared/local source or test.
NON_INSTALL_EXACT_PATHS = frozenset(
    {
        "crates/clickhouse-cloud-api/tests/integration_udf_test.rs",
        "crates/clickhouse-cloud-api/tests/fixtures/udf_source.zip",
        "crates/clickhouse-cloud-api/src/meta/operations.rs",
        "crates/clickhouse-openapi-analyzer/src/permissions.rs",
        "crates/clickhouse-openapi-analyzer/src/responses.rs",
        "crates/clickhouse-openapi-analyzer/tests/fixtures/operation_contracts/before.json",
        "crates/clickhouse-openapi-analyzer/tests/fixtures/udf_contracts/before.json",
        "crates/clickhouse-openapi-analyzer/tests/fixtures/operation_contracts/after.json",
        "crates/clickhouse-cloud-api/src/client/jwt_providers.rs",
        "crates/clickhouse-cloud-api/src/client/query_api_endpoints.rs",
        "crates/clickhouse-cloud-api/src/client/saved_queries.rs",
        "crates/clickhouse-cloud-api/src/convert/clickpipes.rs",
        "crates/clickhouse-cloud-api/src/models/jwt_providers.rs",
        "crates/clickhouse-cloud-api/src/models/query_api_endpoints.rs",
        "crates/clickhouse-cloud-api/src/models/saved_queries.rs",
        "crates/clickhouse-cloud-api/src/client/whoami.rs",
        "crates/clickhouse-cloud-api/src/models/whoami.rs",
        "crates/clickhousectl/src/cloud/clickstack.rs",
        "crates/clickhousectl/src/cloud/config.rs",
        "crates/clickhousectl/src/cloud/permissions.rs",
        "crates/clickhousectl/src/cloud/query_api_endpoints.rs",
        "crates/clickhousectl/src/cloud/saved_queries.rs",
        "crates/clickhousectl/src/cloud/services/jwt_provider.rs",
        "crates/clickhousectl/src/cloud/udfs.rs",
        "crates/clickhousectl/src/client_facts.rs",
        "crates/clickhousectl/src/completions.rs",
        "crates/clickhousectl/src/debug_log.rs",
        "crates/clickhousectl/src/dotenv.rs",
        "crates/clickhousectl/src/failure.rs",
        "crates/clickhousectl/src/feedback.rs",
        "crates/clickhousectl/src/local/config.rs",
        "crates/clickhousectl/src/local/docker.rs",
        "crates/clickhousectl/src/local/pg_binaries.rs",
        "crates/clickhousectl/src/local/pg_native.rs",
        "crates/clickhousectl/src/local/postgres.rs",
        "crates/clickhousectl/src/local/udf.rs",
        "crates/clickhousectl/src/search.rs",
        "crates/clickhousectl/src/skills.rs",
        "crates/clickhousectl/src/telemetry.rs",
        "crates/clickhousectl/src/udf.rs",
        "crates/clickhousectl/src/update.rs",
        "crates/clickhousectl/tests/cloud/access.rs",
        "crates/clickhousectl/tests/cloud/activity.rs",
        "crates/clickhousectl/tests/cloud/api_keys.rs",
        "crates/clickhousectl/tests/cloud/auth.rs",
        "crates/clickhousectl/tests/cloud/backups.rs",
        "crates/clickhousectl/tests/cloud/clickpipes.rs",
        "crates/clickhousectl/tests/cloud/clickstack.rs",
        "crates/clickhousectl/tests/cloud/context.rs",
        "crates/clickhousectl/tests/cloud/client.rs",
        "crates/clickhousectl/tests/cloud/main.rs",
        "crates/clickhousectl/tests/cloud/organizations.rs",
        "crates/clickhousectl/tests/cloud/permissions.rs",
        "crates/clickhousectl/tests/cloud/postgres.rs",
        "crates/clickhousectl/tests/cloud/query.rs",
        "crates/clickhousectl/tests/cloud/query_api_endpoints.rs",
        "crates/clickhousectl/tests/cloud/saved_queries.rs",
        "crates/clickhousectl/tests/cloud/services.rs",
        "crates/clickhousectl/tests/cloud/shared.rs",
        "crates/clickhousectl/tests/cloud/support.rs",
        "crates/clickhousectl/tests/cloud/udfs.rs",
        "crates/clickhousectl/tests/debug_log_test.rs",
        "crates/clickhousectl/tests/feedback_test.rs",
        "crates/clickhousectl/tests/live_clickpipe_postgres_cdc_test.rs",
        "crates/clickhousectl/tests/live_service_query_bind_test.rs",
        "crates/clickhousectl/tests/local_clickhouse_rejects_postgres_test.rs",
        "crates/clickhousectl/tests/local_completions_test.rs",
        "crates/clickhousectl/tests/local_client_project_scope_errors_test.rs",
        "crates/clickhousectl/tests/local_client_selectors_test.rs",
        "crates/clickhousectl/tests/local_client_output_contract_test.rs",
        "crates/clickhousectl/tests/local_docker_diagnostics_test.rs",
        "crates/clickhousectl/tests/local_docker_status_test.rs",
        "crates/clickhousectl/tests/local_docker_pull_progress_test.rs",
        "crates/clickhousectl/tests/local_engine_lists_test.rs",
        "crates/clickhousectl/tests/local_init_json_test.rs",
        "crates/clickhousectl/tests/local_postgres_client_input_test.rs",
        "crates/clickhousectl/tests/local_postgres_native_test.rs",
        "crates/clickhousectl/tests/local_postgres_readiness_test.rs",
        "crates/clickhousectl/tests/local_postgres_start_validation_test.rs",
        "crates/clickhousectl/tests/local_readonly_no_project_state_test.rs",
        "crates/clickhousectl/tests/local_remove_default_test.rs",
        "crates/clickhousectl/tests/local_remove_global_guard_test.rs",
        "crates/clickhousectl/tests/local_server_managed_config_test.rs",
        "crates/clickhousectl/tests/local_server_metadata_test.rs",
        "crates/clickhousectl/tests/local_server_name_compatibility_test.rs",
        "crates/clickhousectl/tests/local_server_project_scope_errors_test.rs",
        "crates/clickhousectl/tests/local_server_readiness_test.rs",
        "crates/clickhousectl/tests/local_server_selection_test.rs",
        "crates/clickhousectl/tests/local_server_start_args_test.rs",
        "crates/clickhousectl/tests/local_server_state_machine_test.rs",
        "crates/clickhousectl/tests/local_server_stopped_test.rs",
        "crates/clickhousectl/tests/local_server_watchdog_pid_test.rs",
        "crates/clickhousectl/tests/local_structured_errors_test.rs",
        "crates/clickhousectl/tests/support/fake_clickhouse.rs",
        "crates/clickhousectl/tests/support/fake_clickhouse_program.rs",
        "crates/clickhousectl/tests/support/server_process.rs",
        "crates/clickhousectl/tests/local_udf_init_test.rs",
        "crates/clickhousectl/tests/local_udf_deploy_test.rs",
        "crates/clickhousectl/tests/local_udf_reload_test.rs",
        "crates/clickhousectl/tests/telemetry_test.rs",
        "crates/clickhousectl/tests/local_stdout_test.rs",
        "crates/clickhousectl/tests/skills_usage_test.rs",
        "crates/clickhousectl/tests/management_json_errors_test.rs",
        "scripts/check-release-versions.py",
        "scripts/tests/test_check_release_versions.py",
    }
)

CANDIDATE_SOURCE_PREFIX = "crates/clickhousectl/src/"
CANDIDATE_TEST_PREFIX = "crates/clickhousectl/tests/"
CLOUD_SOURCE_PREFIX = "crates/clickhousectl/src/cloud/"


def workflow_path_patterns() -> frozenset[str]:
    """Return the exact pull-request path filter represented by this mapping."""
    return INSTALL_EXACT_PATHS | frozenset(f"{prefix}**" for prefix in INSTALL_PREFIXES)


def classify_path(path: str) -> bool | None:
    """Return run/skip, or None for an unclassified installer candidate."""
    if path in INSTALL_EXACT_PATHS or path.startswith(INSTALL_PREFIXES):
        return True
    if path in NON_INSTALL_EXACT_PATHS or path.startswith(CLOUD_SOURCE_PREFIX):
        return False
    if (
        path.endswith(".rs") and path.startswith(CANDIDATE_SOURCE_PREFIX)
    ) or path.startswith(CANDIDATE_TEST_PREFIX):
        return None
    return False

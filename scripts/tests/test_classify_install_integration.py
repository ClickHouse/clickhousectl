import importlib.util
import json
import sys
import unittest
from pathlib import Path

SCRIPT = Path(__file__).resolve().parents[1] / "classify-install-integration.py"
SPEC = importlib.util.spec_from_file_location("classify_install_integration", SCRIPT)
classifier = importlib.util.module_from_spec(SPEC)
sys.modules[SPEC.name] = classifier
SPEC.loader.exec_module(classifier)


def pull_request_paths(workflow: Path) -> set[str]:
    """Read the simple pull_request.paths sequence without a YAML dependency."""
    in_pull_request = False
    in_paths = False
    paths = set()
    for line in workflow.read_text().splitlines():
        if line == "  pull_request:":
            in_pull_request = True
            continue
        if in_pull_request and line == "    paths:":
            in_paths = True
            continue
        if in_paths and line.startswith("      - "):
            paths.add(json.loads(line.removeprefix("      - ")))
            continue
        if in_paths and line.strip():
            break
        if in_pull_request and line and not line.startswith("    "):
            break
    return paths


class InstallIntegrationClassifierTests(unittest.TestCase):
    def test_positive_and_negative_paths(self):
        cases = {
            "crates/clickhousectl/src/version_manager/future.rs": True,
            "crates/clickhousectl/src/local/mod.rs": True,
            "crates/clickhousectl/src/http.rs": True,
            "crates/clickhousectl/src/backoff.rs": True,
            "crates/clickhousectl/tests/local_install_local_first_test.rs": True,
            "crates/clickhousectl/tests/local_install_binary_test.rs": True,
            "Cargo.lock": True,
            "scripts/classify-install-integration.py": True,
            "scripts/check-release-versions.py": False,
            "scripts/tests/test_check_release_versions.py": False,
            "crates/clickhousectl/src/local/postgres.rs": False,
            "crates/clickhousectl/src/local/docker.rs": False,
            "crates/clickhousectl/tests/local_client_selectors_test.rs": False,
            "crates/clickhousectl/tests/local_client_output_contract_test.rs": False,
            "crates/clickhousectl/tests/local_docker_pull_progress_test.rs": False,
            "crates/clickhousectl/tests/local_postgres_readiness_test.rs": False,
            "crates/clickhousectl/tests/local_server_metadata_test.rs": False,
            "crates/clickhousectl/src/cloud/services.rs": False,
            "crates/clickhousectl/src/cloud/permissions.rs": False,
            "README.md": False,
            "crates/clickhousectl/LICENSE": False,
            "crates/clickhouse-cloud-api/CHANGELOG.md": False,
            "crates/clickhouse-cloud-api/LICENSE": False,
        }
        for path, expected in cases.items():
            with self.subTest(path=path):
                self.assertEqual(classifier.classify_path(path), expected)

    def test_new_or_renamed_candidates_are_unknown(self):
        for path in (
            "crates/clickhousectl/src/new_shared.rs",
            "crates/clickhousectl/src/local/new_installer_helper.rs",
            "crates/clickhousectl/tests/new_install_subprocess_test.rs",
            "crates/clickhousectl/tests/snapshots/new_install.snap",
        ):
            with self.subTest(path=path):
                self.assertIsNone(classifier.classify_path(path))

    def test_current_cli_sources_and_subprocess_tests_are_classified(self):
        crate = classifier.REPO_ROOT / "crates" / "clickhousectl"
        candidates = [*sorted((crate / "src").rglob("*.rs"))]
        candidates.extend(
            path for path in sorted((crate / "tests").rglob("*")) if path.is_file()
        )
        unknown = [
            path.relative_to(classifier.REPO_ROOT).as_posix()
            for path in candidates
            if classifier.classify_path(
                path.relative_to(classifier.REPO_ROOT).as_posix()
            )
            is None
        ]
        self.assertEqual(unknown, [])

    def test_exact_path_mappings(self):
        self.assertEqual(
            classifier.INSTALL_EXACT_PATHS,
            frozenset(
                {
                    ".github/workflows/test-cli.yml",
                    ".github/workflows/test-install.yml",
                    "Cargo.lock",
                    "Cargo.toml",
                    "crates/clickhousectl/Cargo.toml",
                    "crates/clickhousectl/src/backoff.rs",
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
            ),
        )
        self.assertEqual(
            classifier.NON_INSTALL_EXACT_PATHS,
            frozenset(
                {
                    "crates/clickhouse-cloud-api/src/meta/operations.rs",
                    "crates/clickhouse-openapi-analyzer/src/permissions.rs",
                "crates/clickhouse-openapi-analyzer/src/responses.rs",
                "crates/clickhouse-openapi-analyzer/tests/fixtures/udf_contracts/before.json",
                "crates/clickhouse-cloud-api/tests/integration_udf_test.rs",
                "crates/clickhouse-cloud-api/tests/fixtures/udf_source.zip",
                    "crates/clickhouse-openapi-analyzer/tests/fixtures/operation_contracts/before.json",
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
                    "crates/clickhousectl/tests/cloud/claim.rs",
                    "crates/clickhousectl/tests/cloud/clickpipes.rs",
                    "crates/clickhousectl/tests/cloud/clickstack.rs",
                    "crates/clickhousectl/tests/cloud/context.rs",
                    "crates/clickhousectl/tests/cloud/client.rs",
                    "crates/clickhousectl/tests/cloud/init.rs",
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
            ),
        )

    def test_workflow_filter_exactly_matches_classifier(self):
        workflow = classifier.REPO_ROOT / ".github" / "workflows" / "test-install.yml"
        self.assertEqual(
            pull_request_paths(workflow), classifier.workflow_path_patterns()
        )

    def test_install_mapping_check_runs_in_install_and_broad_cli_ci(self):
        command = "python3 scripts/tests/test_classify_install_integration.py"
        for name in ("test-install.yml", "test-cli.yml"):
            workflow = classifier.REPO_ROOT / ".github" / "workflows" / name
            with self.subTest(workflow=name):
                self.assertIn(command, workflow.read_text())


if __name__ == "__main__":
    unittest.main()

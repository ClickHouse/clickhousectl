# Release signing and provenance

[All documentation](README.md) · [Development](development.md)

**Status:** the signed release gate is not currently in effect. macOS signing is on hold ([#1595](https://github.com/ClickHouse/clickhousectl/issues/1595)). `release.yml` currently publishes unsigned macOS archives built by `_build-binaries.yml` through the `assemble-release` job. The [macOS build provenance](#macos-build-provenance) and [Signed release gate](#signed-release-gate) sections describe the design that returns when signing is available.

This runbook covers the macOS build provenance verifier, the signed-release publication gate designed for `.github/workflows/release.yml`, and the handoff diagnostic workflow.

## macOS build provenance

`release.yml` calls `macos-build.yml` by its full merged commit SHA with no inputs or secrets. Build jobs hold no OIDC or AWS credentials; a separate job attests the raw binaries and their receipt.

Source and branch requirements:

- Source must be a pushed `vX.Y.Z` tag naming an exact reviewed PR merge into `main` or a single-level `release/*` branch, with the released tree equal to the approved PR head.
- Source branches require active organization rules blocking deletion and force-push and requiring fresh, last-push-separated approval.
- Approval must come from a human writer other than the PR author or linked commit contributors; missing linked identities are rejected.
- Patch history must be linear with every commit reviewed back to `main` (maximum 200 commits); use squash merges or single-commit rebases.
- `main` history is a trusted baseline, not retrospectively checked. Review permissions reflect current access, and linked Git identities do not prove authorship; audit organization-rule bypass access separately before enabling signing.

Caller permissions are `contents: read`, `pull-requests: read`, `actions: read`, `id-token: write`, and `attestations: write`. Verification needs source-repository PR/reviewer, artifact, and attestation read access; verify cross-repository `GITHUB_TOKEN` access rather than assuming it.

Handoff and verification rules:

- The handoff is a flat directory containing exactly two raw Mach-O binaries and one receipt.
- Download the exact workflow output IDs (`aarch64-artifact-id`, `x86-artifact-id`, `receipt-artifact-id`), not name patterns, to preserve failed-job reruns. Use the pinned download action or a REST stream (`gh run download` 2.105.0 assumes ZIP).
- The two binaries may come from different attempts, but the receipt must match the builder `receipt-run-attempt` output; do not assume the latest run attempt when the receipt job did not rerun.
- The verifier requires `gh >= 2.102.0` and one signed statement naming the receipt and both binaries. It verifies the pinned builder, the `release.yml` caller at the tag ref, the exact receipt ID and attempt, and each artifact metadata and bytes.

`check-release-source.py` runs in the producer and requires the `clickhousectl` tag-push context (rejecting a separate signing job context). Before requesting signing credentials, independently verify the originating release and workflow run through GitHub, then verify the artifacts with the approved builder helper:

```bash
python3 builder/scripts/release_artifacts.py verify \
  --directory "$UNSIGNED_DIRECTORY" --source-sha "$SOURCE_SHA" \
  --ref "$RELEASE_REF" --run-id "$RUN_ID" \
  --run-attempt "$RECEIPT_RUN_ATTEMPT" --receipt-artifact-id "$RECEIPT_ARTIFACT_ID" \
  --approved-builder-sha "$APPROVED_BUILDER_SHA"
```

Complete an authorized-tag build and receipt verification before enabling signing. Never bypass a failed check or publish unsigned as a fallback.

## Signed release gate

Standard releases use `_build-binaries.yml` for the Linux and Windows archives and smoke tests; only the pinned `macos-build.yml` produces macOS signing inputs.

1. For an approved tag push, use the `macos-build` job receipt artifact ID and release run ID to start the manual workflow in `ClickHouse/macos-signing`. Leave the public run waiting at the `signed-release-publish` environment. (A source PR merge or uploaded unsigned artifact never authorizes publication.)
2. After the private workflow accepts the Apple submission and both native checks pass, move the exact `macos-release.zip` artifact to an approved private S3 staging location and set `MACOS_RELEASE_BUNDLE_URL` as a temporary, GET-only presigned URL in the `signed-release-publish` environment.
3. Set `MACOS_RELEASE_SIGNER_SHA` and `MACOS_RELEASE_LEAF_SHA256` from the reviewed signer and certificate pins, never from the bundle.
4. Product Security verifies the independent signing audit, matches it to the private run, records the decision, and sets `MACOS_RELEASE_AUDITED_BUNDLE_SHA256` from the private job before approving the protected environment (requiring a reviewer distinct from the trigger actor with admin bypass disabled). Remove the short-lived URL and audited bundle digest after use.

Gate enforcement and publishing invariants:

- The gate verifies the bundle, tag, source SHA, release run, actual receipt attempt, signer, certificate, accepted notarization, and both native receipts.
- Signing evidence remains private. Public Actions artifacts and GitHub releases contain only verified archives and `SHA256SUMS`.
- Every publisher depends on the gate. S3 retries accept existing bytes only if identical. On a failed-job rerun, reuse the approved artifact IDs and hashes; a full rerun creates new build evidence, needs fresh approval, and must not overwrite a different existing S3 release.
- npm platform packages and PyPI wheels repackage the exact binaries from the approved macOS and Linux release archives, including both macOS architectures; neither package job rebuilds executables or packages the Windows archives.

## Handoff diagnostic

Run the **Handoff diagnostic** workflow on `main` with `valid` to verify the diagnostic round trip, then with `mismatched-attempt` to verify that a malformed request is rejected. Both scenarios pass only after an authenticated response for that run and attempt (timeout or verification failure fails the job). The repository variable `HANDOFF_REPLY_APP_ID` identifies the trusted reply App. This diagnostic is neither a required status check nor a signing result.

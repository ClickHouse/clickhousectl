---
name: release
description: Releases a new `clickhousectl` and `clickhouse-cloud-api` version: bumps versions in lockstep, tags, watches the release workflow (including builds.clickhouse.com uploads), and verifies downloads. Use when cutting, tagging, or publishing a release, bumping the version, or when `clickhousectl update`, `install.sh`, or `npm install` cannot download the latest version.
---

# Release

One `vX.Y.Z` tag drives `.github/workflows/release.yml`:

1. **Check release versions (`preflight`):** verifies the tag is `vX.Y.Z` and all manifests + `Cargo.lock` match `X.Y.Z`.
2. **Build (`build`, `_build-binaries.yml`):** builds all 6 archives (4 `.tar.gz` for `aarch64-apple-darwin`, `x86_64-apple-darwin`, `aarch64-unknown-linux-musl`, `x86_64-unknown-linux-musl` and 2 `.zip` for `aarch64-pc-windows-msvc`, `x86_64-pc-windows-msvc`), verifies compiled features (rejects `CLICKHOUSECTL_DEBUG_LOG`), and smoke-tests the Linux and Windows archives. Windows jobs (`windows-latest`, `windows-11-arm`) also fail if the `.exe` imports the Visual C++ redistributable (`scripts/check-pe-imports.sh`) and run `--version` from the extracted `.zip`. macOS binaries are not Developer ID signed or notarized.
3. **Assemble (`assemble-release`):** no protected environment or manual approval. Downloads the build archives, fails unless exactly those 6 exist and each holds only the binary and `LICENSE`, writes `SHA256SUMS`, and uploads one artifact `release-assets-<run-id>-<attempt>`. It also runs on `workflow_dispatch` from a branch; publishers do not.
4. **Publish from that exact assembled artifact (by artifact ID):**
   - **Upload to builds.clickhouse.com (`upload-builds`):** verifies `SHA256SUMS`, signs build provenance attestation, and runs `scripts/upload-release-assets.sh` via OIDC (`arn:aws:iam::542516086801:role/external-s3-upload`) to upload all 6 archives and `clickhousectl-vX.Y.Z-SHA256SUMS` to `s3://clickhouse-builds/clickhousectl/`.
   - **Create Release (`release`):** creates the GitHub release with all 6 archives and `SHA256SUMS` in one step (runs after S3 upload so a release is never visible without its archives).
   - **Publish latest.txt (`publish-latest`):** updates `s3://clickhouse-builds/clickhousectl/latest.txt` only forwards (re-running an older tag leaves a newer tag untouched) and verifies read-back through `builds.clickhouse.com`.
   - **Registries:** `publish-crates` (`release-publishing` env, token; skips `clickhouse-cloud-api` if already published), `publish-npm` (OIDC; repackages the exact assembled binaries into `clickhousectl-{darwin,linux}-{arm64,x64}` and skips already-published platform packages whose provenance and binary match), and `build-wheels` -> `publish-pypi` (`pypi` env, OIDC; repackages the exact assembled binaries into PEP 427 wheels). Neither npm nor PyPI packages the Windows archives.

`clickhousectl update` and `install.sh` read `latest.txt` from `builds.clickhouse.com` (falling back to GitHub `releases/latest` only if missing/invalid), download archives from `builds.clickhouse.com`, and verify them against the GitHub release's `SHA256SUMS`. Treat a failed `publish-latest` as a failed release.

macOS signing is on hold ([#1595](https://github.com/ClickHouse/clickhousectl/issues/1595)); `docs/release-signing.md` describes the signed release gate that will return. `macos-build.yml` and the signing scripts remain in the tree but `release.yml` does not use them.

## 1. Bump versions in lockstep

Set `X.Y.Z` in:

- `crates/clickhousectl/Cargo.toml`: `package.version` and `dependencies.clickhouse-cloud-api.version`
- `crates/clickhouse-cloud-api/Cargo.toml`: `package.version`
- `npm/package.json`: `version` and all four `optionalDependencies` (`clickhousectl-{darwin,linux}-{arm64,x64}`)

In `crates/clickhouse-cloud-api/CHANGELOG.md`, rename `## Unreleased` to `## X.Y.Z` and add a new empty `## Unreleased` above it. `pypi/pyproject.toml` reads `version` dynamically from `crates/clickhousectl/Cargo.toml`.

Run `cargo check` so `Cargo.lock` updates (release builds use `--locked`), then verify `python3 scripts/check-release-versions.py --tag vX.Y.Z`. Land the bump on `main` via a reviewed PR and tag that merge commit. If `preflight` fails on a tag, delete the tag, land the fix, and re-tag.

## 2. Tag and push

```bash
git tag vX.Y.Z <merge-commit> && git push origin vX.Y.Z
```

## 3. Watch the run

Find and watch the run:

```bash
gh run list -R ClickHouse/clickhousectl -w release.yml -L 1
gh run watch -R ClickHouse/clickhousectl <run-id>
```

No signing handoff or environment approval is needed. Every downstream job must go green. On a failed publish job, re-run failed jobs only. A full rerun rebuilds the archives with different bytes, and `scripts/upload-release-assets.sh` then fails against any archive already uploaded.

## 4. Troubleshooting uploads

- `scripts/upload-release-assets.sh` checks every existing S3 object byte-for-byte against the assembled local bytes and fails on any mismatch; missing objects upload with `--if-none-match '*'` and read-back verification. Never delete a published archive from S3 (the CDN caches for days).
- AWS `AccessDenied` or OIDC failure on `external-s3-upload`: the role lives in `ClickHouse/clickhouse-private` (`tests/ci/terraform/external_s3_upload.tf`); ask the user to raise it with CI owners, then re-run failed jobs.
- `publish-latest` verifies `builds.clickhouse.com/clickhousectl/latest.txt` with a cache-busting query string and rejects non-`vX.Y.Z` tags; re-run it alone once fixed. Do not rely on the legacy `NightlyUpload` workflow in `ClickHouse/ClickHouse`.

## 5. Verify

```bash
for t in aarch64-apple-darwin x86_64-apple-darwin aarch64-unknown-linux-musl x86_64-unknown-linux-musl; do
  curl -fsSI "https://builds.clickhouse.com/clickhousectl/clickhousectl-$t-vX.Y.Z.tar.gz" >/dev/null && echo "ok $t" || echo "MISSING $t"
done
for t in aarch64-pc-windows-msvc x86_64-pc-windows-msvc; do
  curl -fsSI "https://builds.clickhouse.com/clickhousectl/clickhousectl-$t-vX.Y.Z.zip" >/dev/null && echo "ok $t" || echo "MISSING $t"
done
curl -fsS "https://builds.clickhouse.com/clickhousectl/latest.txt?t=$(date +%s)"   # must print vX.Y.Z
(cd "$(mktemp -d)" && gh release download vX.Y.Z -R ClickHouse/clickhousectl && sha256sum -c SHA256SUMS && gh attestation verify clickhousectl-x86_64-unknown-linux-musl-vX.Y.Z.tar.gz -R ClickHouse/clickhousectl)
```

Confirm `clickhousectl update` from an older install finds `vX.Y.Z`, and that crates.io, npm, and PyPI show `X.Y.Z`.

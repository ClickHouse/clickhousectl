---
name: release
description: Releases a new `clickhousectl` and `clickhouse-cloud-api` version: bumps versions in lockstep, tags, handles the signed macOS release gate, watches the release workflow (including builds.clickhouse.com uploads), and verifies downloads. Use when cutting, tagging, or publishing a release, bumping the version, or when `clickhousectl update`, `install.sh`, or `npm install` cannot download the latest version.
---

# Release

One `vX.Y.Z` tag drives `.github/workflows/release.yml`:

1. **Check release versions (`preflight`):** verifies the tag is `vX.Y.Z` and all manifests + `Cargo.lock` match `X.Y.Z`.
2. **Build in parallel:**
   - `macos-build`: calls SHA-pinned `.github/workflows/macos-build.yml`, verifies the tagged commit is a reviewed PR merge into `main` or `release/*` (`check-release-source.py`), builds and attests raw arm64/x86_64 Mach-O binaries plus a build receipt.
   - `build` (`_build-binaries.yml`, `skip_macos: true`): builds and smoke-tests the Linux musl `.tar.gz` and Windows MSVC `.zip` archives. Windows jobs (`windows-latest`, `windows-11-arm`) also fail if the `.exe` imports the Visual C++ redistributable (`scripts/check-pe-imports.sh`) and run `--version` from the extracted `.zip`.
3. **Signed macOS handoff + gate (`signed-release`):** manual workflow in `ClickHouse/macos-signing` signs/notarizes the macOS binaries, then the protected `signed-release-publish` environment approves `signed-release` (runbook and env vars in `docs/release-signing.md` under "macOS build provenance" and "Signed release gate"). `signed-release` verifies the notarized bundle against the receipt and pins, rejects any binary containing `CLICKHOUSECTL_DEBUG_LOG`, packages the macOS `.tar.gz` archives, verifies all 6 archives (4 `.tar.gz`, 2 `.zip`), writes `SHA256SUMS`, and uploads `authorized-release-<run-id>-<attempt>`.
4. **Publish from that exact gate artifact:**
   - **Upload to builds.clickhouse.com (`upload-builds`):** verifies `SHA256SUMS`, signs build provenance attestation, and runs `scripts/upload-release-assets.sh` via OIDC (`arn:aws:iam::542516086801:role/external-s3-upload`) to upload all 6 archives and `clickhousectl-vX.Y.Z-SHA256SUMS` to `s3://clickhouse-builds/clickhousectl/`.
   - **Create Release (`release`):** creates the GitHub release with all 6 archives and `SHA256SUMS` in one step (runs after S3 upload so a release is never visible without its archives).
   - **Publish latest.txt (`publish-latest`):** updates `s3://clickhouse-builds/clickhousectl/latest.txt` only forwards (re-running an older tag leaves a newer tag untouched) and verifies read-back through `builds.clickhouse.com`.
   - **Registries:** `publish-crates` (`release-publishing` env, token; skips `clickhouse-cloud-api` if already published), `publish-npm` (OIDC; repackages exact gate binaries into `clickhousectl-{darwin,linux}-{arm64,x64}` and skips already-published platform packages whose provenance and binary match), and `build-wheels` -> `publish-pypi` (`pypi` env, OIDC; repackages exact gate binaries into PEP 427 wheels). Neither npm nor PyPI packages the Windows archives.

`clickhousectl update` and `install.sh` read `latest.txt` from `builds.clickhouse.com` (falling back to GitHub `releases/latest` only if missing/invalid), download archives from `builds.clickhouse.com`, and verify them against the GitHub release's `SHA256SUMS`. Treat a failed `publish-latest` as a failed release.

## 1. Bump versions in lockstep

Set `X.Y.Z` in:

- `crates/clickhousectl/Cargo.toml`: `package.version` and `dependencies.clickhouse-cloud-api.version`
- `crates/clickhouse-cloud-api/Cargo.toml`: `package.version`
- `npm/package.json`: `version` and all four `optionalDependencies` (`clickhousectl-{darwin,linux}-{arm64,x64}`)

In `crates/clickhouse-cloud-api/CHANGELOG.md`, rename `## Unreleased` to `## X.Y.Z` and add a new empty `## Unreleased` above it. `pypi/pyproject.toml` reads `version` dynamically from `crates/clickhousectl/Cargo.toml`.

Run `cargo check` so `Cargo.lock` updates (release builds use `--locked`), then verify `python3 scripts/check-release-versions.py --tag vX.Y.Z`. Land the bump on `main` via a reviewed PR (`macos-build.yml` requires the tag to point at a reviewed PR merge commit). If `preflight` fails on a tag, delete the tag, land the fix, and re-tag.

## 2. Tag and push

```bash
git tag vX.Y.Z <merge-commit> && git push origin vX.Y.Z
```

## 3. Complete macOS signing and watch the run

Find and watch the run:

```bash
gh run list -R ClickHouse/clickhousectl -w release.yml -L 1
gh run watch -R ClickHouse/clickhousectl <run-id>
```

Once `macos-build` finishes, complete the `ClickHouse/macos-signing` handoff and `signed-release-publish` approval per `docs/release-signing.md`. Every downstream job must go green. On a failed publish job, re-run failed jobs (do not trigger a full rerun unless re-signing from scratch).

## 4. Troubleshooting uploads

- `scripts/upload-release-assets.sh` checks every existing S3 object byte-for-byte against the authorized local bytes and fails on any mismatch; missing objects upload with `--if-none-match '*'` and read-back verification. Never delete a published archive from S3 (the CDN caches for days).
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

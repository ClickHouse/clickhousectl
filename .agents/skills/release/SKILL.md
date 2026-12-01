---
name: release
description: Releases a new `clickhousectl` and `clickhouse-cloud-api` version — bumps versions in lockstep, tags, watches the release workflow (which also uploads the binaries to builds.clickhouse.com), then verifies the downloads. Use when cutting, tagging, or publishing a release, bumping the version, or when `clickhousectl update`, `install.sh` or `npm install` cannot download the latest version.
---

# Release

One tag publishes everything. `.github/workflows/release.yml` runs on a `v*` tag push: **Check release versions**
→ build → smoke tests →
**Upload to builds.clickhouse.com** (also writes `SHA256SUMS` and the provenance attestation) → **Create Release**
(the GitHub release with its `.tar.gz` assets and `SHA256SUMS`) → **Publish latest.txt**, plus crates.io, npm,
PyPI, and Homebrew tap (`ClickHouse/homebrew-tap`) in separate jobs. crates.io uses a token; Homebrew tap uses
`HOMEBREW_TAP_DEPLOY_KEY` over SSH; npm, PyPI and the S3 upload use OIDC.

The binaries are served from builds.clickhouse.com, not from GitHub. `clickhousectl update` and `install.sh` read
the latest tag from `https://builds.clickhouse.com/clickhousectl/latest.txt`, then download
`clickhousectl-<target>-vX.Y.Z.tar.gz` from the same directory. The npm and PyPI publish jobs repackage those exact
verified archives into platform-specific npm packages (`clickhousectl-{darwin,linux}-{arm64,x64}`) and PEP 427
wheels, so neither runs a download script on install. **Publish to Homebrew tap** renders `Casks/clickhousectl.rb`
from `homebrew/clickhousectl.rb.tmpl` and the authorized `SHA256SUMS`, verifies every builds.clickhouse.com URL
serves those exact bytes, and pushes the updated cask to `ClickHouse/homebrew-tap`. The upload runs before
**Create Release** so a new release is never visible without its archives, and **Publish latest.txt** runs last so
`latest.txt` never names a version without them.

`update` and `install.sh` refuse an archive that the GitHub release's `SHA256SUMS` does not vouch for; a release
without `SHA256SUMS` therefore cannot be installed by the script or `update`. The npm and PyPI packaging jobs also
verify `SHA256SUMS` before extracting binaries from `release-assets`.

`latest.txt` only moves forwards: re-running an older tag leaves a newer value alone. The job fails unless
builds.clickhouse.com serves the expected tag afterwards. Clients fall back to GitHub's
`releases/latest` redirect (not the rate-limited REST API) only when `latest.txt` is missing or invalid, so a
stale `latest.txt` would hold every user back. Treat a failed **Publish latest.txt** as a failed release.

## 1. Bump versions in lockstep

Set the same `X.Y.Z` in all of:

- `crates/clickhousectl/Cargo.toml` — `version` and the `clickhouse-cloud-api` dependency `version`
- `crates/clickhouse-cloud-api/Cargo.toml` — `version`
- `npm/package.json` — `version` and its four `optionalDependencies` (`clickhousectl-darwin-arm64`, `clickhousectl-darwin-x64`, `clickhousectl-linux-arm64`, `clickhousectl-linux-x64`)

In `crates/clickhouse-cloud-api/CHANGELOG.md`, rename `## Unreleased` to `## X.Y.Z` and start a new empty
`## Unreleased` above it.

`pypi/pyproject.toml` takes its version from `crates/clickhousectl/Cargo.toml` (`dynamic = ["version"]`).
Run `cargo check` so `Cargo.lock` picks up the new versions: release builds use `--locked`. Then
`python3 scripts/check-release-versions.py --tag vX.Y.Z` must pass. Land the bump on `main` through a PR like any
other change; the same check (without the tag) runs on pull requests.

The release workflow does not rewrite any version. Its first job, **Check release versions**, runs that script
against the pushed tag and fails unless the tag is `vX.Y.Z` and every file above and `Cargo.lock` says `X.Y.Z`.
Nothing is built or published until it passes. If it fails, delete the tag, land the missing bump and tag again.

## 2. Tag and push

Tag the merge commit on `main`, not a branch head:

```bash
git tag vX.Y.Z <merge-commit> && git push origin vX.Y.Z
```

## 3. Watch the release workflow

`gh run watch -R ClickHouse/clickhousectl <run-id>` (find it with `gh run list -R ClickHouse/clickhousectl -w release.yml -L 1`).
Every job must be green. Re-run a failed publish job alone; the crates.io job skips `clickhouse-cloud-api` if that
version is already published.

## 4. If an upload fails

**Upload to builds.clickhouse.com** assumes `arn:aws:iam::542516086801:role/external-s3-upload` through GitHub
OIDC and copies the four `.tar.gz` archives (`aarch64`/`x86_64` × `apple-darwin`/`unknown-linux-musl`) to
`s3://clickhouse-builds/clickhousectl/`. It never overwrites an archive already in the bucket, because
builds.clickhouse.com caches them for days; it downloads that published copy instead, so `SHA256SUMS`, the
attestation and the GitHub release assets always describe the bytes builds.clickhouse.com serves. A re-run is
therefore safe, but never delete an archive from the bucket to "republish" it.

- An AWS `AccessDenied` or OIDC error means the role or its trust policy changed. The role is managed in
  ClickHouse/clickhouse-private `tests/ci/terraform/external_s3_upload.tf`; ask the user to raise it with the CI
  owners there.
- Re-run the failed job once fixed; **Create Release** and the publish jobs then continue.
- **Publish latest.txt** uses the same role to overwrite `s3://clickhouse-builds/clickhousectl/latest.txt`, then
  reads it back through builds.clickhouse.com with a unique query string, because the CDN caches every path for
  days. It also fails on any tag that isn't `vX.Y.Z`. Re-run it alone once fixed.
- The `NightlyUpload` workflow in ClickHouse/ClickHouse is the old pull-based copy of the latest GitHub release.
  Don't rely on it.

## 5. Verify

```bash
for t in aarch64-apple-darwin x86_64-apple-darwin aarch64-unknown-linux-musl x86_64-unknown-linux-musl; do
  curl -fsSI "https://builds.clickhouse.com/clickhousectl/clickhousectl-$t-vX.Y.Z.tar.gz" >/dev/null && echo "ok $t" || echo "MISSING $t"
done
curl -fsS "https://builds.clickhouse.com/clickhousectl/latest.txt?t=$(date +%s)"   # must print vX.Y.Z
cd "$(mktemp -d)" && gh release download vX.Y.Z -R ClickHouse/clickhousectl && sha256sum -c SHA256SUMS
gh attestation verify clickhousectl-x86_64-unknown-linux-musl-vX.Y.Z.tar.gz -R ClickHouse/clickhousectl
```

Then `clickhousectl update` from an older install should report and install `vX.Y.Z`. Check that crates.io, npm,
PyPI, and `ClickHouse/homebrew-tap` (`Casks/clickhousectl.rb`) show the new version.

## Checklist

```
- [ ] Versions bumped in lockstep (`check-release-versions.py --tag vX.Y.Z` passes) and merged to main
- [ ] Tag pushed on the merge commit
- [ ] release.yml fully green
- [ ] All four builds.clickhouse.com archives return 200
- [ ] builds.clickhouse.com/clickhousectl/latest.txt serves vX.Y.Z
- [ ] The GitHub release has SHA256SUMS, it matches the archives, and `gh attestation verify` passes
- [ ] `ClickHouse/homebrew-tap` `Casks/clickhousectl.rb` updated to `X.Y.Z` with matching SHA-256 digests
- [ ] `clickhousectl update` reaches the new version
```

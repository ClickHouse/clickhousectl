# Release verification

[All documentation](../README.md)

Every release publishes a `SHA256SUMS` file and a GitHub build provenance attestation for its six archives: a `.tar.gz` for each macOS and Linux target and a `.zip` for each Windows target. Archives are served from `builds.clickhouse.com`; `SHA256SUMS` is read from the GitHub release, so the server that delivers an archive cannot also vouch for it.

## What each install path checks

| Path | Check | On failure |
| --- | --- | --- |
| Install script (`curl -fsSL https://clickhouse.com/cli \| sh`) | Checks the archive against the GitHub release `SHA256SUMS` with `sha256sum` or `shasum -a 256` | Exits 1 and installs nothing, including when `SHA256SUMS` or both tools are missing |
| `clickhousectl update` | Checks the archive against the GitHub release `SHA256SUMS` before extracting, and probes the extracted binary with `--version` before swapping | Exits 1 and leaves the installed binary unchanged; `--json` reports `verification_failed` for a missing entry or digest mismatch, and a download/transport error if `SHA256SUMS` itself cannot be fetched |
| npm, pnpm, Bun | No separate download: the verified binary is inside the platform package (`clickhousectl-<os>-<arch>`, using `x64`/`arm64`), published with npm provenance (verify with `npm audit signatures`) | Handled by the package manager |
| pip, uv, pipx | No separate download: the verified binary is inside the platform wheel on PyPI, published via Trusted Publishing with PEP 740 PyPI attestations | Handled by the package manager |
| `cargo install` | Builds from crates.io source, checked against the Cargo index checksum | Handled by Cargo |
| `cargo-binstall` | None: downloads the archive from `builds.clickhouse.com` without verifying a checksum | Not applicable (no check) |

Releases before `v0.6.0` have no `SHA256SUMS`, so `update` and the install script refuse to install them.

## Verify a release manually

Download an archive and the release `SHA256SUMS`, then check the digest:

```bash
VERSION=vX.Y.Z
TARGET=aarch64-apple-darwin   # or x86_64-apple-darwin, aarch64-unknown-linux-musl, x86_64-unknown-linux-musl
curl -fsSLO "https://builds.clickhouse.com/clickhousectl/clickhousectl-${TARGET}-${VERSION}.tar.gz"
curl -fsSLO "https://github.com/ClickHouse/clickhousectl/releases/download/${VERSION}/SHA256SUMS"
sha256sum -c --ignore-missing SHA256SUMS   # macOS: shasum -a 256 -c --ignore-missing SHA256SUMS
```

On Windows, the archive is a `.zip` for `x86_64-pc-windows-msvc` or `aarch64-pc-windows-msvc`. In PowerShell, compare its digest with the `SHA256SUMS` line of the same name:

```powershell
$Version = "vX.Y.Z"
$Archive = "clickhousectl-x86_64-pc-windows-msvc-$Version.zip"   # or aarch64-pc-windows-msvc
Invoke-WebRequest "https://builds.clickhouse.com/clickhousectl/$Archive" -OutFile $Archive -UseBasicParsing
Invoke-WebRequest "https://github.com/ClickHouse/clickhousectl/releases/download/$Version/SHA256SUMS" -OutFile SHA256SUMS -UseBasicParsing
$Expected = (Select-String -Path SHA256SUMS -SimpleMatch "  $Archive").Line.Split(" ")[0]
if ((Get-FileHash $Archive -Algorithm SHA256).Hash -eq $Expected) { "OK" } else { throw "digest mismatch for $Archive" }
```

Verify that GitHub built the archive from this repository release workflow with the [GitHub CLI](https://cli.github.com/):

```bash
gh attestation verify "clickhousectl-${TARGET}-${VERSION}.tar.gz" -R ClickHouse/clickhousectl
```

For a Windows archive, pass the `.zip` name. The command exits 0 only when GitHub holds a provenance attestation for that exact digest signed for a workflow run in `ClickHouse/clickhousectl`. On macOS, you can also verify Developer ID signing and notarization on the extracted binary with `codesign --verify --strict ./clickhousectl` and `spctl --assess --type execute ./clickhousectl`.

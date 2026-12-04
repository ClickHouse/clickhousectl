#!/usr/bin/env python3
"""Repackage verified clickhousectl release archives into npm platform packages.

Each platform package embeds the exact untouched `clickhousectl` binary bytes
(with 0755 permissions) and `LICENSE` from the corresponding `.tar.gz` archive,
preserving Apple code signatures and notarization on macOS and the smoke-tested
static musl binaries on Linux.

Also supports `--check-published` to verify an already-published npm platform
package's SLSA provenance, tarball integrity, and binary digest before skipping
re-publication on workflow retries.
"""

import argparse
import base64
import binascii
from collections.abc import Callable
import hashlib
import io
import json
import os
from pathlib import Path
import re
import shutil
import stat
import sys
import tarfile
import urllib.error
import urllib.parse
import urllib.request

REPO_ROOT = Path(__file__).resolve().parent.parent
TAG_RE = re.compile(r"\Av([0-9]+\.[0-9]+\.[0-9]+)\Z")
CHECKSUM_LINE_RE = re.compile(r"\A([0-9a-f]{64}) [ *]([^/\r\n]+)\Z")
COMMIT_SHA_RE = re.compile(r"\A[0-9a-f]{40}\Z")
MAX_BINARY = 512 * 1024 * 1024
MAX_TEXT = 1024 * 1024
MAX_TARBALL = MAX_BINARY + 4 * MAX_TEXT
HTTP_TIMEOUT_SECONDS = 30
EXIT_NOT_PUBLISHED = 2

NPM_REGISTRY = "https://registry.npmjs.org"
EXPECTED_REPOSITORY = "ClickHouse/clickhousectl"
EXPECTED_REPOSITORY_ID = "1150809931"
EXPECTED_OWNER_ID = "54801242"
EXPECTED_WORKFLOW_PATH = ".github/workflows/release.yml"
SLSA_PROVENANCE_PREDICATE_TYPE = "https://slsa.dev/provenance/v1"
GITHUB_ACTIONS_BUILD_TYPE = "https://slsa-framework.github.io/github-actions-buildtypes/workflow/v1"
IN_TOTO_STATEMENT_TYPES = frozenset(
    {
        "https://in-toto.io/Statement/v1",
        "https://in-toto.io/Statement/v0.1",
    }
)
DSSE_IN_TOTO_PAYLOAD_TYPE = "application/vnd.in-toto+json"

# Map each release archive target to its unscoped npm platform package and
# package.json os/cpu filters. Linux binaries are statically linked musl
# executables, so no libc split is needed.
TARGETS = (
    ("aarch64-apple-darwin", "clickhousectl-darwin-arm64", "darwin", "arm64"),
    ("x86_64-apple-darwin", "clickhousectl-darwin-x64", "darwin", "x64"),
    ("aarch64-unknown-linux-musl", "clickhousectl-linux-arm64", "linux", "arm64"),
    ("x86_64-unknown-linux-musl", "clickhousectl-linux-x64", "linux", "x64"),
)

# Windows release archives may appear alongside the Unix tarballs in SHA256SUMS;
# npm currently repackages only the Unix targets, while rejecting any other entry.
OPTIONAL_WINDOWS_TARGETS = (
    "aarch64-pc-windows-msvc",
    "x86_64-pc-windows-msvc",
)


class PackageError(Exception):
    pass


def _require(condition: bool, reason: str) -> None:
    if not condition:
        raise PackageError(reason)


def _read_regular_file(path: Path, limit: int) -> bytes:
    try:
        fd = os.open(path, os.O_RDONLY | os.O_NOFOLLOW)
    except OSError as exc:
        raise PackageError(f"cannot open {path.name}: {exc}") from exc
    with os.fdopen(fd, "rb") as stream:
        info = os.fstat(stream.fileno())
        _require(
            stat.S_ISREG(info.st_mode) and 0 < info.st_size <= limit,
            f"invalid regular file: {path.name}",
        )
        data = stream.read(limit + 1)
        _require(len(data) == info.st_size, f"file size changed while reading: {path.name}")
        return data


def read_npm_metadata(root: Path, version: str) -> dict:
    """Validate npm/package.json and return metadata shared with platform packages."""
    raw = _read_regular_file(root / "npm/package.json", MAX_TEXT).decode("utf-8")
    try:
        pkg = json.loads(raw)
    except json.JSONDecodeError as exc:
        raise PackageError(f"invalid npm/package.json: {exc}") from exc
    _require(isinstance(pkg, dict), "npm/package.json must be a JSON object")

    name = pkg.get("name")
    _require(name == "clickhousectl", f"unexpected package name in npm/package.json: {name!r}")

    pkg_version = pkg.get("version")
    _require(
        pkg_version == version,
        f"npm/package.json version {pkg_version!r} does not match tag version {version!r}",
    )

    scripts = pkg.get("scripts", {})
    _require(
        isinstance(scripts, dict) and "postinstall" not in scripts,
        "npm/package.json must not define a postinstall script",
    )

    optional_deps = pkg.get("optionalDependencies")
    _require(
        isinstance(optional_deps, dict),
        "npm/package.json is missing optionalDependencies",
    )
    expected_pkgs = {pkg_name for _, pkg_name, _, _ in TARGETS}
    _require(
        set(optional_deps) == expected_pkgs,
        f"npm/package.json optionalDependencies mismatch: got {sorted(optional_deps)}, expected {sorted(expected_pkgs)}",
    )
    for pkg_name in sorted(expected_pkgs):
        dep_version = optional_deps[pkg_name]
        _require(
            dep_version == version,
            f"npm/package.json optionalDependencies.{pkg_name} is {dep_version!r}, expected {version!r}",
        )

    description = pkg.get("description")
    homepage = pkg.get("homepage")
    license_name = pkg.get("license")
    repository = pkg.get("repository")
    for field_name, value in (
        ("description", description),
        ("homepage", homepage),
        ("license", license_name),
    ):
        _require(
            isinstance(value, str) and bool(value.strip()),
            f"missing or invalid {field_name} in npm/package.json",
        )
    _require(
        isinstance(repository, dict)
        and isinstance(repository.get("type"), str)
        and bool(repository["type"].strip())
        and isinstance(repository.get("url"), str)
        and bool(repository["url"].strip()),
        "missing or invalid repository in npm/package.json",
    )

    return {
        "description": description.strip(),
        "homepage": homepage.strip(),
        "license": license_name.strip(),
        "repository": {
            "type": repository["type"].strip(),
            "url": repository["url"].strip(),
        },
    }


def read_checksums(assets_dir: Path, tag: str) -> dict[str, str]:
    """Parse and validate SHA256SUMS for the four expected Unix archives (plus optional Windows zips)."""
    raw = _read_regular_file(assets_dir / "SHA256SUMS", MAX_TEXT).decode("ascii")
    checksums: dict[str, str] = {}
    for line in raw.splitlines():
        match = CHECKSUM_LINE_RE.match(line)
        _require(match is not None, f"invalid SHA256SUMS line: {line!r}")
        digest, filename = match.group(1), match.group(2)
        _require(filename not in checksums, f"duplicate SHA256SUMS entry: {filename}")
        checksums[filename] = digest

    required = {f"clickhousectl-{target}-{tag}.tar.gz" for target, _, _, _ in TARGETS}
    allowed_extra = {
        f"clickhousectl-{target}-{tag}.zip" for target in OPTIONAL_WINDOWS_TARGETS
    }
    present = set(checksums)
    missing = required - present
    unexpected = present - (required | allowed_extra)
    _require(
        not missing and not unexpected,
        f"SHA256SUMS archive set mismatch: got {sorted(checksums)}, "
        f"missing {sorted(missing)}, unexpected {sorted(unexpected)}",
    )
    return checksums


def extract_archive(archive_path: Path, expected_sha256: str, root_dir: str) -> tuple[bytes, bytes]:
    """Verify an archive digest and return the exact (binary, LICENSE) bytes."""
    raw = _read_regular_file(archive_path, MAX_BINARY)
    actual_sha256 = hashlib.sha256(raw).hexdigest()
    _require(
        actual_sha256 == expected_sha256,
        f"checksum mismatch for {archive_path.name}: expected {expected_sha256}, got {actual_sha256}",
    )

    binary_bytes: bytes | None = None
    license_bytes: bytes | None = None
    seen: set[str] = set()
    try:
        with tarfile.open(fileobj=io.BytesIO(raw), mode="r:gz") as archive:
            for member in archive:
                name = member.name.rstrip("/") if member.isdir() else member.name
                _require(name not in seen, f"duplicate archive member: {name}")
                seen.add(name)
                if name == root_dir:
                    _require(member.isdir(), f"expected directory root in archive: {name}")
                elif name == f"{root_dir}/clickhousectl":
                    _require(
                        member.isfile() and 0 < member.size <= MAX_BINARY,
                        f"invalid binary member in {archive_path.name}",
                    )
                    stream = archive.extractfile(member)
                    _require(stream is not None, f"unreadable binary in {archive_path.name}")
                    binary_bytes = stream.read()
                    _require(
                        len(binary_bytes) == member.size,
                        f"truncated binary in {archive_path.name}",
                    )
                elif name == f"{root_dir}/LICENSE":
                    _require(
                        member.isfile() and 0 < member.size <= MAX_TEXT,
                        f"invalid LICENSE member in {archive_path.name}",
                    )
                    stream = archive.extractfile(member)
                    _require(stream is not None, f"unreadable LICENSE in {archive_path.name}")
                    license_bytes = stream.read()
                    _require(
                        len(license_bytes) == member.size,
                        f"truncated LICENSE in {archive_path.name}",
                    )
                else:
                    raise PackageError(f"unexpected archive member in {archive_path.name}: {name}")
    except tarfile.TarError as exc:
        raise PackageError(f"invalid tar.gz archive {archive_path.name}: {exc}") from exc

    _require(binary_bytes is not None, f"missing clickhousectl binary in {archive_path.name}")
    _require(license_bytes is not None, f"missing LICENSE in {archive_path.name}")
    return binary_bytes, license_bytes


def _platform_package_json(
    meta: dict, pkg_name: str, version: str, os_name: str, cpu_name: str
) -> bytes:
    payload = {
        "name": pkg_name,
        "version": version,
        "description": f"{meta['description']} ({os_name} {cpu_name} binary)",
        "homepage": meta["homepage"],
        "repository": meta["repository"],
        "license": meta["license"],
        "os": [os_name],
        "cpu": [cpu_name],
        "files": [
            "bin/clickhousectl",
            "LICENSE",
            "README.md",
        ],
        "preferUnplugged": True,
    }
    return (json.dumps(payload, indent=2) + "\n").encode("utf-8")


def _platform_readme(pkg_name: str, os_name: str, cpu_name: str) -> bytes:
    return (
        f"# {pkg_name}\n\n"
        f"Platform-specific `clickhousectl` binary for `{os_name}` (`{cpu_name}`).\n\n"
        "This is an internal optional dependency of "
        "[`clickhousectl`](https://www.npmjs.com/package/clickhousectl). "
        "Install `clickhousectl` instead:\n\n"
        "```bash\n"
        "npm install -g clickhousectl\n"
        "```\n"
    ).encode("utf-8")


def _write_file(path: Path, data: bytes, mode: int) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(data)
    os.chmod(path, mode)


def verify_platform_package(
    pkg_dir: Path,
    pkg_name: str,
    version: str,
    os_name: str,
    cpu_name: str,
    expected_binary_sha256: str,
) -> None:
    """Re-open a staged platform package and verify binary fidelity, mode, and metadata."""
    bin_path = pkg_dir / "bin" / "clickhousectl"
    bin_bytes = _read_regular_file(bin_path, MAX_BINARY)
    bin_mode = stat.S_IMODE(os.lstat(bin_path).st_mode)
    _require(bin_mode == 0o755, f"binary in {pkg_name} has mode {oct(bin_mode)}, expected 0o755")
    actual_sha256 = hashlib.sha256(bin_bytes).hexdigest()
    _require(
        actual_sha256 == expected_binary_sha256,
        f"binary digest mismatch in {pkg_name}: expected {expected_binary_sha256}, got {actual_sha256}",
    )

    _read_regular_file(pkg_dir / "LICENSE", MAX_TEXT)
    _read_regular_file(pkg_dir / "README.md", MAX_TEXT)

    manifest = json.loads(_read_regular_file(pkg_dir / "package.json", MAX_TEXT).decode("utf-8"))
    _require(manifest.get("name") == pkg_name, f"unexpected name in {pkg_name}/package.json")
    _require(manifest.get("version") == version, f"unexpected version in {pkg_name}/package.json")
    _require(manifest.get("os") == [os_name], f"unexpected os in {pkg_name}/package.json")
    _require(manifest.get("cpu") == [cpu_name], f"unexpected cpu in {pkg_name}/package.json")
    _require(
        manifest.get("preferUnplugged") is True,
        f"preferUnplugged must be true in {pkg_name}/package.json",
    )
    _require(
        "bin/clickhousectl" in manifest.get("files", []),
        f"bin/clickhousectl missing from files in {pkg_name}/package.json",
    )


def build_npm_packages(
    assets_dir: Path, tag: str, out_dir: Path, root: Path = REPO_ROOT
) -> list[Path]:
    """Repackage all four verified release archives into npm platform package directories."""
    match = TAG_RE.match(tag)
    _require(match is not None, f"release tag {tag!r} must be vX.Y.Z")
    version = match.group(1)

    meta = read_npm_metadata(root, version)
    checksums = read_checksums(assets_dir, tag)
    out_dir.mkdir(parents=True, exist_ok=True)

    written: list[Path] = []
    for target, pkg_name, os_name, cpu_name in TARGETS:
        root_dir = f"clickhousectl-{target}-{tag}"
        archive_name = f"{root_dir}.tar.gz"
        binary_bytes, license_bytes = extract_archive(
            assets_dir / archive_name, checksums[archive_name], root_dir
        )
        binary_sha256 = hashlib.sha256(binary_bytes).hexdigest()

        pkg_dir = out_dir / pkg_name
        if pkg_dir.exists():
            shutil.rmtree(pkg_dir)
        pkg_dir.mkdir(parents=True, exist_ok=True)

        _write_file(pkg_dir / "bin" / "clickhousectl", binary_bytes, 0o755)
        _write_file(pkg_dir / "LICENSE", license_bytes, 0o644)
        _write_file(pkg_dir / "README.md", _platform_readme(pkg_name, os_name, cpu_name), 0o644)
        _write_file(
            pkg_dir / "package.json",
            _platform_package_json(meta, pkg_name, version, os_name, cpu_name),
            0o644,
        )

        verify_platform_package(pkg_dir, pkg_name, version, os_name, cpu_name, binary_sha256)
        written.append(pkg_dir)
    return written


class _SameOriginHttpsRedirectHandler(urllib.request.HTTPRedirectHandler):
    def __init__(self, expected_netloc: str) -> None:
        super().__init__()
        self._expected_netloc = expected_netloc

    def redirect_request(self, req, fp, code, msg, headers, newurl):
        resolved = urllib.parse.urljoin(req.full_url, newurl)
        parsed = urllib.parse.urlparse(resolved)
        _require(
            parsed.scheme == "https" and parsed.netloc == self._expected_netloc,
            f"refusing cross-origin or non-HTTPS redirect to {resolved!r}",
        )
        return super().redirect_request(req, fp, code, msg, headers, resolved)


def _fetch_registry(url: str, max_bytes: int, expected_netloc: str) -> tuple[int, bytes]:
    parsed = urllib.parse.urlparse(url)
    _require(
        parsed.scheme == "https" and parsed.netloc == expected_netloc,
        f"unexpected registry URL: {url!r}",
    )
    opener = urllib.request.build_opener(_SameOriginHttpsRedirectHandler(expected_netloc))
    req = urllib.request.Request(
        url,
        headers={
            "Accept": "application/json, application/octet-stream",
            "User-Agent": "clickhousectl-release",
        },
    )
    try:
        with opener.open(req, timeout=HTTP_TIMEOUT_SECONDS) as resp:
            status = resp.status
            data = resp.read(max_bytes + 1)
    except urllib.error.HTTPError as exc:
        if exc.code == 404:
            return 404, b""
        raise PackageError(f"HTTP {exc.code} fetching {url}") from exc
    except (urllib.error.URLError, TimeoutError, OSError) as exc:
        raise PackageError(f"failed fetching {url}: {exc}") from exc
    _require(len(data) <= max_bytes, f"response from {url} exceeded {max_bytes} bytes")
    return status, data


def _decode_sri_sha512(integrity: object, pkg_spec: str) -> str:
    _require(
        isinstance(integrity, str) and integrity.startswith("sha512-"),
        f"{pkg_spec} is missing sha512 dist.integrity",
    )
    try:
        raw = base64.b64decode(integrity[len("sha512-") :], validate=True)
    except (binascii.Error, ValueError) as exc:
        raise PackageError(f"{pkg_spec} has invalid base64 dist.integrity: {exc}") from exc
    _require(len(raw) == 64, f"{pkg_spec} dist.integrity is not a 64-byte SHA-512 digest")
    return raw.hex()


def _id_matches(value: object, expected: str) -> bool:
    return isinstance(value, (str, int)) and not isinstance(value, bool) and str(value) == expected


def _verify_slsa_provenance(
    att_doc: object,
    *,
    pkg_name: str,
    version: str,
    tag: str,
    expected_tarball_sha512: str,
    repository: str,
    repository_id: str,
    owner_id: str,
    workflow_path: str,
    commit: str | None,
) -> None:
    pkg_spec = f"{pkg_name}@{version}"
    _require(isinstance(att_doc, dict), f"{pkg_spec} attestations response must be a JSON object")
    att_list = att_doc.get("attestations")
    _require(isinstance(att_list, list), f"{pkg_spec} attestations response missing attestations list")

    slsa_entries = [
        entry
        for entry in att_list
        if isinstance(entry, dict) and entry.get("predicateType") == SLSA_PROVENANCE_PREDICATE_TYPE
    ]
    _require(
        len(slsa_entries) == 1,
        f"{pkg_spec} expected exactly 1 SLSA provenance attestation, got {len(slsa_entries)}",
    )

    bundle = slsa_entries[0].get("bundle")
    _require(isinstance(bundle, dict), f"{pkg_spec} provenance entry missing bundle")
    envelope = bundle.get("dsseEnvelope")
    _require(isinstance(envelope, dict), f"{pkg_spec} provenance bundle missing dsseEnvelope")
    _require(
        envelope.get("payloadType") == DSSE_IN_TOTO_PAYLOAD_TYPE,
        f"{pkg_spec} unexpected provenance payloadType: {envelope.get('payloadType')!r}",
    )
    raw_payload = envelope.get("payload")
    _require(isinstance(raw_payload, str), f"{pkg_spec} provenance dsseEnvelope missing payload")
    try:
        statement = json.loads(base64.b64decode(raw_payload, validate=True).decode("utf-8"))
    except (binascii.Error, UnicodeDecodeError, json.JSONDecodeError, ValueError) as exc:
        raise PackageError(f"{pkg_spec} invalid provenance payload: {exc}") from exc

    _require(isinstance(statement, dict), f"{pkg_spec} provenance statement must be a JSON object")
    _require(
        statement.get("_type") in IN_TOTO_STATEMENT_TYPES,
        f"{pkg_spec} unexpected provenance statement _type: {statement.get('_type')!r}",
    )
    _require(
        statement.get("predicateType") == SLSA_PROVENANCE_PREDICATE_TYPE,
        f"{pkg_spec} unexpected provenance statement predicateType: {statement.get('predicateType')!r}",
    )

    subjects = statement.get("subject")
    expected_purl = f"pkg:npm/{pkg_name}@{version}"
    _require(
        isinstance(subjects, list)
        and any(
            isinstance(subj, dict)
            and subj.get("name") == expected_purl
            and isinstance(subj.get("digest"), dict)
            and subj["digest"].get("sha512") == expected_tarball_sha512
            for subj in subjects
        ),
        f"{pkg_spec} provenance subject does not match {expected_purl} and dist.integrity",
    )

    predicate = statement.get("predicate")
    _require(isinstance(predicate, dict), f"{pkg_spec} provenance missing predicate")
    build_def = predicate.get("buildDefinition")
    _require(isinstance(build_def, dict), f"{pkg_spec} provenance missing buildDefinition")
    _require(
        build_def.get("buildType") == GITHUB_ACTIONS_BUILD_TYPE,
        f"{pkg_spec} unexpected provenance buildType: {build_def.get('buildType')!r}",
    )

    ext_params = build_def.get("externalParameters")
    _require(isinstance(ext_params, dict), f"{pkg_spec} provenance missing externalParameters")
    workflow = ext_params.get("workflow")
    _require(isinstance(workflow, dict), f"{pkg_spec} provenance missing workflow parameters")
    expected_repo_url = f"https://github.com/{repository}"
    expected_ref = f"refs/tags/{tag}"
    _require(
        workflow.get("repository") == expected_repo_url,
        f"{pkg_spec} provenance repository {workflow.get('repository')!r} != {expected_repo_url!r}",
    )
    _require(
        workflow.get("path") == workflow_path,
        f"{pkg_spec} provenance workflow path {workflow.get('path')!r} != {workflow_path!r}",
    )
    _require(
        workflow.get("ref") == expected_ref,
        f"{pkg_spec} provenance ref {workflow.get('ref')!r} != {expected_ref!r}",
    )

    int_params = build_def.get("internalParameters")
    _require(isinstance(int_params, dict), f"{pkg_spec} provenance missing internalParameters")
    gh = int_params.get("github")
    _require(isinstance(gh, dict), f"{pkg_spec} provenance missing github internalParameters")
    _require(
        _id_matches(gh.get("repository_id"), repository_id),
        f"{pkg_spec} provenance repository_id {gh.get('repository_id')!r} != {repository_id!r}",
    )
    _require(
        _id_matches(gh.get("repository_owner_id"), owner_id),
        f"{pkg_spec} provenance repository_owner_id {gh.get('repository_owner_id')!r} != {owner_id!r}",
    )

    if commit is not None:
        deps = build_def.get("resolvedDependencies")
        expected_uri = f"git+{expected_repo_url}@{expected_ref}"
        _require(
            isinstance(deps, list)
            and any(
                isinstance(dep, dict)
                and dep.get("uri") == expected_uri
                and isinstance(dep.get("digest"), dict)
                and dep["digest"].get("gitCommit") == commit
                for dep in deps
            ),
            f"{pkg_spec} provenance resolvedDependencies does not match {expected_uri} @ {commit}",
        )


def _verify_published_tarball(
    tarball_bytes: bytes,
    *,
    expected_tarball_sha512: str,
    pkg_name: str,
    version: str,
    os_name: str,
    cpu_name: str,
    expected_binary_sha256: str,
) -> None:
    pkg_spec = f"{pkg_name}@{version}"
    actual_sha512 = hashlib.sha512(tarball_bytes).hexdigest()
    _require(
        actual_sha512 == expected_tarball_sha512,
        f"{pkg_spec} tarball SHA-512 mismatch: expected {expected_tarball_sha512}, got {actual_sha512}",
    )

    allowed_dirs = {"package", "package/bin"}
    required_files = {
        "package/bin/clickhousectl",
        "package/package.json",
        "package/LICENSE",
        "package/README.md",
    }
    seen: set[str] = set()
    binary_bytes: bytes | None = None
    manifest_bytes: bytes | None = None

    try:
        with tarfile.open(fileobj=io.BytesIO(tarball_bytes), mode="r:gz") as archive:
            for member in archive:
                _require(
                    not (member.issym() or member.islnk()),
                    f"{pkg_spec} tarball contains disallowed link member: {member.name!r}",
                )
                name = member.name.rstrip("/") if member.isdir() else member.name
                _require(name not in seen, f"{pkg_spec} tarball has duplicate member: {name!r}")
                seen.add(name)

                if member.isdir():
                    _require(
                        name in allowed_dirs,
                        f"{pkg_spec} tarball contains unexpected directory: {name!r}",
                    )
                    continue

                _require(
                    name in required_files,
                    f"{pkg_spec} tarball contains unexpected member: {name!r}",
                )
                if name == "package/bin/clickhousectl":
                    _require(
                        member.isfile() and 0 < member.size <= MAX_BINARY,
                        f"{pkg_spec} tarball has invalid binary member",
                    )
                    mode = member.mode & 0o777
                    _require(
                        mode == 0o755,
                        f"{pkg_spec} tarball binary mode is {oct(mode)}, expected 0o755",
                    )
                    stream = archive.extractfile(member)
                    _require(stream is not None, f"{pkg_spec} tarball binary is unreadable")
                    binary_bytes = stream.read()
                    _require(
                        len(binary_bytes) == member.size,
                        f"{pkg_spec} tarball binary is truncated",
                    )
                elif name == "package/package.json":
                    _require(
                        member.isfile() and 0 < member.size <= MAX_TEXT,
                        f"{pkg_spec} tarball has invalid package.json member",
                    )
                    stream = archive.extractfile(member)
                    _require(stream is not None, f"{pkg_spec} tarball package.json is unreadable")
                    manifest_bytes = stream.read()
                    _require(
                        len(manifest_bytes) == member.size,
                        f"{pkg_spec} tarball package.json is truncated",
                    )
                else:
                    _require(
                        member.isfile() and 0 < member.size <= MAX_TEXT,
                        f"{pkg_spec} tarball has invalid {name} member",
                    )
    except tarfile.TarError as exc:
        raise PackageError(f"{pkg_spec} invalid tarball: {exc}") from exc

    missing = sorted(required_files - seen)
    _require(not missing, f"{pkg_spec} tarball missing required files: {missing}")
    assert binary_bytes is not None and manifest_bytes is not None

    actual_binary_sha256 = hashlib.sha256(binary_bytes).hexdigest()
    _require(
        actual_binary_sha256 == expected_binary_sha256,
        f"{pkg_spec} published binary SHA-256 {actual_binary_sha256} != staged {expected_binary_sha256}",
    )

    try:
        manifest = json.loads(manifest_bytes.decode("utf-8"))
    except (UnicodeDecodeError, json.JSONDecodeError) as exc:
        raise PackageError(f"{pkg_spec} invalid package.json in tarball: {exc}") from exc
    _require(isinstance(manifest, dict), f"{pkg_spec} tarball package.json must be a JSON object")
    _require(manifest.get("name") == pkg_name, f"{pkg_spec} tarball package.json name mismatch")
    _require(manifest.get("version") == version, f"{pkg_spec} tarball package.json version mismatch")
    _require(manifest.get("os") == [os_name], f"{pkg_spec} tarball package.json os mismatch")
    _require(manifest.get("cpu") == [cpu_name], f"{pkg_spec} tarball package.json cpu mismatch")
    scripts = manifest.get("scripts")
    _require(
        scripts is None or scripts == {},
        f"{pkg_spec} tarball package.json must not define scripts",
    )


def check_published_platform_package(
    pkg_name: str,
    tag: str,
    staged_dir: Path,
    *,
    commit: str | None = None,
    registry: str = NPM_REGISTRY,
    repository: str = EXPECTED_REPOSITORY,
    repository_id: str = EXPECTED_REPOSITORY_ID,
    owner_id: str = EXPECTED_OWNER_ID,
    workflow_path: str = EXPECTED_WORKFLOW_PATH,
    fetch: Callable[[str, int], tuple[int, bytes]] | None = None,
) -> bool:
    """Check whether a platform package version is already published and authentic.

    Returns False only when the registry returns 404 (safe to publish).
    Returns True only when the published version passes SLSA provenance,
    tarball integrity, and exact binary SHA-256 verification against staged_dir.
    Raises PackageError on any mismatch or unexpected registry error (fail closed).
    """
    match = TAG_RE.match(tag)
    _require(match is not None, f"release tag {tag!r} must be vX.Y.Z")
    version = match.group(1)

    target_map = {name: (os_name, cpu_name) for _, name, os_name, cpu_name in TARGETS}
    _require(pkg_name in target_map, f"unknown platform package: {pkg_name!r}")
    os_name, cpu_name = target_map[pkg_name]

    if commit is not None:
        _require(COMMIT_SHA_RE.match(commit) is not None, f"invalid commit SHA: {commit!r}")

    staged_binary = _read_regular_file(staged_dir / "bin" / "clickhousectl", MAX_BINARY)
    expected_binary_sha256 = hashlib.sha256(staged_binary).hexdigest()

    base_registry = registry.rstrip("/")
    parsed_registry = urllib.parse.urlparse(base_registry)
    _require(
        parsed_registry.scheme == "https" and bool(parsed_registry.netloc),
        f"invalid registry URL: {registry!r}",
    )
    do_fetch = fetch or (
        lambda url, limit: _fetch_registry(url, limit, parsed_registry.netloc)
    )

    pkg_spec = f"{pkg_name}@{version}"
    version_url = f"{base_registry}/{pkg_name}/{version}"
    status, body = do_fetch(version_url, MAX_TEXT)
    if status == 404:
        return False
    _require(status == 200, f"unexpected HTTP {status} fetching {version_url}")

    try:
        version_doc = json.loads(body.decode("utf-8"))
    except (UnicodeDecodeError, json.JSONDecodeError) as exc:
        raise PackageError(f"{pkg_spec} invalid registry JSON: {exc}") from exc
    _require(isinstance(version_doc, dict), f"{pkg_spec} registry response must be a JSON object")
    _require(version_doc.get("name") == pkg_name, f"{pkg_spec} registry name mismatch")
    _require(version_doc.get("version") == version, f"{pkg_spec} registry version mismatch")
    doc_scripts = version_doc.get("scripts")
    _require(
        doc_scripts is None or doc_scripts == {},
        f"{pkg_spec} registry metadata must not define scripts",
    )

    dist = version_doc.get("dist")
    _require(isinstance(dist, dict), f"{pkg_spec} registry metadata missing dist")
    expected_tarball_sha512 = _decode_sri_sha512(dist.get("integrity"), pkg_spec)

    expected_tarball_url = f"{base_registry}/{pkg_name}/-/{pkg_name}-{version}.tgz"
    _require(
        dist.get("tarball") == expected_tarball_url,
        f"{pkg_spec} unexpected dist.tarball {dist.get('tarball')!r} != {expected_tarball_url!r}",
    )

    attestations = dist.get("attestations")
    _require(
        isinstance(attestations, dict),
        f"{pkg_spec} is published without dist.attestations; refusing to trust unverified package",
    )
    expected_att_url = f"{base_registry}/-/npm/v1/attestations/{pkg_name}@{version}"
    _require(
        attestations.get("url") == expected_att_url,
        f"{pkg_spec} unexpected attestations url {attestations.get('url')!r} != {expected_att_url!r}",
    )
    provenance_meta = attestations.get("provenance")
    _require(
        isinstance(provenance_meta, dict)
        and provenance_meta.get("predicateType") == SLSA_PROVENANCE_PREDICATE_TYPE,
        f"{pkg_spec} missing SLSA v1 provenance metadata in dist.attestations",
    )

    att_status, att_body = do_fetch(expected_att_url, MAX_TEXT)
    _require(att_status == 200, f"HTTP {att_status} fetching provenance {expected_att_url}")
    try:
        att_doc = json.loads(att_body.decode("utf-8"))
    except (UnicodeDecodeError, json.JSONDecodeError) as exc:
        raise PackageError(f"{pkg_spec} invalid attestations JSON: {exc}") from exc

    _verify_slsa_provenance(
        att_doc,
        pkg_name=pkg_name,
        version=version,
        tag=tag,
        expected_tarball_sha512=expected_tarball_sha512,
        repository=repository,
        repository_id=repository_id,
        owner_id=owner_id,
        workflow_path=workflow_path,
        commit=commit,
    )

    tar_status, tar_bytes = do_fetch(expected_tarball_url, MAX_TARBALL)
    _require(tar_status == 200, f"HTTP {tar_status} fetching tarball {expected_tarball_url}")
    _verify_published_tarball(
        tar_bytes,
        expected_tarball_sha512=expected_tarball_sha512,
        pkg_name=pkg_name,
        version=version,
        os_name=os_name,
        cpu_name=cpu_name,
        expected_binary_sha256=expected_binary_sha256,
    )
    return True


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument(
        "--assets",
        type=Path,
        help="directory containing the 4 release .tar.gz archives and SHA256SUMS",
    )
    parser.add_argument("--tag", required=True, help="release tag (vX.Y.Z)")
    parser.add_argument(
        "--out",
        type=Path,
        help="output directory for staged npm platform packages",
    )
    parser.add_argument(
        "--check-published",
        metavar="PKG",
        help="verify an already-published npm platform package (exits 0 if verified, 2 if absent, 1 on error)",
    )
    parser.add_argument(
        "--staged",
        type=Path,
        help="staged platform package directory to compare binary bytes against (with --check-published)",
    )
    parser.add_argument(
        "--commit",
        help="expected 40-char git commit SHA in SLSA provenance (with --check-published)",
    )
    parser.add_argument("--root", type=Path, default=REPO_ROOT, help=argparse.SUPPRESS)
    args = parser.parse_args(argv)

    if args.check_published is not None:
        if args.staged is None:
            parser.error("--staged is required with --check-published")
        if args.assets is not None or args.out is not None:
            parser.error("--assets and --out cannot be combined with --check-published")
        try:
            verified = check_published_platform_package(
                args.check_published,
                args.tag,
                args.staged,
                commit=args.commit,
            )
        except (PackageError, OSError, UnicodeDecodeError) as exc:
            print(f"error: {exc}", file=sys.stderr)
            return 1
        if not verified:
            return EXIT_NOT_PUBLISHED
        print(f"{args.check_published}@{args.tag.removeprefix('v')} verified")
        return 0

    if args.assets is None or args.out is None:
        parser.error("--assets and --out are required unless --check-published is set")
    if args.staged is not None or args.commit is not None:
        parser.error("--staged and --commit require --check-published")

    try:
        packages = build_npm_packages(args.assets, args.tag, args.out, root=args.root)
    except (PackageError, OSError, UnicodeDecodeError) as exc:
        print(f"error: {exc}", file=sys.stderr)
        return 1

    for pkg_dir in packages:
        print(pkg_dir)
    return 0


if __name__ == "__main__":
    sys.exit(main())

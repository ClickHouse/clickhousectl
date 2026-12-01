#!/usr/bin/env python3
"""Repackage verified clickhousectl release archives into npm platform packages.

Each platform package embeds the exact untouched `clickhousectl` binary bytes
(with 0755 permissions) and `LICENSE` from the corresponding `.tar.gz` archive,
preserving Apple code signatures and notarization on macOS and the smoke-tested
static musl binaries on Linux.
"""

import argparse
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

REPO_ROOT = Path(__file__).resolve().parent.parent
TAG_RE = re.compile(r"\Av([0-9]+\.[0-9]+\.[0-9]+)\Z")
CHECKSUM_LINE_RE = re.compile(r"\A([0-9a-f]{64}) [ *]([^/\r\n]+)\Z")
MAX_BINARY = 512 * 1024 * 1024
MAX_TEXT = 1024 * 1024

# Map each release archive target to its unscoped npm platform package and
# package.json os/cpu filters. Linux binaries are statically linked musl
# executables, so no libc split is needed.
TARGETS = (
    ("aarch64-apple-darwin", "clickhousectl-darwin-arm64", "darwin", "arm64"),
    ("x86_64-apple-darwin", "clickhousectl-darwin-x64", "darwin", "x64"),
    ("aarch64-unknown-linux-musl", "clickhousectl-linux-arm64", "linux", "arm64"),
    ("x86_64-unknown-linux-musl", "clickhousectl-linux-x64", "linux", "x64"),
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
    """Parse and validate SHA256SUMS for the four expected release archives."""
    raw = _read_regular_file(assets_dir / "SHA256SUMS", MAX_TEXT).decode("ascii")
    checksums: dict[str, str] = {}
    for line in raw.splitlines():
        match = CHECKSUM_LINE_RE.match(line)
        _require(match is not None, f"invalid SHA256SUMS line: {line!r}")
        digest, filename = match.group(1), match.group(2)
        _require(filename not in checksums, f"duplicate SHA256SUMS entry: {filename}")
        checksums[filename] = digest

    expected = {f"clickhousectl-{target}-{tag}.tar.gz" for target, _, _, _ in TARGETS}
    _require(
        set(checksums) == expected,
        f"SHA256SUMS archive set mismatch: got {sorted(checksums)}, expected {sorted(expected)}",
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


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument(
        "--assets",
        type=Path,
        required=True,
        help="directory containing the 4 release .tar.gz archives and SHA256SUMS",
    )
    parser.add_argument("--tag", required=True, help="release tag (vX.Y.Z)")
    parser.add_argument(
        "--out",
        type=Path,
        required=True,
        help="output directory for staged npm platform packages",
    )
    parser.add_argument("--root", type=Path, default=REPO_ROOT, help=argparse.SUPPRESS)
    args = parser.parse_args(argv)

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

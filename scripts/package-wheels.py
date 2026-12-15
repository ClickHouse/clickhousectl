#!/usr/bin/env python3
"""Repackage verified clickhousectl release archives into PyPI wheels.

Each wheel embeds the exact binary bytes from the corresponding `.tar.gz`
archive (preserving Apple code signatures and notarization on macOS and the
smoke-tested static musl binaries on Linux) alongside standard PEP 427
`.dist-info` metadata.
"""

import argparse
import base64
import csv
import hashlib
import io
import os
from pathlib import Path
import re
import stat
import sys
import tarfile
import tomllib
import zipfile

REPO_ROOT = Path(__file__).resolve().parent.parent
TAG_RE = re.compile(r"\Av([0-9]+\.[0-9]+\.[0-9]+)\Z")
CHECKSUM_LINE_RE = re.compile(r"\A([0-9a-f]{64}) [ *]([^/\r\n]+)\Z")
MAX_BINARY = 512 * 1024 * 1024
MAX_TEXT = 1024 * 1024
FIXED_ZIP_TIME = (1980, 1, 1, 0, 0, 0)

# Map each release archive target to its PEP 425 wheel platform tag(s).
# Linux binaries are statically linked musl executables with no libc runtime
# dependency, so one wheel per arch serves both glibc (manylinux_2_17 /
# manylinux2014) and musl (musllinux_1_1) environments.
TARGETS = (
    ("aarch64-apple-darwin", ("macosx_11_0_arm64",)),
    ("x86_64-apple-darwin", ("macosx_10_12_x86_64",)),
    (
        "aarch64-unknown-linux-musl",
        ("manylinux_2_17_aarch64", "manylinux2014_aarch64", "musllinux_1_1_aarch64"),
    ),
    (
        "x86_64-unknown-linux-musl",
        ("manylinux_2_17_x86_64", "manylinux2014_x86_64", "musllinux_1_1_x86_64"),
    ),
)

# Windows release archives may appear alongside the Unix tarballs in SHA256SUMS;
# wheels currently repackage only the Unix targets, while rejecting any other entry.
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


def _resolve_workspace_field(pkg: dict, workspace_pkg: dict, key: str) -> str:
    value = pkg.get(key)
    if isinstance(value, dict) and value.get("workspace") is True:
        value = workspace_pkg.get(key)
    _require(isinstance(value, str) and bool(value.strip()), f"missing Cargo metadata field: {key}")
    return value.strip()


def read_metadata(root: Path, version: str) -> str:
    """Build PEP 566 Core Metadata from Cargo.toml, pypi/pyproject.toml, and README.md."""
    workspace = tomllib.loads(_read_regular_file(root / "Cargo.toml", MAX_TEXT).decode("utf-8"))
    crate = tomllib.loads(
        _read_regular_file(root / "crates/clickhousectl/Cargo.toml", MAX_TEXT).decode("utf-8")
    )
    pyproject = tomllib.loads(
        _read_regular_file(root / "pypi/pyproject.toml", MAX_TEXT).decode("utf-8")
    )
    readme = _read_regular_file(root / "README.md", MAX_TEXT).decode("utf-8")

    workspace_pkg = workspace.get("workspace", {}).get("package", {})
    pkg = crate.get("package", {})
    project = pyproject.get("project", {})

    crate_version = pkg.get("version")
    _require(
        crate_version == version,
        f"Cargo.toml version {crate_version!r} does not match tag version {version!r}",
    )
    name = project.get("name")
    _require(name == "clickhousectl", f"unexpected project name in pypi/pyproject.toml: {name!r}")

    summary = _resolve_workspace_field(pkg, workspace_pkg, "description")
    license_name = _resolve_workspace_field(pkg, workspace_pkg, "license")
    homepage = _resolve_workspace_field(pkg, workspace_pkg, "homepage")
    repository = _resolve_workspace_field(pkg, workspace_pkg, "repository")

    requires_python = project.get("requires-python")
    _require(
        isinstance(requires_python, str) and bool(requires_python.strip()),
        "missing requires-python in pypi/pyproject.toml",
    )
    keywords = project.get("keywords", [])
    _require(
        isinstance(keywords, list) and all(isinstance(k, str) and k for k in keywords),
        "invalid keywords in pypi/pyproject.toml",
    )
    classifiers = project.get("classifiers", [])
    _require(
        isinstance(classifiers, list) and all(isinstance(c, str) and c for c in classifiers),
        "invalid classifiers in pypi/pyproject.toml",
    )

    headers = [
        "Metadata-Version: 2.1",
        f"Name: {name}",
        f"Version: {version}",
        f"Summary: {summary}",
        f"Home-page: {homepage}",
        f"License: {license_name}",
    ]
    if keywords:
        headers.append(f"Keywords: {','.join(keywords)}")
    for classifier in classifiers:
        headers.append(f"Classifier: {classifier}")
    headers.extend(
        [
            f"Requires-Python: {requires_python.strip()}",
            "Description-Content-Type: text/markdown; charset=UTF-8; variant=GFM",
            f"Project-URL: Homepage, {homepage}",
            f"Project-URL: Source Code, {repository}",
        ]
    )
    return "\n".join(headers) + "\n\n" + readme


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

    required = {f"clickhousectl-{target}-{tag}.tar.gz" for target, _ in TARGETS}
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


def _record_hash(data: bytes) -> str:
    digest = hashlib.sha256(data).digest()
    return "sha256=" + base64.urlsafe_b64encode(digest).rstrip(b"=").decode("ascii")


def _wheel_text(platform_tags: tuple[str, ...]) -> bytes:
    lines = [
        "Wheel-Version: 1.0",
        "Generator: clickhousectl-package-wheels",
        "Root-Is-Purelib: false",
        *(f"Tag: py3-none-{plat}" for plat in platform_tags),
    ]
    return ("\n".join(lines) + "\n").encode("utf-8")


def _write_zip_entry(
    archive: zipfile.ZipFile, name: str, data: bytes, mode: int
) -> tuple[str, str, str]:
    info = zipfile.ZipInfo(filename=name, date_time=FIXED_ZIP_TIME)
    info.compress_type = zipfile.ZIP_DEFLATED
    info.create_system = 3  # Unix permissions
    info.external_attr = (stat.S_IFREG | mode) << 16
    archive.writestr(info, data)
    return (name, _record_hash(data), str(len(data)))


def verify_wheel(wheel_path: Path, version: str, expected_binary_sha256: str) -> None:
    """Re-open a built wheel and verify binary fidelity, permissions, and RECORD."""
    dist_info = f"clickhousectl-{version}.dist-info"
    script_path = f"clickhousectl-{version}.data/scripts/clickhousectl"
    record_path = f"{dist_info}/RECORD"

    with zipfile.ZipFile(wheel_path, "r") as zf:
        infos = {info.filename: info for info in zf.infolist()}
        _require(len(infos) == len(zf.infolist()), f"duplicate zip entries in {wheel_path.name}")
        _require(script_path in infos, f"missing script entry in {wheel_path.name}")
        _require(record_path in infos, f"missing RECORD in {wheel_path.name}")

        script_info = infos[script_path]
        _require(
            script_info.create_system == 3
            and stat.S_IMODE(script_info.external_attr >> 16) == 0o755,
            f"binary in {wheel_path.name} is not mode 0755",
        )
        script_bytes = zf.read(script_path)
        actual_binary_sha256 = hashlib.sha256(script_bytes).hexdigest()
        _require(
            actual_binary_sha256 == expected_binary_sha256,
            f"binary digest mismatch in {wheel_path.name}",
        )

        record_text = zf.read(record_path).decode("utf-8")
        rows = list(csv.reader(io.StringIO(record_text)))
        recorded_names: set[str] = set()
        for row in rows:
            _require(len(row) == 3, f"invalid RECORD row in {wheel_path.name}: {row!r}")
            name, digest, size_str = row
            _require(name not in recorded_names, f"duplicate RECORD entry: {name}")
            recorded_names.add(name)
            if name == record_path:
                _require(digest == "" and size_str == "", "RECORD self-entry must be empty")
                continue
            _require(name in infos, f"RECORD references missing entry: {name}")
            data = zf.read(name)
            _require(
                digest == _record_hash(data) and size_str == str(len(data)),
                f"RECORD checksum mismatch for {name} in {wheel_path.name}",
            )
        _require(
            recorded_names == set(infos),
            f"RECORD inventory mismatch in {wheel_path.name}",
        )


def build_wheels(assets_dir: Path, tag: str, out_dir: Path, root: Path = REPO_ROOT) -> list[Path]:
    """Repackage all four verified release archives in `assets_dir` into wheels."""
    match = TAG_RE.match(tag)
    _require(match is not None, f"release tag {tag!r} must be vX.Y.Z")
    version = match.group(1)

    metadata_bytes = read_metadata(root, version).encode("utf-8")
    checksums = read_checksums(assets_dir, tag)
    out_dir.mkdir(parents=True, exist_ok=True)

    dist_info = f"clickhousectl-{version}.dist-info"
    script_path = f"clickhousectl-{version}.data/scripts/clickhousectl"
    record_path = f"{dist_info}/RECORD"

    written: list[Path] = []
    for target, platform_tags in TARGETS:
        root_dir = f"clickhousectl-{target}-{tag}"
        archive_name = f"{root_dir}.tar.gz"
        binary_bytes, license_bytes = extract_archive(
            assets_dir / archive_name, checksums[archive_name], root_dir
        )
        binary_sha256 = hashlib.sha256(binary_bytes).hexdigest()

        wheel_name = f"clickhousectl-{version}-py3-none-{'.'.join(platform_tags)}.whl"
        wheel_path = out_dir / wheel_name
        records: list[tuple[str, str, str]] = []
        with zipfile.ZipFile(wheel_path, "w") as zf:
            records.append(_write_zip_entry(zf, script_path, binary_bytes, 0o755))
            records.append(_write_zip_entry(zf, f"{dist_info}/LICENSE", license_bytes, 0o644))
            records.append(_write_zip_entry(zf, f"{dist_info}/METADATA", metadata_bytes, 0o644))
            records.append(
                _write_zip_entry(zf, f"{dist_info}/WHEEL", _wheel_text(platform_tags), 0o644)
            )

            buf = io.StringIO()
            writer = csv.writer(buf, lineterminator="\n")
            writer.writerows(records)
            writer.writerow([record_path, "", ""])
            _write_zip_entry(zf, record_path, buf.getvalue().encode("utf-8"), 0o644)

        verify_wheel(wheel_path, version, binary_sha256)
        written.append(wheel_path)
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
    parser.add_argument("--out", type=Path, required=True, help="output directory for .whl files")
    parser.add_argument("--root", type=Path, default=REPO_ROOT, help=argparse.SUPPRESS)
    args = parser.parse_args(argv)

    try:
        wheels = build_wheels(args.assets, args.tag, args.out, root=args.root)
    except (PackageError, OSError, UnicodeDecodeError, tomllib.TOMLDecodeError) as exc:
        print(f"error: {exc}", file=sys.stderr)
        return 1

    for wheel in wheels:
        print(wheel)
    return 0


if __name__ == "__main__":
    sys.exit(main())

#!/usr/bin/env python3
"""Render, verify, and publish the clickhousectl Homebrew Cask.

Reads the authorized release `SHA256SUMS`, validates the tag against
`crates/clickhousectl/Cargo.toml`, renders `homebrew/clickhousectl.rb.tmpl`,
optionally verifies that `builds.clickhouse.com` serves every archive with the
exact expected SHA-256 digest, and optionally pushes `Casks/clickhousectl.rb`
to `ClickHouse/homebrew-tap` over SSH with a pinned GitHub host key.
"""

import argparse
from collections.abc import Callable
import hashlib
import os
from pathlib import Path
import re
import shlex
import stat
import subprocess
import sys
import tempfile
import time
import tomllib
import urllib.error
import urllib.parse
import urllib.request

REPO_ROOT = Path(__file__).resolve().parent.parent
DEFAULT_TEMPLATE = REPO_ROOT / "homebrew" / "clickhousectl.rb.tmpl"
DEFAULT_CARGO_TOML = REPO_ROOT / "crates" / "clickhousectl" / "Cargo.toml"
DEFAULT_TAP_REPO = "ClickHouse/homebrew-tap"
DEFAULT_BUILDS_BASE_URL = "https://builds.clickhouse.com/clickhousectl"

# GitHub's published SSH ed25519 host key (https://docs.github.com/en/authentication/keeping-your-account-and-data-secure/githubs-ssh-key-fingerprints).
GITHUB_SSH_HOST_KEY = (
    "github.com ssh-ed25519 "
    "AAAAC3NzaC1lZDI1NTE5AAAAIOMqqnkVzrm0SdG6UOoqKLsabgH5C9okWi0dh2l9GKJl"
)
GIT_AUTHOR_NAME = "github-actions[bot]"
GIT_AUTHOR_EMAIL = "41898282+github-actions[bot]@users.noreply.github.com"

TAG_RE = re.compile(r"\Av([0-9]+\.[0-9]+\.[0-9]+)\Z")
CHECKSUM_LINE_RE = re.compile(r"\A([0-9a-f]{64}) [ *]([^/\r\n]+)\Z")
TAP_REPO_RE = re.compile(r"\A[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+\Z")

MAX_TEXT = 1024 * 1024
MAX_ARCHIVE = 512 * 1024 * 1024
MIRROR_RETRIES = 5
MIRROR_RETRY_DELAY_SECS = 5.0
MIRROR_TIMEOUT_SECS = 60

TARGETS = (
    ("aarch64-apple-darwin", "SHA256_AARCH64_APPLE_DARWIN"),
    ("x86_64-apple-darwin", "SHA256_X86_64_APPLE_DARWIN"),
    ("aarch64-unknown-linux-musl", "SHA256_AARCH64_LINUX_MUSL"),
    ("x86_64-unknown-linux-musl", "SHA256_X86_64_LINUX_MUSL"),
)


class CaskUpdateError(Exception):
    pass


def _require(condition: bool, reason: str) -> None:
    if not condition:
        raise CaskUpdateError(reason)


def _read_regular_file(path: Path, limit: int) -> bytes:
    try:
        fd = os.open(path, os.O_RDONLY | os.O_NOFOLLOW)
    except OSError as exc:
        raise CaskUpdateError(f"cannot open {path}: {exc}") from exc
    with os.fdopen(fd, "rb") as stream:
        info = os.fstat(stream.fileno())
        _require(
            stat.S_ISREG(info.st_mode) and 0 < info.st_size <= limit,
            f"invalid regular file: {path}",
        )
        data = stream.read(limit + 1)
        _require(len(data) == info.st_size, f"file size changed while reading: {path}")
        return data


def _write_private_file(path: Path, content: str) -> None:
    """Create a new mode-0600 file without ever exposing wider permissions."""
    fd = os.open(path, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600)
    try:
        os.fchmod(fd, 0o600)
    except AttributeError:
        pass
    with os.fdopen(fd, "w", encoding="utf-8", newline="\n") as handle:
        handle.write(content)


def validate_tag(tag: str) -> str:
    match = TAG_RE.match(tag)
    _require(match is not None, f"release tag {tag!r} must be vX.Y.Z")
    return match.group(1)


def validate_tap_repo(tap_repo: str) -> str:
    _require(
        TAP_REPO_RE.match(tap_repo) is not None and ".." not in tap_repo.split("/"),
        f"invalid tap repo {tap_repo!r}: expected owner/repo",
    )
    return tap_repo


def validate_builds_base_url(url: str) -> str:
    parsed = urllib.parse.urlsplit(url)
    _require(
        parsed.scheme == "https"
        and bool(parsed.hostname)
        and not parsed.username
        and not parsed.password
        and not parsed.query
        and not parsed.fragment,
        f"invalid builds base URL {url!r}: expected https://host/path",
    )
    return url.rstrip("/")


def validate_cargo_version(cargo_toml: Path, version: str) -> None:
    raw = _read_regular_file(cargo_toml, MAX_TEXT).decode("utf-8")
    try:
        manifest = tomllib.loads(raw)
    except tomllib.TOMLDecodeError as exc:
        raise CaskUpdateError(f"invalid Cargo.toml {cargo_toml}: {exc}") from exc
    crate_version = manifest.get("package", {}).get("version")
    _require(
        crate_version == version,
        f"Cargo.toml version {crate_version!r} does not match tag version {version!r}",
    )


def read_checksums(assets_dir: Path, tag: str) -> dict[str, str]:
    """Parse and strictly validate SHA256SUMS for the four expected release archives."""
    raw = _read_regular_file(assets_dir / "SHA256SUMS", MAX_TEXT).decode("ascii")
    checksums: dict[str, str] = {}
    for line in raw.splitlines():
        match = CHECKSUM_LINE_RE.match(line)
        _require(match is not None, f"invalid SHA256SUMS line: {line!r}")
        digest, filename = match.group(1), match.group(2)
        _require(filename not in checksums, f"duplicate SHA256SUMS entry: {filename}")
        checksums[filename] = digest

    expected = {f"clickhousectl-{target}-{tag}.tar.gz" for target, _ in TARGETS}
    _require(
        set(checksums) == expected,
        f"SHA256SUMS archive set mismatch: got {sorted(checksums)}, expected {sorted(expected)}",
    )
    return checksums


def render_cask(template_path: Path, tag: str, version: str, checksums: dict[str, str]) -> str:
    """Substitute version and all four target SHA-256 digests into the cask template."""
    template = _read_regular_file(template_path, MAX_TEXT).decode("utf-8")
    replacements = {"VERSION": version}
    for target, placeholder in TARGETS:
        archive_name = f"clickhousectl-{target}-{tag}.tar.gz"
        _require(archive_name in checksums, f"missing digest for {archive_name}")
        replacements[placeholder] = checksums[archive_name]

    rendered = template
    for key, value in replacements.items():
        token = "{{" + key + "}}"
        _require(token in rendered, f"template {template_path} is missing placeholder {token}")
        rendered = rendered.replace(token, value)

    _require(
        "{{" not in rendered and "}}" not in rendered,
        f"unreplaced placeholder remaining in rendered cask from {template_path}",
    )
    return rendered


def fetch_url_sha256(url: str, timeout: float = MIRROR_TIMEOUT_SECS) -> str:
    """Download `url` and return its lowercase hex SHA-256 digest."""
    request = urllib.request.Request(url, headers={"User-Agent": "clickhousectl-homebrew-publisher"})
    hasher = hashlib.sha256()
    total = 0
    with urllib.request.urlopen(request, timeout=timeout) as response:
        status = getattr(response, "status", 200)
        if status != 200:
            raise urllib.error.HTTPError(url, status, f"HTTP {status}", response.headers, None)
        while chunk := response.read(1024 * 1024):
            total += len(chunk)
            _require(total <= MAX_ARCHIVE, f"mirror archive exceeds {MAX_ARCHIVE} bytes: {url}")
            hasher.update(chunk)
    _require(total > 0, f"mirror returned empty body for {url}")
    return hasher.hexdigest()


def verify_mirror(
    builds_base_url: str,
    tag: str,
    checksums: dict[str, str],
    *,
    retries: int = MIRROR_RETRIES,
    retry_delay_secs: float = MIRROR_RETRY_DELAY_SECS,
    fetcher: Callable[[str], str] = fetch_url_sha256,
    sleep_fn: Callable[[float], None] = time.sleep,
) -> None:
    """Verify every release archive URL on the mirror matches its authorized SHA-256."""
    base = validate_builds_base_url(builds_base_url)
    _require(retries >= 1, "retries must be >= 1")

    for target, _ in TARGETS:
        archive_name = f"clickhousectl-{target}-{tag}.tar.gz"
        expected = checksums[archive_name]
        url = f"{base}/{archive_name}"
        last_error: Exception | None = None

        for attempt in range(1, retries + 1):
            try:
                actual = fetcher(url)
            except (urllib.error.URLError, TimeoutError, OSError) as exc:
                if isinstance(exc, urllib.error.HTTPError):
                    exc.close()
                last_error = exc
                if attempt < retries:
                    sleep_fn(retry_delay_secs * attempt)
                    continue
                raise CaskUpdateError(
                    f"mirror verification failed for {url} after {retries} attempts: {exc}"
                ) from exc

            _require(
                actual == expected,
                f"mirror SHA-256 mismatch for {url}: expected {expected}, got {actual}",
            )
            last_error = None
            break

        if last_error is not None:
            raise CaskUpdateError(f"mirror verification failed for {url}: {last_error}")


def _run_git(
    args: list[str],
    *,
    env: dict[str, str],
    git_bin: str = "git",
    check: bool = True,
) -> subprocess.CompletedProcess[str]:
    try:
        result = subprocess.run(
            [git_bin, *args],
            env=env,
            capture_output=True,
            text=True,
            check=False,
        )
    except OSError as exc:
        raise CaskUpdateError(f"failed to execute {git_bin}: {exc}") from exc

    if check and result.returncode != 0:
        detail = (result.stderr or result.stdout or f"exit {result.returncode}").strip()
        raise CaskUpdateError(f"git {' '.join(args[:2])} failed: {detail}")
    return result


def push_cask(
    rendered_cask: str,
    version: str,
    *,
    tap_repo: str,
    deploy_key: str,
    git_bin: str = "git",
) -> bool:
    """Clone `tap_repo` over SSH, update `Casks/clickhousectl.rb`, and push if changed.

    Returns True when a commit was created and pushed, False when the cask was
    already identical (idempotent no-op).
    """
    repo = validate_tap_repo(tap_repo)
    _require(bool(deploy_key.strip()), "HOMEBREW_TAP_DEPLOY_KEY is missing or empty")

    with tempfile.TemporaryDirectory(prefix="clickhousectl-homebrew-tap-") as tmp:
        tmp_path = Path(tmp)
        key_path = tmp_path / "deploy_key"
        known_hosts_path = tmp_path / "known_hosts"
        repo_dir = tmp_path / "tap"

        normalized_key = deploy_key if deploy_key.endswith("\n") else deploy_key + "\n"
        _write_private_file(key_path, normalized_key)
        _write_private_file(known_hosts_path, f"{GITHUB_SSH_HOST_KEY}\n")

        ssh_command = (
            f"ssh -i {shlex.quote(str(key_path))} "
            "-o IdentitiesOnly=yes "
            "-o StrictHostKeyChecking=yes "
            f"-o UserKnownHostsFile={shlex.quote(str(known_hosts_path))} "
            "-o BatchMode=yes"
        )
        env = {
            **os.environ,
            "GIT_SSH_COMMAND": ssh_command,
            "GIT_TERMINAL_PROMPT": "0",
            "GIT_AUTHOR_NAME": GIT_AUTHOR_NAME,
            "GIT_AUTHOR_EMAIL": GIT_AUTHOR_EMAIL,
            "GIT_COMMITTER_NAME": GIT_AUTHOR_NAME,
            "GIT_COMMITTER_EMAIL": GIT_AUTHOR_EMAIL,
        }

        remote_url = f"git@github.com:{repo}.git"
        _run_git(["clone", "--depth", "1", remote_url, str(repo_dir)], env=env, git_bin=git_bin)

        cask_path = repo_dir / "Casks" / "clickhousectl.rb"
        cask_path.parent.mkdir(parents=True, exist_ok=True)
        cask_path.write_text(rendered_cask, encoding="utf-8", newline="\n")

        _run_git(["-C", str(repo_dir), "add", "Casks/clickhousectl.rb"], env=env, git_bin=git_bin)

        diff = _run_git(
            ["-C", str(repo_dir), "diff", "--cached", "--quiet"],
            env=env,
            git_bin=git_bin,
            check=False,
        )
        if diff.returncode == 0:
            return False
        if diff.returncode != 1:
            detail = (diff.stderr or diff.stdout or f"exit {diff.returncode}").strip()
            raise CaskUpdateError(f"git diff --cached failed: {detail}")

        _run_git(
            [
                "-C",
                str(repo_dir),
                "-c",
                f"user.name={GIT_AUTHOR_NAME}",
                "-c",
                f"user.email={GIT_AUTHOR_EMAIL}",
                "commit",
                "-m",
                f"clickhousectl {version}",
            ],
            env=env,
            git_bin=git_bin,
        )
        _run_git(
            ["-C", str(repo_dir), "push", "origin", "HEAD"],
            env=env,
            git_bin=git_bin,
        )
        return True


def update_homebrew_cask(
    *,
    assets_dir: Path,
    tag: str,
    template_path: Path = DEFAULT_TEMPLATE,
    cargo_toml: Path = DEFAULT_CARGO_TOML,
    out_path: Path | None = None,
    do_verify_mirror: bool = False,
    do_push: bool = False,
    tap_repo: str = DEFAULT_TAP_REPO,
    builds_base_url: str = DEFAULT_BUILDS_BASE_URL,
    deploy_key: str | None = None,
    fetcher: Callable[[str], str] = fetch_url_sha256,
    sleep_fn: Callable[[float], None] = time.sleep,
    git_bin: str = "git",
) -> str:
    """Validate inputs, render cask, optionally verify mirror and push to tap."""
    version = validate_tag(tag)
    validate_tap_repo(tap_repo)
    validate_builds_base_url(builds_base_url)

    # Fail fast before any network downloads or git operations.
    resolved_key = ""
    if do_push:
        resolved_key = (
            os.environ.get("HOMEBREW_TAP_DEPLOY_KEY", "") if deploy_key is None else deploy_key
        )
        _require(
            bool(resolved_key.strip()),
            "HOMEBREW_TAP_DEPLOY_KEY environment variable is required with --push",
        )

    validate_cargo_version(cargo_toml, version)
    checksums = read_checksums(assets_dir, tag)
    rendered = render_cask(template_path, tag, version, checksums)

    if do_verify_mirror:
        verify_mirror(
            builds_base_url,
            tag,
            checksums,
            fetcher=fetcher,
            sleep_fn=sleep_fn,
        )

    if out_path is not None:
        out_path.parent.mkdir(parents=True, exist_ok=True)
        out_path.write_text(rendered, encoding="utf-8", newline="\n")

    if do_push:
        pushed = push_cask(
            rendered,
            version,
            tap_repo=tap_repo,
            deploy_key=resolved_key,
            git_bin=git_bin,
        )
        if not pushed:
            print("Casks/clickhousectl.rb is already up to date; skipped commit and push.")

    return rendered


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument(
        "--assets",
        type=Path,
        required=True,
        help="directory containing the authorized release SHA256SUMS",
    )
    parser.add_argument("--tag", required=True, help="release tag (vX.Y.Z)")
    parser.add_argument(
        "--template",
        type=Path,
        default=DEFAULT_TEMPLATE,
        help="path to Homebrew cask template",
    )
    parser.add_argument(
        "--out",
        type=Path,
        default=None,
        help="optional output path to write the rendered cask",
    )
    parser.add_argument(
        "--verify-mirror",
        action="store_true",
        help="download all 4 release archives from builds.clickhouse.com and verify SHA-256",
    )
    parser.add_argument(
        "--push",
        action="store_true",
        help="clone the Homebrew tap over SSH using HOMEBREW_TAP_DEPLOY_KEY and push if changed",
    )
    parser.add_argument(
        "--tap-repo",
        default=DEFAULT_TAP_REPO,
        help="GitHub owner/repo of the Homebrew tap (default: ClickHouse/homebrew-tap)",
    )
    parser.add_argument(
        "--builds-base-url",
        default=DEFAULT_BUILDS_BASE_URL,
        help="base URL serving release archives (default: https://builds.clickhouse.com/clickhousectl)",
    )
    parser.add_argument(
        "--cargo-toml",
        type=Path,
        default=DEFAULT_CARGO_TOML,
        help="path to crates/clickhousectl/Cargo.toml",
    )
    args = parser.parse_args(argv)

    try:
        update_homebrew_cask(
            assets_dir=args.assets,
            tag=args.tag,
            template_path=args.template,
            cargo_toml=args.cargo_toml,
            out_path=args.out,
            do_verify_mirror=args.verify_mirror,
            do_push=args.push,
            tap_repo=args.tap_repo,
            builds_base_url=args.builds_base_url,
        )
    except (CaskUpdateError, OSError, UnicodeDecodeError) as exc:
        print(f"error: {exc}", file=sys.stderr)
        return 1

    if args.out is not None:
        print(args.out)
    return 0


if __name__ == "__main__":
    sys.exit(main())

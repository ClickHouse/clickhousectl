import base64
import hashlib
import importlib.util
import io
import json
import os
from pathlib import Path
import shutil
import stat
import subprocess
import tarfile
import tempfile
import unittest
from unittest import mock

REPO_ROOT = Path(__file__).resolve().parents[2]
SCRIPT = REPO_ROOT / "scripts" / "package-npm.py"
SPEC = importlib.util.spec_from_file_location("package_npm", SCRIPT)
mod = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(mod)


def _sha256(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def _sri_sha512(data: bytes) -> tuple[str, str]:
    digest = hashlib.sha512(data).digest()
    return "sha512-" + base64.b64encode(digest).decode("ascii"), digest.hex()


class PackageNpmTest(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.repo = self.root / "repo"
        self.assets = self.root / "assets"
        self.out = self.root / "npm-packages"
        self.assets.mkdir()
        self._write_repo("1.2.3")
        self.tag = "v1.2.3"
        self.binaries = {
            "aarch64-apple-darwin": b"\xcf\xfa\xed\xfe-arm64-signed-binary",
            "x86_64-apple-darwin": b"\xcf\xfa\xed\xfe-x86_64-signed-binary",
            "aarch64-unknown-linux-musl": b"\x7fELF-aarch64-musl-binary",
            "x86_64-unknown-linux-musl": b"\x7fELF-x86_64-musl-binary",
        }
        self._write_all_archives()

    def _write_repo(self, version: str, *, optional_deps: dict | None = None, scripts: dict | None = None):
        (self.repo / "npm").mkdir(parents=True, exist_ok=True)
        if optional_deps is None:
            optional_deps = {pkg_name: version for _, pkg_name, _, _ in mod.TARGETS}
        manifest = {
            "name": "clickhousectl",
            "version": version,
            "description": "The CLI for ClickHouse and Postgres: local and cloud.",
            "homepage": "https://github.com/ClickHouse/clickhousectl",
            "repository": {
                "type": "git",
                "url": "git+https://github.com/ClickHouse/clickhousectl.git",
            },
            "license": "Apache-2.0",
            "scripts": {"prepack": "cp ../README.md README.md"} if scripts is None else scripts,
            "optionalDependencies": optional_deps,
        }
        (self.repo / "npm/package.json").write_text(json.dumps(manifest, indent=2), encoding="utf-8")

    def _write_archive(self, target: str, binary: bytes | None = None, extra=None):
        root_dir = f"clickhousectl-{target}-{self.tag}"
        archive_path = self.assets / f"{root_dir}.tar.gz"
        binary_data = self.binaries[target] if binary is None else binary
        with tarfile.open(archive_path, "w:gz") as tar:
            d = tarfile.TarInfo(root_dir)
            d.type = tarfile.DIRTYPE
            tar.addfile(d)
            for rel, payload in [("clickhousectl", binary_data), ("LICENSE", b"Apache 2.0\n")]:
                info = tarfile.TarInfo(f"{root_dir}/{rel}")
                info.size = len(payload)
                tar.addfile(info, io.BytesIO(payload))
            for item in extra or []:
                tar.addfile(*item)
        return archive_path

    def _write_checksums(self):
        lines = []
        for target, _, _, _ in mod.TARGETS:
            name = f"clickhousectl-{target}-{self.tag}.tar.gz"
            path = self.assets / name
            if path.exists():
                lines.append(f"{_sha256(path.read_bytes())}  {name}\n")
        (self.assets / "SHA256SUMS").write_text("".join(sorted(lines)), encoding="utf-8")

    def _write_all_archives(self):
        for target, _, _, _ in mod.TARGETS:
            self._write_archive(target)
        self._write_checksums()

    def test_repackages_all_four_platform_packages_preserving_exact_bytes_and_mode(self):
        packages = mod.build_npm_packages(self.assets, self.tag, self.out, root=self.repo)
        expected_names = {
            "clickhousectl-darwin-arm64",
            "clickhousectl-darwin-x64",
            "clickhousectl-linux-arm64",
            "clickhousectl-linux-x64",
        }
        self.assertEqual({p.name for p in packages}, expected_names)

        by_name = {p.name: p for p in packages}
        for target, pkg_name, os_name, cpu_name in mod.TARGETS:
            pkg_dir = by_name[pkg_name]
            bin_path = pkg_dir / "bin" / "clickhousectl"
            self.assertEqual(bin_path.read_bytes(), self.binaries[target])
            self.assertEqual(stat.S_IMODE(os.lstat(bin_path).st_mode), 0o755)
            self.assertEqual((pkg_dir / "LICENSE").read_bytes(), b"Apache 2.0\n")
            readme = (pkg_dir / "README.md").read_text(encoding="utf-8")
            self.assertIn(pkg_name, readme)
            self.assertIn("npm install -g clickhousectl", readme)

            manifest = json.loads((pkg_dir / "package.json").read_text(encoding="utf-8"))
            self.assertEqual(manifest["name"], pkg_name)
            self.assertEqual(manifest["version"], "1.2.3")
            self.assertEqual(manifest["os"], [os_name])
            self.assertEqual(manifest["cpu"], [cpu_name])
            self.assertEqual(manifest["license"], "Apache-2.0")
            self.assertEqual(
                manifest["repository"],
                {
                    "type": "git",
                    "url": "git+https://github.com/ClickHouse/clickhousectl.git",
                },
            )
            self.assertEqual(manifest["files"], ["bin/clickhousectl", "LICENSE", "README.md"])
            self.assertIs(manifest["preferUnplugged"], True)
            self.assertNotIn("bin", manifest)
            self.assertNotIn("scripts", manifest)

        # Deterministic output: a second run produces byte-identical files.
        out2 = self.root / "npm-packages-2"
        packages2 = mod.build_npm_packages(self.assets, self.tag, out2, root=self.repo)
        for p1, p2 in zip(sorted(packages), sorted(packages2)):
            for rel in ("bin/clickhousectl", "LICENSE", "README.md", "package.json"):
                self.assertEqual((p1 / rel).read_bytes(), (p2 / rel).read_bytes())

    def test_reads_real_repo_npm_manifest(self):
        manifest = json.loads((REPO_ROOT / "npm/package.json").read_text(encoding="utf-8"))
        meta = mod.read_npm_metadata(REPO_ROOT, manifest["version"])
        self.assertEqual(meta["license"], "Apache-2.0")
        self.assertIn("ClickHouse/clickhousectl", meta["repository"]["url"])

    def test_rejects_bad_tag_or_manifest_mismatch(self):
        with self.assertRaises(mod.PackageError):
            mod.build_npm_packages(self.assets, "1.2.3", self.out, root=self.repo)
        with self.assertRaises(mod.PackageError):
            mod.build_npm_packages(self.assets, "v9.9.9", self.out, root=self.repo)

        # Mismatched optionalDependencies version
        self._write_repo(
            "1.2.3",
            optional_deps={
                "clickhousectl-darwin-arm64": "1.2.2",
                "clickhousectl-darwin-x64": "1.2.3",
                "clickhousectl-linux-arm64": "1.2.3",
                "clickhousectl-linux-x64": "1.2.3",
            },
        )
        with self.assertRaises(mod.PackageError):
            mod.build_npm_packages(self.assets, self.tag, self.out, root=self.repo)

        # Missing optionalDependencies entry
        self._write_repo(
            "1.2.3",
            optional_deps={
                "clickhousectl-darwin-arm64": "1.2.3",
                "clickhousectl-darwin-x64": "1.2.3",
                "clickhousectl-linux-arm64": "1.2.3",
            },
        )
        with self.assertRaises(mod.PackageError):
            mod.build_npm_packages(self.assets, self.tag, self.out, root=self.repo)

        # Postinstall script still present
        self._write_repo("1.2.3", scripts={"postinstall": "node install.js"})
        with self.assertRaises(mod.PackageError):
            mod.build_npm_packages(self.assets, self.tag, self.out, root=self.repo)

    def test_rejects_checksum_mismatch_or_missing_archive(self):
        target = "aarch64-apple-darwin"
        self._write_archive(target, binary=b"tampered-bytes")
        with self.assertRaises(mod.PackageError):
            mod.build_npm_packages(self.assets, self.tag, self.out, root=self.repo)

        self._write_all_archives()
        (self.assets / f"clickhousectl-{target}-{self.tag}.tar.gz").unlink()
        with self.assertRaises(mod.PackageError):
            mod.build_npm_packages(self.assets, self.tag, self.out, root=self.repo)

    def test_rejects_unexpected_member_or_symlink_in_archive(self):
        target = "x86_64-apple-darwin"
        root_dir = f"clickhousectl-{target}-{self.tag}"
        extra = tarfile.TarInfo(f"{root_dir}/extra")
        extra.size = 1
        self._write_archive(target, extra=[(extra, io.BytesIO(b"x"))])
        self._write_checksums()
        with self.assertRaises(mod.PackageError):
            mod.build_npm_packages(self.assets, self.tag, self.out, root=self.repo)

        link = tarfile.TarInfo(f"{root_dir}/clickhousectl")
        link.type = tarfile.SYMTYPE
        link.linkname = "/etc/passwd"
        archive_path = self.assets / f"{root_dir}.tar.gz"
        with tarfile.open(archive_path, "w:gz") as tar:
            tar.addfile(link)
            lic = tarfile.TarInfo(f"{root_dir}/LICENSE")
            lic.size = 3
            tar.addfile(lic, io.BytesIO(b"lic"))
        self._write_checksums()
        with self.assertRaises(mod.PackageError):
            mod.build_npm_packages(self.assets, self.tag, self.out, root=self.repo)


    def test_accepts_windows_zip_entries_in_checksums_and_rejects_unknown_entries(self):
        existing = (self.assets / "SHA256SUMS").read_text(encoding="utf-8")
        windows_lines = "".join(
            f"{_sha256(target.encode())}  clickhousectl-{target}-{self.tag}.zip\n"
            for target in mod.OPTIONAL_WINDOWS_TARGETS
        )
        (self.assets / "SHA256SUMS").write_text(existing + windows_lines, encoding="utf-8")

        packages = mod.build_npm_packages(self.assets, self.tag, self.out, root=self.repo)
        self.assertEqual(
            {p.name for p in packages},
            {pkg_name for _, pkg_name, _, _ in mod.TARGETS},
        )

        # Any unexpected archive filename (wrong target, wrong tag, or extra file) must fail closed.
        for bad_name in (
            f"clickhousectl-x86_64-pc-windows-gnu-{self.tag}.zip",
            "clickhousectl-x86_64-pc-windows-msvc-v9.9.9.zip",
            f"clickhousectl-x86_64-pc-windows-msvc-{self.tag}.tar.gz",
            "unexpected.zip",
        ):
            with self.subTest(bad_name=bad_name):
                (self.assets / "SHA256SUMS").write_text(
                    existing + f"{'0' * 64}  {bad_name}\n", encoding="utf-8"
                )
                with self.assertRaises(mod.PackageError):
                    mod.build_npm_packages(self.assets, self.tag, self.out, root=self.repo)


class CheckPublishedNpmTest(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.pkg_name = "clickhousectl-linux-x64"
        self.tag = "v1.2.3"
        self.version = "1.2.3"
        self.commit = "a" * 40
        self.binary = b"\x7fELF-x86_64-musl-binary"
        self.staged = self.root / self.pkg_name
        (self.staged / "bin").mkdir(parents=True)
        (self.staged / "bin" / "clickhousectl").write_bytes(self.binary)
        os.chmod(self.staged / "bin" / "clickhousectl", 0o755)

    def _make_tarball(
        self,
        *,
        binary: bytes | None = None,
        bin_mode: int = 0o755,
        manifest_overrides: dict | None = None,
        extra_members: list | None = None,
    ) -> bytes:
        manifest = {
            "name": self.pkg_name,
            "version": self.version,
            "os": ["linux"],
            "cpu": ["x64"],
            "files": ["bin/clickhousectl", "LICENSE", "README.md"],
            "preferUnplugged": True,
        }
        if manifest_overrides:
            manifest.update(manifest_overrides)
        buf = io.BytesIO()
        with tarfile.open(fileobj=buf, mode="w:gz") as tar:
            files = [
                ("package/bin/clickhousectl", self.binary if binary is None else binary, bin_mode),
                ("package/package.json", json.dumps(manifest).encode("utf-8"), 0o644),
                ("package/LICENSE", b"Apache 2.0\n", 0o644),
                ("package/README.md", b"# clickhousectl-linux-x64\n", 0o644),
            ]
            for name, payload, mode in files:
                info = tarfile.TarInfo(name)
                info.size = len(payload)
                info.mode = mode
                tar.addfile(info, io.BytesIO(payload))
            for item in extra_members or []:
                tar.addfile(*item)
        return buf.getvalue()

    def _make_registry_fixture(
        self,
        *,
        tarball: bytes | None = None,
        version_overrides: dict | None = None,
        repository: str = "https://github.com/ClickHouse/clickhousectl",
        repository_id: str = "1150809931",
        owner_id: str = "54801242",
        workflow_path: str = ".github/workflows/release.yml",
        workflow_ref: str = "refs/tags/v1.2.3",
        git_commit: str | None = None,
        subject_sha512: str | None = None,
        include_attestations: bool = True,
    ):
        tar_bytes = self._make_tarball() if tarball is None else tarball
        sri, tar_sha512 = _sri_sha512(tar_bytes)
        att_url = f"https://registry.npmjs.org/-/npm/v1/attestations/{self.pkg_name}@{self.version}"
        tar_url = f"https://registry.npmjs.org/{self.pkg_name}/-/{self.pkg_name}-{self.version}.tgz"
        ver_url = f"https://registry.npmjs.org/{self.pkg_name}/{self.version}"

        version_doc = {
            "name": self.pkg_name,
            "version": self.version,
            "dist": {
                "integrity": sri,
                "tarball": tar_url,
            },
        }
        if include_attestations:
            version_doc["dist"]["attestations"] = {
                "url": att_url,
                "provenance": {"predicateType": mod.SLSA_PROVENANCE_PREDICATE_TYPE},
            }
        if version_overrides:
            version_doc.update(version_overrides)

        statement = {
            "_type": "https://in-toto.io/Statement/v1",
            "subject": [
                {
                    "name": f"pkg:npm/{self.pkg_name}@{self.version}",
                    "digest": {"sha512": tar_sha512 if subject_sha512 is None else subject_sha512},
                }
            ],
            "predicateType": mod.SLSA_PROVENANCE_PREDICATE_TYPE,
            "predicate": {
                "buildDefinition": {
                    "buildType": mod.GITHUB_ACTIONS_BUILD_TYPE,
                    "externalParameters": {
                        "workflow": {
                            "repository": repository,
                            "path": workflow_path,
                            "ref": workflow_ref,
                        }
                    },
                    "internalParameters": {
                        "github": {
                            "event_name": "push",
                            "repository_id": repository_id,
                            "repository_owner_id": owner_id,
                        }
                    },
                    "resolvedDependencies": [
                        {
                            "uri": f"git+{repository}@{workflow_ref}",
                            "digest": {"gitCommit": self.commit if git_commit is None else git_commit},
                        }
                    ],
                }
            },
        }
        payload_b64 = base64.b64encode(json.dumps(statement).encode("utf-8")).decode("ascii")
        att_doc = {
            "attestations": [
                {
                    "predicateType": mod.SLSA_PROVENANCE_PREDICATE_TYPE,
                    "bundle": {
                        "dsseEnvelope": {
                            "payloadType": mod.DSSE_IN_TOTO_PAYLOAD_TYPE,
                            "payload": payload_b64,
                        }
                    },
                }
            ]
        }

        responses = {
            ver_url: (200, json.dumps(version_doc).encode("utf-8")),
            att_url: (200, json.dumps(att_doc).encode("utf-8")),
            tar_url: (200, tar_bytes),
        }

        def fetch(url: str, _limit: int):
            if url not in responses:
                return 404, b""
            return responses[url]

        return fetch

    def test_returns_false_when_version_not_published(self):
        fetch = lambda _url, _limit: (404, b"")
        self.assertFalse(
            mod.check_published_platform_package(
                self.pkg_name, self.tag, self.staged, commit=self.commit, fetch=fetch
            )
        )

    def test_returns_true_for_verified_published_package(self):
        fetch = self._make_registry_fixture()
        self.assertTrue(
            mod.check_published_platform_package(
                self.pkg_name, self.tag, self.staged, commit=self.commit, fetch=fetch
            )
        )

    @unittest.skipUnless(shutil.which("npm"), "npm not available")
    def test_accepts_real_npm_pack_tarball(self):
        # Package a real directory with scripts/package-npm.py, pack with `npm pack`,
        # and verify _verify_published_tarball accepts npm's exact tarball layout.
        repo = self.root / "repo"
        assets = self.root / "assets"
        out = self.root / "out"
        (repo / "npm").mkdir(parents=True)
        assets.mkdir()
        (repo / "npm/package.json").write_text(
            json.dumps(
                {
                    "name": "clickhousectl",
                    "version": self.version,
                    "description": "The CLI for ClickHouse.",
                    "homepage": "https://github.com/ClickHouse/clickhousectl",
                    "repository": {
                        "type": "git",
                        "url": "git+https://github.com/ClickHouse/clickhousectl.git",
                    },
                    "license": "Apache-2.0",
                    "optionalDependencies": {pkg: self.version for _, pkg, _, _ in mod.TARGETS},
                }
            ),
            encoding="utf-8",
        )
        checksums = []
        for target, _, _, _ in mod.TARGETS:
            root_dir = f"clickhousectl-{target}-{self.tag}"
            archive = assets / f"{root_dir}.tar.gz"
            with tarfile.open(archive, "w:gz") as tar:
                for rel, payload in [("clickhousectl", self.binary), ("LICENSE", b"Apache 2.0\n")]:
                    info = tarfile.TarInfo(f"{root_dir}/{rel}")
                    info.size = len(payload)
                    tar.addfile(info, io.BytesIO(payload))
            checksums.append(f"{_sha256(archive.read_bytes())}  {archive.name}\n")
        (assets / "SHA256SUMS").write_text("".join(sorted(checksums)), encoding="utf-8")

        mod.build_npm_packages(assets, self.tag, out, root=repo)
        pack_dir = self.root / "packed"
        pack_dir.mkdir()
        subprocess.run(
            ["npm", "pack", "--pack-destination", str(pack_dir)],
            cwd=out / self.pkg_name,
            check=True,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
        )
        tarball_bytes = (pack_dir / f"{self.pkg_name}-{self.version}.tgz").read_bytes()
        fetch = self._make_registry_fixture(tarball=tarball_bytes)
        self.assertTrue(
            mod.check_published_platform_package(
                self.pkg_name, self.tag, out / self.pkg_name, commit=self.commit, fetch=fetch
            )
        )

    def test_rejects_missing_attestations_or_wrong_provenance(self):
        cases = [
            {"include_attestations": False},
            {"repository": "https://github.com/attacker/clickhousectl"},
            {"repository_id": "999999999"},
            {"owner_id": "888888888"},
            {"workflow_path": ".github/workflows/other.yml"},
            {"workflow_ref": "refs/tags/v9.9.9"},
            {"git_commit": "b" * 40},
            {"subject_sha512": "0" * 128},
        ]
        for kwargs in cases:
            with self.subTest(kwargs=kwargs):
                fetch = self._make_registry_fixture(**kwargs)
                with self.assertRaises(mod.PackageError):
                    mod.check_published_platform_package(
                        self.pkg_name, self.tag, self.staged, commit=self.commit, fetch=fetch
                    )

    def test_rejects_tampered_tarball_binary_or_scripts(self):
        # Different binary bytes
        fetch = self._make_registry_fixture(tarball=self._make_tarball(binary=b"evil-binary"))
        with self.assertRaises(mod.PackageError):
            mod.check_published_platform_package(
                self.pkg_name, self.tag, self.staged, commit=self.commit, fetch=fetch
            )

        # Non-executable binary mode
        fetch = self._make_registry_fixture(tarball=self._make_tarball(bin_mode=0o644))
        with self.assertRaises(mod.PackageError):
            mod.check_published_platform_package(
                self.pkg_name, self.tag, self.staged, commit=self.commit, fetch=fetch
            )

        # Postinstall script in tarball package.json
        fetch = self._make_registry_fixture(
            tarball=self._make_tarball(manifest_overrides={"scripts": {"postinstall": "evil"}})
        )
        with self.assertRaises(mod.PackageError):
            mod.check_published_platform_package(
                self.pkg_name, self.tag, self.staged, commit=self.commit, fetch=fetch
            )

        # Scripts in registry version metadata
        fetch = self._make_registry_fixture(version_overrides={"scripts": {"postinstall": "evil"}})
        with self.assertRaises(mod.PackageError):
            mod.check_published_platform_package(
                self.pkg_name, self.tag, self.staged, commit=self.commit, fetch=fetch
            )

        # Unexpected extra file in tarball
        extra = tarfile.TarInfo("package/extra.js")
        extra.size = 1
        fetch = self._make_registry_fixture(
            tarball=self._make_tarball(extra_members=[(extra, io.BytesIO(b"x"))])
        )
        with self.assertRaises(mod.PackageError):
            mod.check_published_platform_package(
                self.pkg_name, self.tag, self.staged, commit=self.commit, fetch=fetch
            )

        # Symlink in tarball
        link = tarfile.TarInfo("package/link")
        link.type = tarfile.SYMTYPE
        link.linkname = "/etc/passwd"
        fetch = self._make_registry_fixture(tarball=self._make_tarball(extra_members=[(link,)]))
        with self.assertRaises(mod.PackageError):
            mod.check_published_platform_package(
                self.pkg_name, self.tag, self.staged, commit=self.commit, fetch=fetch
            )

    def test_rejects_registry_error_or_untrusted_tarball_url(self):
        fetch_500 = lambda _url, _limit: (500, b"boom")
        with self.assertRaises(mod.PackageError):
            mod.check_published_platform_package(
                self.pkg_name, self.tag, self.staged, commit=self.commit, fetch=fetch_500
            )

        tar_bytes = self._make_tarball()
        sri, _ = _sri_sha512(tar_bytes)
        bad_doc = {
            "name": self.pkg_name,
            "version": self.version,
            "dist": {
                "integrity": sri,
                "tarball": "https://evil.example/pkg.tgz",
                "attestations": {
                    "url": f"https://registry.npmjs.org/-/npm/v1/attestations/{self.pkg_name}@{self.version}",
                    "provenance": {"predicateType": mod.SLSA_PROVENANCE_PREDICATE_TYPE},
                },
            },
        }
        fetch_bad = lambda _url, _limit: (200, json.dumps(bad_doc).encode("utf-8"))
        with self.assertRaises(mod.PackageError):
            mod.check_published_platform_package(
                self.pkg_name, self.tag, self.staged, commit=self.commit, fetch=fetch_bad
            )

    def test_cli_exit_codes_for_check_published(self):
        argv = [
            "--check-published",
            self.pkg_name,
            "--tag",
            self.tag,
            "--staged",
            str(self.staged),
            "--commit",
            self.commit,
        ]
        with mock.patch.object(mod, "check_published_platform_package", return_value=True):
            self.assertEqual(mod.main(argv), 0)
        with mock.patch.object(mod, "check_published_platform_package", return_value=False):
            self.assertEqual(mod.main(argv), mod.EXIT_NOT_PUBLISHED)
        with mock.patch.object(
            mod, "check_published_platform_package", side_effect=mod.PackageError("untrusted")
        ):
            self.assertEqual(mod.main(argv), 1)


if __name__ == "__main__":
    unittest.main()

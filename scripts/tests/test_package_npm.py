import hashlib
import importlib.util
import io
import json
import os
from pathlib import Path
import stat
import tarfile
import tempfile
import unittest

REPO_ROOT = Path(__file__).resolve().parents[2]
SCRIPT = REPO_ROOT / "scripts" / "package-npm.py"
SPEC = importlib.util.spec_from_file_location("package_npm", SCRIPT)
mod = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(mod)


def _sha256(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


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


if __name__ == "__main__":
    unittest.main()

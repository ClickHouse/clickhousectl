import hashlib
import importlib.util
import io
from pathlib import Path
import stat
import tarfile
import tempfile
import unittest
import zipfile

REPO_ROOT = Path(__file__).resolve().parents[2]
SCRIPT = REPO_ROOT / "scripts" / "package-wheels.py"
SPEC = importlib.util.spec_from_file_location("package_wheels", SCRIPT)
mod = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(mod)


def _sha256(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


class PackageWheelsTest(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.repo = self.root / "repo"
        self.assets = self.root / "assets"
        self.out = self.root / "wheels"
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

    def _write_repo(self, version: str):
        (self.repo / "crates/clickhousectl").mkdir(parents=True, exist_ok=True)
        (self.repo / "pypi").mkdir(parents=True, exist_ok=True)
        (self.repo / "Cargo.toml").write_text(
            '[workspace.package]\n'
            'license = "Apache-2.0"\n'
            'homepage = "https://github.com/ClickHouse/clickhousectl"\n'
            'repository = "https://github.com/ClickHouse/clickhousectl"\n',
            encoding="utf-8",
        )
        (self.repo / "crates/clickhousectl/Cargo.toml").write_text(
            "[package]\n"
            'name = "clickhousectl"\n'
            f'version = "{version}"\n'
            'description = "The CLI for ClickHouse and Postgres: local and cloud."\n'
            "license.workspace = true\n"
            "homepage.workspace = true\n"
            "repository.workspace = true\n",
            encoding="utf-8",
        )
        (self.repo / "pypi/pyproject.toml").write_text(
            "[project]\n"
            'name = "clickhousectl"\n'
            'requires-python = ">=3.9"\n'
            'keywords = ["clickhouse", "cli"]\n'
            'classifiers = ["Environment :: Console"]\n',
            encoding="utf-8",
        )
        (self.repo / "README.md").write_text("# clickhousectl\n\nTest README.\n", encoding="utf-8")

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
        for target, _ in mod.TARGETS:
            name = f"clickhousectl-{target}-{self.tag}.tar.gz"
            path = self.assets / name
            if path.exists():
                lines.append(f"{_sha256(path.read_bytes())}  {name}\n")
        (self.assets / "SHA256SUMS").write_text("".join(sorted(lines)), encoding="utf-8")

    def _write_all_archives(self):
        for target, _ in mod.TARGETS:
            self._write_archive(target)
        self._write_checksums()

    def test_repackages_all_four_wheels_preserving_exact_binary_bytes(self):
        wheels = mod.build_wheels(self.assets, self.tag, self.out, root=self.repo)
        expected_names = {
            "clickhousectl-1.2.3-py3-none-macosx_11_0_arm64.whl",
            "clickhousectl-1.2.3-py3-none-macosx_10_12_x86_64.whl",
            "clickhousectl-1.2.3-py3-none-manylinux_2_17_aarch64.manylinux2014_aarch64.musllinux_1_1_aarch64.whl",
            "clickhousectl-1.2.3-py3-none-manylinux_2_17_x86_64.manylinux2014_x86_64.musllinux_1_1_x86_64.whl",
        }
        self.assertEqual({w.name for w in wheels}, expected_names)

        by_name = {w.name: w for w in wheels}
        for target, tags in mod.TARGETS:
            wheel = by_name[f"clickhousectl-1.2.3-py3-none-{'.'.join(tags)}.whl"]
            with zipfile.ZipFile(wheel, "r") as zf:
                script_info = zf.getinfo("clickhousectl-1.2.3.data/scripts/clickhousectl")
                self.assertEqual(script_info.create_system, 3)
                self.assertEqual(stat.S_IMODE(script_info.external_attr >> 16), 0o755)
                self.assertEqual(zf.read(script_info), self.binaries[target])
                self.assertEqual(zf.read("clickhousectl-1.2.3.dist-info/LICENSE"), b"Apache 2.0\n")

                wheel_meta = zf.read("clickhousectl-1.2.3.dist-info/WHEEL").decode("utf-8")
                self.assertIn("Root-Is-Purelib: false\n", wheel_meta)
                for plat in tags:
                    self.assertIn(f"Tag: py3-none-{plat}\n", wheel_meta)

                metadata = zf.read("clickhousectl-1.2.3.dist-info/METADATA").decode("utf-8")
                self.assertIn("Name: clickhousectl\n", metadata)
                self.assertIn("Version: 1.2.3\n", metadata)
                self.assertIn("Requires-Python: >=3.9\n", metadata)
                self.assertIn("Keywords: clickhouse,cli\n", metadata)
                self.assertIn("Classifier: Environment :: Console\n", metadata)
                self.assertIn("# clickhousectl\n\nTest README.\n", metadata)

        # Deterministic output: a second run produces byte-identical wheels.
        out2 = self.root / "wheels2"
        wheels2 = mod.build_wheels(self.assets, self.tag, out2, root=self.repo)
        for w1, w2 in zip(sorted(wheels), sorted(wheels2)):
            self.assertEqual(w1.read_bytes(), w2.read_bytes())

    def test_reads_real_repo_metadata(self):
        # Smoke-test parsing the real repository Cargo.toml and pypi/pyproject.toml.
        crate_version = mod.tomllib.loads(
            (REPO_ROOT / "crates/clickhousectl/Cargo.toml").read_text(encoding="utf-8")
        )["package"]["version"]
        metadata = mod.read_metadata(REPO_ROOT, crate_version)
        self.assertIn(f"Version: {crate_version}\n", metadata)
        self.assertIn("License: Apache-2.0\n", metadata)
        self.assertIn("Requires-Python: >=3.9\n", metadata)

    def test_rejects_bad_tag_or_version_mismatch(self):
        with self.assertRaises(mod.PackageError):
            mod.build_wheels(self.assets, "1.2.3", self.out, root=self.repo)
        with self.assertRaises(mod.PackageError):
            mod.build_wheels(self.assets, "v9.9.9", self.out, root=self.repo)

    def test_rejects_checksum_mismatch_or_missing_archive(self):
        target = "aarch64-apple-darwin"
        self._write_archive(target, binary=b"tampered-bytes")
        with self.assertRaises(mod.PackageError):
            mod.build_wheels(self.assets, self.tag, self.out, root=self.repo)

        self._write_all_archives()
        (self.assets / f"clickhousectl-{target}-{self.tag}.tar.gz").unlink()
        with self.assertRaises(mod.PackageError):
            mod.build_wheels(self.assets, self.tag, self.out, root=self.repo)

    def test_rejects_unexpected_member_or_symlink_in_archive(self):
        target = "x86_64-apple-darwin"
        root_dir = f"clickhousectl-{target}-{self.tag}"
        extra = tarfile.TarInfo(f"{root_dir}/extra")
        extra.size = 1
        self._write_archive(target, extra=[(extra, io.BytesIO(b"x"))])
        self._write_checksums()
        with self.assertRaises(mod.PackageError):
            mod.build_wheels(self.assets, self.tag, self.out, root=self.repo)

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
            mod.build_wheels(self.assets, self.tag, self.out, root=self.repo)


    def test_accepts_windows_zip_entries_in_checksums_and_rejects_unknown_entries(self):
        existing = (self.assets / "SHA256SUMS").read_text(encoding="utf-8")
        windows_lines = "".join(
            f"{_sha256(target.encode())}  clickhousectl-{target}-{self.tag}.zip\n"
            for target in mod.OPTIONAL_WINDOWS_TARGETS
        )
        (self.assets / "SHA256SUMS").write_text(existing + windows_lines, encoding="utf-8")

        wheels = mod.build_wheels(self.assets, self.tag, self.out, root=self.repo)
        self.assertEqual(len(wheels), len(mod.TARGETS))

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
                    mod.build_wheels(self.assets, self.tag, self.out, root=self.repo)


if __name__ == "__main__":
    unittest.main()

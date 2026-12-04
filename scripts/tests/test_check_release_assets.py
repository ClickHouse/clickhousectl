import hashlib
import importlib.util
import io
import json
from pathlib import Path
import stat
import struct
import subprocess
import sys
import tarfile
import tempfile
import types
import unittest
import warnings
import zipfile

SCRIPT = Path(__file__).resolve().parents[1] / "check-release-assets.py"
spec = importlib.util.spec_from_file_location("check_release_assets", SCRIPT)
gate = importlib.util.module_from_spec(spec)
spec.loader.exec_module(gate)


def sha(data):
    return hashlib.sha256(data).hexdigest()


class ReleaseAssetsTest(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.bundle = self.root / "bundle"
        self.bundle.mkdir()
        self.archives = self.root / "archives"
        self.archives.mkdir()
        self.source = {"repository_id": 1150809931, "sha": "a" * 40, "run_id": 12, "run_attempt": 2}
        self.signer = {"repository_id": 1464494971, "sha": "b" * 40, "run_id": 13, "run_attempt": 1}
        self.binaries = {"arm64": b"arm binary", "x86_64": b"intel binary"}
        self.manifest = {"schema": 1, "version": "1.2.3", "source": self.source,
                         "signer": self.signer, "binaries": {a: sha(b) for a, b in self.binaries.items()}}
        self.ref = "refs/tags/v1.2.3"
        self.write_json(self.bundle / "manifest.json", self.manifest)
        self.manifest_sha = sha((self.bundle / "manifest.json").read_bytes())
        self.write_json(self.bundle / "notarization.json", {"schema": 1, "submission_id": "12345678-1234-1234-1234-123456789abc", "status": "Accepted", "manifest_sha256": self.manifest_sha})
        for arch, binary in self.binaries.items():
            (self.bundle / arch).write_bytes(binary)
            self.write_json(self.bundle / f"{arch}-receipt.json", {"schema": 1, "arch": arch, "macos": "15.5", "manifest_sha256": self.manifest_sha, "source": self.source, "signer": self.signer, "binary_sha256": sha(binary), "leaf_sha256": "c" * 64, "gatekeeper": "Notarized Developer ID", "version": "1.2.3"})
        self.args = types.SimpleNamespace(directory=self.bundle, manifest_sha256=self.manifest_sha,
                                          source_sha="a" * 40, signer_sha="b" * 40, leaf_sha256="c" * 64,
                                          ref=self.ref, run_id="12", receipt_run_attempt="2")

    def write_json(self, path, value):
        path.write_text(json.dumps(value), encoding="utf-8")

    def archive(self, target, binary=None, extra=None):
        root = f"clickhousectl-{target}-v1.2.3"
        path = self.archives / f"{root}.tar.gz"
        if binary is None:
            binary = self.binaries["arm64" if target.startswith("aarch64") else "x86_64"]
        with tarfile.open(path, "w:gz") as tar:
            directory = tarfile.TarInfo(root + "/")
            directory.type = tarfile.DIRTYPE
            tar.addfile(directory)
            for name, data in [("clickhousectl", binary), ("LICENSE", b"license")] + (extra or []):
                member = tarfile.TarInfo(root + "/" + name)
                member.size = len(data)
                tar.addfile(member, io.BytesIO(data))
        return path

    def zip_archive(self, target, binary=b"windows binary", license_data=b"license",
                    extra=None, include_dir=False, dir_entries=None):
        root = f"clickhousectl-{target}-v1.2.3"
        path = self.archives / f"{root}.zip"
        with warnings.catch_warnings(), zipfile.ZipFile(path, "w", compression=zipfile.ZIP_DEFLATED) as zf:
            warnings.filterwarnings("ignore", "Duplicate name:", UserWarning)
            if include_dir:
                zf.writestr(root + "/", b"")
            for dir_entry in (dir_entries or []):
                zf.writestr(dir_entry, b"")
            entries = []
            if binary is not None:
                entries.append((f"{root}/clickhousectl.exe", binary, 0))
            if license_data is not None:
                entries.append((f"{root}/LICENSE", license_data, 0))
            for item in (extra or []):
                if len(item) == 2:
                    name, data = item
                    ext_attr = 0
                else:
                    name, data, ext_attr = item
                entries.append((name, data, ext_attr))
            for name, data, ext_attr in entries:
                info = zipfile.ZipInfo(name)
                if ext_attr:
                    info.external_attr = ext_attr
                zf.writestr(info, data)
        return path

    def patch_zip_member(self, path, name, central_offset, local_offset, fmt, value):
        """Overwrite a header field of `name` in the central directory and, when
        `local_offset` is given, in its local file header."""
        raw = bytearray(path.read_bytes())
        encoded = name.encode()
        patched = 0
        at = raw.find(b"PK\x01\x02")
        while at != -1:
            name_length = struct.unpack_from("<H", raw, at + 28)[0]
            if raw[at + 46:at + 46 + name_length] == encoded:
                struct.pack_into(fmt, raw, at + central_offset, value)
                if local_offset is not None:
                    local = struct.unpack_from("<I", raw, at + 42)[0]
                    struct.pack_into(fmt, raw, local + local_offset, value)
                patched += 1
            at = raw.find(b"PK\x01\x02", at + 4)
        self.assertEqual(patched, 1)
        path.write_bytes(bytes(raw))

    def all_archives(self):
        for target in gate.UNIX_TARGETS:
            self.archive(target)
        for target in gate.WINDOWS_TARGETS:
            self.zip_archive(target)
        return types.SimpleNamespace(directory=self.archives, ref=self.ref, manifest=self.bundle / "manifest.json")

    def write_checksums(self):
        entries = sorted(p for p in self.archives.iterdir() if p.name != "SHA256SUMS")
        (self.archives / "SHA256SUMS").write_text("".join(f"{sha(p.read_bytes())}  {p.name}\n" for p in entries))

    def test_valid_bundle(self):
        gate.verify_macos(self.args)

    def test_pins_and_identity(self):
        for field, value in [("manifest_sha256", "0" * 64), ("source_sha", "0" * 40),
                             ("signer_sha", "0" * 40), ("leaf_sha256", "0" * 64),
                             ("run_id", "13"), ("receipt_run_attempt", "1"), ("ref", "refs/tags/v1.2.4")]:
            with self.subTest(field=field):
                args = types.SimpleNamespace(**vars(self.args))
                setattr(args, field, value)
                with self.assertRaises(gate.Rejected):
                    gate.verify_macos(args)

    def test_receipt_binding_and_notarization(self):
        path = self.bundle / "arm64-receipt.json"
        original = json.loads(path.read_text())
        for field, value in [("arch", "x86_64"), ("binary_sha256", "0" * 64),
                             ("leaf_sha256", "0" * 64), ("gatekeeper", "accepted"),
                             ("source", {**self.source, "run_attempt": 1}), ("schema", True)]:
            with self.subTest(field=field):
                self.write_json(path, {**original, field: value})
                with self.assertRaises(gate.Rejected):
                    gate.verify_macos(self.args)
        self.write_json(path, original)
        self.write_json(self.bundle / "notarization.json", {"schema": 1, "submission_id": "12345678-1234-1234-1234-123456789abc", "status": "Rejected", "manifest_sha256": self.manifest_sha})
        with self.assertRaises(gate.Rejected):
            gate.verify_macos(self.args)

    def test_binary_and_inventory_tampering(self):
        (self.bundle / "arm64").write_bytes(b"changed")
        with self.assertRaises(gate.Rejected):
            gate.verify_macos(self.args)
        (self.bundle / "arm64").write_bytes(self.binaries["arm64"])
        (self.bundle / "extra").write_bytes(b"x")
        with self.assertRaises(gate.Rejected):
            gate.verify_macos(self.args)

    def test_duplicate_manifest_key(self):
        path = self.bundle / "manifest.json"
        path.write_text('{"schema":1,"schema":1}')
        self.args.manifest_sha256 = sha(path.read_bytes())
        with self.assertRaises(gate.Rejected):
            gate.verify_macos(self.args)

    def test_valid_archives_and_checksums(self):
        args = self.all_archives()
        self.assertEqual(len(list(self.archives.iterdir())), 6)
        gate.verify_archives(args)
        self.write_checksums()
        gate.verify_archives(args)
        (self.archives / "SHA256SUMS").write_text("0" * 64 + "  invalid\n")
        with self.assertRaises(gate.Rejected):
            gate.verify_archives(args)

    def test_archive_swaps_and_extra_members(self):
        args = self.all_archives()
        target = "aarch64-apple-darwin"
        self.archive(target, self.binaries["x86_64"])
        with self.assertRaises(gate.Rejected):
            gate.verify_archives(args)
        self.archive(target, extra=[("../evil", b"x")])
        with self.assertRaises(gate.Rejected):
            gate.verify_archives(args)
        self.archive(target, extra=[("clickhousectl", b"duplicate")])
        with self.assertRaises(gate.Rejected):
            gate.verify_archives(args)

    def test_archive_inventory(self):
        args = self.all_archives()
        next(self.archives.iterdir()).unlink()
        with self.assertRaises(gate.Rejected):
            gate.verify_archives(args)
        self.all_archives()
        (self.archives / "extra").write_bytes(b"x")
        with self.assertRaises(gate.Rejected):
            gate.verify_archives(args)

    def test_windows_zip_missing(self):
        args = self.all_archives()
        (self.archives / "clickhousectl-x86_64-pc-windows-msvc-v1.2.3.zip").unlink()
        with self.assertRaises(gate.Rejected):
            gate.verify_archives(args)

    def test_windows_zip_root_dir_entry(self):
        args = self.all_archives()
        target = "x86_64-pc-windows-msvc"
        root = f"clickhousectl-{target}-v1.2.3"
        self.zip_archive(target, include_dir=True)
        gate.verify_archives(args)

        self.zip_archive(target, dir_entries=[f"{root}/", f"{root}/"])
        with self.assertRaises(gate.Rejected):
            gate.verify_archives(args)

        self.zip_archive(target, dir_entries=[f"{root}/sub/"])
        with self.assertRaises(gate.Rejected):
            gate.verify_archives(args)

    def test_windows_zip_unexpected_and_missing_members(self):
        args = self.all_archives()
        target = "aarch64-pc-windows-msvc"
        root = f"clickhousectl-{target}-v1.2.3"

        self.zip_archive(target, extra=[(f"{root}/../evil", b"x")])
        with self.assertRaises(gate.Rejected):
            gate.verify_archives(args)

        self.zip_archive(target, extra=[(f"{root}/extra.txt", b"x")])
        with self.assertRaises(gate.Rejected):
            gate.verify_archives(args)

        self.zip_archive(target, license_data=None)
        with self.assertRaises(gate.Rejected):
            gate.verify_archives(args)

        self.zip_archive(target, binary=b"")
        with self.assertRaises(gate.Rejected):
            gate.verify_archives(args)

    def test_windows_zip_duplicate_member(self):
        args = self.all_archives()
        target = "x86_64-pc-windows-msvc"
        root = f"clickhousectl-{target}-v1.2.3"
        self.zip_archive(target, extra=[(f"{root}/clickhousectl.exe", b"duplicate")])
        with self.assertRaises(gate.Rejected):
            gate.verify_archives(args)

    def test_windows_zip_symlink_rejected(self):
        args = self.all_archives()
        target = "x86_64-pc-windows-msvc"
        root = f"clickhousectl-{target}-v1.2.3"
        symlink_attr = (stat.S_IFLNK | 0o777) << 16

        self.zip_archive(target, binary=None, extra=[(f"{root}/clickhousectl.exe", b"/etc/passwd", symlink_attr)])
        with self.assertRaises(gate.Rejected):
            gate.verify_archives(args)

        self.zip_archive(target, extra=[(f"{root}/", b"target", symlink_attr)])
        with self.assertRaises(gate.Rejected):
            gate.verify_archives(args)

    def test_windows_zip_encrypted_member_rejected(self):
        args = self.all_archives()
        target = "x86_64-pc-windows-msvc"
        path = self.zip_archive(target)
        # General purpose bit 0 marks the member as encrypted.
        self.patch_zip_member(path, f"clickhousectl-{target}-v1.2.3/LICENSE", 8, 6, "<H", 0x1)
        with self.assertRaises(gate.Rejected):
            gate.verify_archives(args)

    def test_windows_zip_dos_directory_attribute_rejected(self):
        args = self.all_archives()
        target = "aarch64-pc-windows-msvc"
        # A file-named member flagged FILE_ATTRIBUTE_DIRECTORY in its DOS attributes.
        self.zip_archive(target, license_data=None,
                         extra=[(f"clickhousectl-{target}-v1.2.3/LICENSE", b"license", 0x10)])
        with self.assertRaises(gate.Rejected):
            gate.verify_archives(args)

    def test_windows_zip_declared_size_must_match_contents(self):
        args = self.all_archives()
        target = "x86_64-pc-windows-msvc"
        path = self.zip_archive(target)
        # Declare more bytes than the member holds; its CRC still matches.
        self.patch_zip_member(path, f"clickhousectl-{target}-v1.2.3/clickhousectl.exe", 24, None, "<I",
                              len(b"windows binary") + 1)
        with self.assertRaises(gate.Rejected):
            gate.verify_archives(args)

    def test_windows_zip_corrupt_rejected_cleanly(self):
        args = self.all_archives()
        bad_zip = self.archives / "clickhousectl-x86_64-pc-windows-msvc-v1.2.3.zip"
        bad_zip.write_bytes(b"not a zip file")
        with self.assertRaises(zipfile.BadZipFile):
            gate.verify_archives(args)
        result = subprocess.run(
            [sys.executable, str(SCRIPT), "verify-archives",
             "--directory", str(self.archives),
             "--ref", self.ref,
             "--manifest", str(self.bundle / "manifest.json")],
            capture_output=True, text=True, timeout=10,
        )
        self.assertEqual(result.returncode, 1)
        self.assertNotIn("Traceback", result.stderr)

    def test_windows_zip_checksum_mismatch(self):
        args = self.all_archives()
        self.write_checksums()
        gate.verify_archives(args)
        sums_path = self.archives / "SHA256SUMS"
        lines = sums_path.read_text().splitlines()
        tampered = []
        for line in lines:
            if line.endswith("clickhousectl-x86_64-pc-windows-msvc-v1.2.3.zip"):
                tampered.append("0" * 64 + "  clickhousectl-x86_64-pc-windows-msvc-v1.2.3.zip")
            else:
                tampered.append(line)
        sums_path.write_text("\n".join(tampered) + "\n")
        with self.assertRaises(gate.Rejected):
            gate.verify_archives(args)


if __name__ == "__main__":
    unittest.main()

from pathlib import Path
import struct
import subprocess
import tempfile
import unittest

SCRIPT = Path(__file__).resolve().parents[1] / "check-pe-imports.sh"

SECTION_RVA = 0x1000
SECTION_OFFSET = 0x400
SECTION_SIZE = 0x400


def pe_image(imports=(), delayed=(), pe32_plus=True):
    """A minimal PE image with one section holding the (delay-)import tables."""
    body = bytearray(SECTION_SIZE)
    cursor = 0x200

    def name_rva(name):
        nonlocal cursor
        rva = SECTION_RVA + cursor
        encoded = name.encode() + b"\0"
        body[cursor:cursor + len(encoded)] = encoded
        cursor += len(encoded)
        return rva

    import_rva = SECTION_RVA
    for i, name in enumerate(imports):
        struct.pack_into("<5I", body, i * 20, 0x1100, 0, 0, name_rva(name), 0x1180)
    delay_rva = SECTION_RVA + 0x100
    for i, name in enumerate(delayed):
        struct.pack_into("<8I", body, 0x100 + i * 32, 1, name_rva(name), 0, 0, 0, 0, 0, 0)

    directories = [(0, 0)] * 16
    if imports:
        directories[1] = (import_rva, (len(imports) + 1) * 20)
    if delayed:
        directories[13] = (delay_rva, (len(delayed) + 1) * 32)
    data_directories = b"".join(struct.pack("<II", *d) for d in directories)

    fixed = 112 if pe32_plus else 96
    optional = bytearray(fixed)
    struct.pack_into("<H", optional, 0, 0x20B if pe32_plus else 0x10B)
    struct.pack_into("<I", optional, fixed - 4, len(directories))
    optional += data_directories

    pe_offset = 0x80
    coff = struct.pack("<HHIIIHH", 0x8664, 1, 0, 0, 0, len(optional), 0x22)
    section = struct.pack("<8sIIIIIIHHI", b".idata", SECTION_SIZE, SECTION_RVA, SECTION_SIZE,
                          SECTION_OFFSET, 0, 0, 0, 0, 0xC0000040)

    image = bytearray(SECTION_OFFSET)
    image[0:2] = b"MZ"
    struct.pack_into("<I", image, 0x3C, pe_offset)
    headers = b"PE\0\0" + coff + bytes(optional) + section
    image[pe_offset:pe_offset + len(headers)] = headers
    return bytes(image + body)


class CheckPeImportsTest(unittest.TestCase):
    def run_check(self, data):
        with tempfile.TemporaryDirectory() as temporary:
            path = Path(temporary) / "clickhousectl.exe"
            path.write_bytes(data)
            return subprocess.run(["bash", str(SCRIPT), str(path)], capture_output=True, text=True, timeout=30)

    def test_system_imports_pass_and_are_listed(self):
        for pe32_plus in (True, False):
            with self.subTest(pe32_plus=pe32_plus):
                result = self.run_check(pe_image(["KERNEL32.dll", "ntdll.dll"], ["bcrypt.dll"], pe32_plus))
                self.assertEqual(result.returncode, 0, result.stderr)
                self.assertEqual(result.stdout.split(), ["KERNEL32.dll", "ntdll.dll", "bcrypt.dll"])

    def test_redistributable_imports_fail(self):
        for imports, delayed in [(["KERNEL32.dll", "VCRUNTIME140.dll"], []),
                                 (["KERNEL32.dll", "vcruntime140_1.dll"], []),
                                 (["KERNEL32.dll", "MSVCP140.dll"], []),
                                 (["KERNEL32.dll", "CONCRT140.dll"], []),
                                 (["KERNEL32.dll", "VCOMP140.dll"], []),
                                 (["KERNEL32.dll", "ucrtbased.dll"], []),
                                 (["KERNEL32.dll"], ["VCRUNTIME140.dll"])]:
            with self.subTest(imports=imports, delayed=delayed):
                result = self.run_check(pe_image(imports, delayed))
                self.assertEqual(result.returncode, 1, result.stderr)

    def test_unreadable_images_fail(self):
        image = pe_image(["KERNEL32.dll"])
        # Truncated inside section table (headers end at 0x80 + 4 + 20 + 240 + 40 = 0x1B0).
        truncated_section = image[:0x190]
        # Valid first import descriptor (at 0x400..0x414) followed by a truncated second descriptor.
        truncated_second_import = image[:SECTION_OFFSET + 25]
        # Valid regular import, truncated inside the delay-import descriptor (starts at 0x500).
        with_delay = pe_image(["KERNEL32.dll"], ["bcrypt.dll"])
        truncated_delay = with_delay[:SECTION_OFFSET + 0x100 + 16]
        for label, data in [
            ("empty", b""),
            ("non-pe", b"not a PE file"),
            ("short-header", image[:0x100]),
            ("no-imports", pe_image()),
            ("truncated-section-table", truncated_section),
            ("truncated-second-import", truncated_second_import),
            ("truncated-delay-import", truncated_delay),
        ]:
            with self.subTest(case=label):
                result = self.run_check(data)
                self.assertEqual(result.returncode, 2, f"{label}: {result.stderr}")


if __name__ == "__main__":
    unittest.main()

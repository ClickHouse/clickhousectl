import hashlib
import importlib.util
import json
import os
from pathlib import Path
import shlex
import shutil
import stat
import subprocess
import sys
import tempfile
import unittest
import urllib.error

REPO_ROOT = Path(__file__).resolve().parents[2]
SCRIPT = REPO_ROOT / "scripts" / "update-homebrew-cask.py"
TEMPLATE = REPO_ROOT / "homebrew" / "clickhousectl.rb.tmpl"
SPEC = importlib.util.spec_from_file_location("update_homebrew_cask", SCRIPT)
mod = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(mod)


def _sha256(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


class UpdateHomebrewCaskTest(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.assets = self.root / "assets"
        self.assets.mkdir()
        self.cargo_toml = self.root / "Cargo.toml"
        self.tag = "v1.2.3"
        self.version = "1.2.3"
        self._write_cargo_toml(self.version)
        self.digests = {
            "aarch64-apple-darwin": _sha256(b"darwin-arm64-archive"),
            "x86_64-apple-darwin": _sha256(b"darwin-x86_64-archive"),
            "aarch64-unknown-linux-musl": _sha256(b"linux-arm64-archive"),
            "x86_64-unknown-linux-musl": _sha256(b"linux-x86_64-archive"),
        }
        self._write_checksums()

    def _write_cargo_toml(self, version: str):
        self.cargo_toml.write_text(
            '[package]\nname = "clickhousectl"\n' f'version = "{version}"\n',
            encoding="utf-8",
        )

    def _write_checksums(self, lines: list[str] | None = None):
        if lines is None:
            lines = [
                f"{digest}  clickhousectl-{target}-{self.tag}.tar.gz\n"
                for target, digest in sorted(self.digests.items())
            ]
        (self.assets / "SHA256SUMS").write_text("".join(lines), encoding="utf-8")

    def _make_fake_git(self, *, unchanged: bool = False, push_exit: int = 0) -> tuple[Path, Path]:
        """Create a fake git executable that records invocations and SSH settings."""
        record_path = self.root / "git_records.jsonl"
        fake_git = self.root / "fake-git"
        script = f"""#!{shlex.quote(sys.executable)}
import json, os, shlex, stat, sys
from pathlib import Path

record_path = Path({str(record_path)!r})
args = sys.argv[1:]
ssh_cmd = os.environ.get("GIT_SSH_COMMAND", "")
entry = {{
    "args": args,
    "ssh_cmd": ssh_cmd,
    "author_name": os.environ.get("GIT_AUTHOR_NAME"),
    "author_email": os.environ.get("GIT_AUTHOR_EMAIL"),
    "committer_name": os.environ.get("GIT_COMMITTER_NAME"),
    "committer_email": os.environ.get("GIT_COMMITTER_EMAIL"),
    "terminal_prompt": os.environ.get("GIT_TERMINAL_PROMPT"),
}}

tokens = shlex.split(ssh_cmd)
for i, tok in enumerate(tokens):
    if tok == "-i" and i + 1 < len(tokens):
        key_path = Path(tokens[i + 1])
        entry["key_path"] = str(key_path)
        entry["key_mode"] = stat.S_IMODE(os.lstat(key_path).st_mode)
        entry["key_content"] = key_path.read_text(encoding="utf-8")
    elif tok.startswith("UserKnownHostsFile="):
        kh_path = Path(tok.split("=", 1)[1])
        entry["known_hosts_path"] = str(kh_path)
        entry["known_hosts_mode"] = stat.S_IMODE(os.lstat(kh_path).st_mode)
        entry["known_hosts_content"] = kh_path.read_text(encoding="utf-8")

with record_path.open("a", encoding="utf-8") as handle:
    handle.write(json.dumps(entry) + "\\n")

if args[:1] == ["clone"]:
    dest = Path(args[-1])
    (dest / "Casks").mkdir(parents=True, exist_ok=True)
    sys.exit(0)
if "diff" in args and "--cached" in args and "--quiet" in args:
    sys.exit(0 if {unchanged!r} else 1)
if "push" in args:
    if {push_exit!r} != 0:
        print("remote: permission denied", file=sys.stderr)
    sys.exit({push_exit!r})
sys.exit(0)
"""
        fake_git.write_text(script, encoding="utf-8")
        fake_git.chmod(0o755)
        return fake_git, record_path

    def test_renders_valid_ruby_cask_with_all_four_digests_and_no_placeholders(self):
        out_path = self.root / "Casks" / "clickhousectl.rb"
        rendered = mod.update_homebrew_cask(
            assets_dir=self.assets,
            tag=self.tag,
            template_path=TEMPLATE,
            cargo_toml=self.cargo_toml,
            out_path=out_path,
        )
        self.assertEqual(out_path.read_text(encoding="utf-8"), rendered)
        self.assertNotIn("{{", rendered)
        self.assertNotIn("}}", rendered)
        self.assertIn('version "1.2.3"', rendered)
        for digest in self.digests.values():
            self.assertIn(f'"{digest}"', rendered)
        self.assertIn('binary "clickhousectl-#{arch}-#{os}-v#{version}/clickhousectl"', rendered)
        self.assertIn(
            'binary "clickhousectl-#{arch}-#{os}-v#{version}/clickhousectl", target: "chctl"',
            rendered,
        )

        ruby = shutil.which("ruby")
        if ruby is not None:
            res = subprocess.run([ruby, "-c", str(out_path)], capture_output=True, text=True)
            self.assertEqual(res.returncode, 0, res.stderr)

    def test_version_mismatch_stops_before_mirror_download_or_git_push(self):
        fake_git, record_path = self._make_fake_git()
        fetched = []

        def fetcher(url: str) -> str:
            fetched.append(url)
            return "0" * 64

        with self.assertRaises(mod.CaskUpdateError):
            mod.update_homebrew_cask(
                assets_dir=self.assets,
                tag="v9.9.9",
                template_path=TEMPLATE,
                cargo_toml=self.cargo_toml,
                do_verify_mirror=True,
                do_push=True,
                deploy_key="-----BEGIN OPENSSH PRIVATE KEY-----\nfake\n-----END OPENSSH PRIVATE KEY-----\n",
                fetcher=fetcher,
                sleep_fn=lambda _: None,
                git_bin=str(fake_git),
            )
        self.assertEqual(fetched, [])
        self.assertFalse(record_path.exists())

    def test_missing_deploy_key_with_push_stops_before_mirror_download_or_git(self):
        fake_git, record_path = self._make_fake_git()
        fetched = []

        def fetcher(url: str) -> str:
            fetched.append(url)
            return "0" * 64

        for empty_key in ("", "   \n"):
            with self.subTest(empty_key=empty_key):
                with self.assertRaises(mod.CaskUpdateError):
                    mod.update_homebrew_cask(
                        assets_dir=self.assets,
                        tag=self.tag,
                        template_path=TEMPLATE,
                        cargo_toml=self.cargo_toml,
                        do_verify_mirror=True,
                        do_push=True,
                        deploy_key=empty_key,
                        fetcher=fetcher,
                        sleep_fn=lambda _: None,
                        git_bin=str(fake_git),
                    )
        self.assertEqual(fetched, [])
        self.assertFalse(record_path.exists())

    def test_rejects_missing_duplicate_and_malformed_sha256sums(self):
        # Missing one target
        self._write_checksums(
            [
                f"{self.digests[t]}  clickhousectl-{t}-{self.tag}.tar.gz\n"
                for t in list(self.digests)[:3]
            ]
        )
        with self.assertRaises(mod.CaskUpdateError):
            mod.read_checksums(self.assets, self.tag)

        # Duplicate target
        dup = list(self.digests.items())
        self._write_checksums(
            [
                *(f"{d}  clickhousectl-{t}-{self.tag}.tar.gz\n" for t, d in dup),
                f"{dup[0][1]}  clickhousectl-{dup[0][0]}-{self.tag}.tar.gz\n",
            ]
        )
        with self.assertRaises(mod.CaskUpdateError):
            mod.read_checksums(self.assets, self.tag)

        # Malformed digest (uppercase / too short)
        bad = list(self.digests.items())
        self._write_checksums(
            [
                f"{bad[0][1].upper()}  clickhousectl-{bad[0][0]}-{self.tag}.tar.gz\n",
                *(f"{d}  clickhousectl-{t}-{self.tag}.tar.gz\n" for t, d in bad[1:]),
            ]
        )
        with self.assertRaises(mod.CaskUpdateError):
            mod.read_checksums(self.assets, self.tag)

        # Unexpected extra entry
        self._write_checksums(
            [
                *(f"{d}  clickhousectl-{t}-{self.tag}.tar.gz\n" for t, d in self.digests.items()),
                f"{'a' * 64}  extra.tar.gz\n",
            ]
        )
        with self.assertRaises(mod.CaskUpdateError):
            mod.read_checksums(self.assets, self.tag)

    def test_mirror_404_or_mismatched_bytes_stops_before_touching_tap(self):
        fake_git, record_path = self._make_fake_git()
        key = "-----BEGIN OPENSSH PRIVATE KEY-----\nfake\n-----END OPENSSH PRIVATE KEY-----\n"

        # Persistent 404 on one target
        def fetcher_404(url: str) -> str:
            if "x86_64-apple-darwin" in url:
                raise urllib.error.HTTPError(url, 404, "Not Found", {}, None)
            for target, digest in self.digests.items():
                if target in url:
                    return digest
            raise AssertionError(f"unexpected url {url}")

        sleeps = []
        with self.assertRaises(mod.CaskUpdateError):
            mod.update_homebrew_cask(
                assets_dir=self.assets,
                tag=self.tag,
                template_path=TEMPLATE,
                cargo_toml=self.cargo_toml,
                do_verify_mirror=True,
                do_push=True,
                deploy_key=key,
                fetcher=fetcher_404,
                sleep_fn=sleeps.append,
                git_bin=str(fake_git),
            )
        self.assertEqual(len(sleeps), mod.MIRROR_RETRIES - 1)
        self.assertFalse(record_path.exists())

        # Mismatched bytes on one target fails immediately without retrying or pushing
        def fetcher_mismatch(url: str) -> str:
            if "aarch64-unknown-linux-musl" in url:
                return "0" * 64
            for target, digest in self.digests.items():
                if target in url:
                    return digest
            raise AssertionError(f"unexpected url {url}")

        mismatch_sleeps = []
        with self.assertRaises(mod.CaskUpdateError):
            mod.update_homebrew_cask(
                assets_dir=self.assets,
                tag=self.tag,
                template_path=TEMPLATE,
                cargo_toml=self.cargo_toml,
                do_verify_mirror=True,
                do_push=True,
                deploy_key=key,
                fetcher=fetcher_mismatch,
                sleep_fn=mismatch_sleeps.append,
                git_bin=str(fake_git),
            )
        self.assertEqual(mismatch_sleeps, [])
        self.assertFalse(record_path.exists())

    def test_push_pins_ssh_host_key_sets_0600_mode_commits_and_cleans_up_temp_files(self):
        fake_git, record_path = self._make_fake_git(unchanged=False, push_exit=0)
        key = "-----BEGIN OPENSSH PRIVATE KEY-----\ntest-key-body\n-----END OPENSSH PRIVATE KEY-----"

        def fetcher(url: str) -> str:
            for target, digest in self.digests.items():
                if target in url:
                    return digest
            raise AssertionError(f"unexpected url {url}")

        mod.update_homebrew_cask(
            assets_dir=self.assets,
            tag=self.tag,
            template_path=TEMPLATE,
            cargo_toml=self.cargo_toml,
            do_verify_mirror=True,
            do_push=True,
            deploy_key=key,
            fetcher=fetcher,
            sleep_fn=lambda _: None,
            git_bin=str(fake_git),
        )

        records = [
            json.loads(line) for line in record_path.read_text(encoding="utf-8").splitlines()
        ]
        self.assertEqual(len(records), 5)  # clone, add, diff, commit, push
        self.assertEqual(records[0]["args"][:3], ["clone", "--depth", "1"])
        self.assertEqual(records[0]["args"][3], "git@github.com:ClickHouse/homebrew-tap.git")
        self.assertIn("commit", records[3]["args"])
        self.assertIn("clickhousectl 1.2.3", records[3]["args"])
        self.assertEqual(records[4]["args"][-3:], ["push", "origin", "HEAD"])

        for entry in records:
            self.assertIn("-o IdentitiesOnly=yes", entry["ssh_cmd"])
            self.assertIn("-o StrictHostKeyChecking=yes", entry["ssh_cmd"])
            self.assertEqual(entry["key_mode"], 0o600)
            self.assertEqual(entry["known_hosts_mode"], 0o600)
            self.assertEqual(entry["key_content"], key + "\n")
            self.assertEqual(entry["known_hosts_content"], f"{mod.GITHUB_SSH_HOST_KEY}\n")
            self.assertEqual(entry["author_name"], "github-actions[bot]")
            self.assertEqual(
                entry["author_email"],
                "41898282+github-actions[bot]@users.noreply.github.com",
            )
            self.assertEqual(entry["terminal_prompt"], "0")

        # Temp directory and key material must be removed after push returns.
        key_path = Path(records[0]["key_path"])
        known_hosts_path = Path(records[0]["known_hosts_path"])
        self.assertFalse(key_path.exists())
        self.assertFalse(known_hosts_path.exists())
        self.assertFalse(key_path.parent.exists())

    def test_unchanged_cask_skips_commit_and_push_idempotently(self):
        fake_git, record_path = self._make_fake_git(unchanged=True, push_exit=0)
        key = "-----BEGIN OPENSSH PRIVATE KEY-----\ntest\n-----END OPENSSH PRIVATE KEY-----\n"

        pushed = mod.push_cask(
            "cask \"clickhousectl\" do\nend\n",
            self.version,
            tap_repo="ClickHouse/homebrew-tap",
            deploy_key=key,
            git_bin=str(fake_git),
        )
        self.assertFalse(pushed)
        records = [
            json.loads(line) for line in record_path.read_text(encoding="utf-8").splitlines()
        ]
        # clone, add, diff --cached --quiet (no commit, no push)
        self.assertEqual(len(records), 3)
        self.assertFalse(any("commit" in r["args"] for r in records))
        self.assertFalse(any("push" in r["args"] for r in records))
        self.assertFalse(Path(records[0]["key_path"]).exists())

    def test_failed_git_push_exits_nonzero_and_cleans_up_temp_files(self):
        fake_git, record_path = self._make_fake_git(unchanged=False, push_exit=1)
        key = "-----BEGIN OPENSSH PRIVATE KEY-----\ntest\n-----END OPENSSH PRIVATE KEY-----\n"

        with self.assertRaises(mod.CaskUpdateError):
            mod.push_cask(
                "cask \"clickhousectl\" do\nend\n",
                self.version,
                tap_repo="ClickHouse/homebrew-tap",
                deploy_key=key,
                git_bin=str(fake_git),
            )

        records = [
            json.loads(line) for line in record_path.read_text(encoding="utf-8").splitlines()
        ]
        self.assertTrue(any("push" in r["args"] for r in records))
        # Temp files cleaned up even when git push fails.
        self.assertFalse(Path(records[0]["key_path"]).exists())
        self.assertFalse(Path(records[0]["known_hosts_path"]).exists())

    def test_cli_returns_nonzero_on_error(self):
        rc = mod.main(
            [
                "--assets",
                str(self.assets),
                "--tag",
                "v9.9.9",
                "--template",
                str(TEMPLATE),
                "--cargo-toml",
                str(self.cargo_toml),
            ]
        )
        self.assertEqual(rc, 1)


if __name__ == "__main__":
    unittest.main()

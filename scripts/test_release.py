"""Offline regression tests for Link Lattice release recovery."""

from hashlib import sha256
from io import BytesIO
import json
from pathlib import Path
import subprocess
import tarfile
import tempfile
import tomllib
import unittest
from unittest.mock import call, patch

import release


class ReleaseNotesTests(unittest.TestCase):
    def test_unreleased_notes_are_accepted_by_checks_but_not_publication(self):
        changelog = "# Changelog\n\n## 0.2.0 (unreleased)\n\nDraft notes.\n\n## 0.1.0\n\nPrevious release.\n"
        self.assertEqual(release.release_notes(changelog, "0.2.0"), "Draft notes.")
        with self.assertRaisesRegex(ValueError, "publication was not started"):
            release.release_notes(changelog, "0.2.0", require_finalized=True)
        self.assertEqual(
            release.release_notes(changelog, "0.1.0", require_finalized=True), "Previous release."
        )

    def test_linked_headings_and_footer_match_release_notes(self):
        changelog = (
            "## [0.2.0] - 2026-12-18\n\nCurrent notes.\n\n"
            "## [0.1.0]\n\nPrevious notes.\n\n"
            "[0.2.0]: https://example.com/v.0.2.0\n"
            "[0.1.0]: https://example.com/v.0.1.0\n"
        )
        self.assertEqual(release.release_notes(changelog, "0.2.0", require_finalized=True),
                         "Current notes.")
        self.assertEqual(release.release_notes(changelog, "0.1.0"), "Previous notes.")
        with self.assertRaisesRegex(ValueError, "publication was not started"):
            release.release_notes("## [0.2.0] (unreleased)\n\nDraft.\n", "0.2.0",
                                  require_finalized=True)
        with self.assertRaisesRegex(ValueError, "release notes are empty"):
            release.release_notes("## [0.2.0]\n\n[0.2.0]: https://example.com/v.0.2.0\n",
                                  "0.2.0", require_finalized=True)

    def test_finalizing_does_not_change_release_notes(self):
        self.assertEqual(
            release.release_notes("## 0.2.0\n\nReady.\n", "0.2.0", require_finalized=True), "Ready."
        )
        with self.assertRaisesRegex(ValueError, "release notes are empty"):
            release.release_notes("## 0.2.0\n\n## 0.1.0\nNotes.\n", "0.2.0", require_finalized=True)


class CandidateTests(unittest.TestCase):
    def assert_publication_gate(self, remote_after_preflight):
        candidate = "a" * 40
        remote_sha = candidate

        def command(*args, **kwargs):
            if args == ("git", "rev-parse", "HEAD"):
                return candidate
            if args == ("git", "status", "--porcelain"):
                return ""
            if args == ("git", "ls-remote", "origin", "refs/heads/main"):
                return f"{remote_sha}\trefs/heads/main" if remote_sha else ""
            self.fail(f"unexpected command: {args}")

        def preflight():
            nonlocal remote_sha
            remote_sha = remote_after_preflight

        with (
            patch.object(release.sys, "argv", ["release.py", "--publish", "--expect", candidate]),
            patch.object(release, "run", side_effect=command),
            patch.object(release, "check_workspace", return_value=("0.2.0", "Release notes")),
            patch.object(release, "preflight", side_effect=preflight) as check,
            patch.object(release, "publish") as publish,
        ):
            if remote_after_preflight == candidate:
                release.main()
                publish.assert_called_once_with(candidate, "0.2.0", "Release notes", None)
            else:
                with self.assertRaisesRegex(ValueError, "origin/main changed during preflight"):
                    release.main()
                publish.assert_not_called()
            check.assert_called_once_with()

    def test_preflight_aborts_if_main_moves_or_disappears(self):
        for remote_sha in ("b" * 40, None):
            with self.subTest(remote_sha=remote_sha):
                self.assert_publication_gate(remote_sha)

    def test_preflight_allows_unchanged_candidate(self):
        self.assert_publication_gate("a" * 40)


class RegistryQuickStartTests(unittest.TestCase):
    @patch.object(release.subprocess, "run")
    def test_registry_consumer_checks_both_profiles_on_linux(self, run):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            with patch.object(release, "host_backend_feature", return_value="linux"):
                release.registry_quick_start(root, "0.2.0")
            manifest = tomllib.loads((root / "Cargo.toml").read_text(encoding="utf-8"))
            self.assertEqual(
                manifest["dependencies"]["link-lattice"],
                {"version": "=0.2.0", "default-features": False},
            )
            self.assertEqual(manifest["features"], {"native": ["link-lattice/linux"]})
            self.assertNotIn("patch", manifest)
            self.assertTrue((root / "src/main.rs").is_file())
            self.assertEqual(
                run.call_args_list,
                [
                    call(["cargo", "run", "--quiet"], cwd=root, check=True),
                    call(["cargo", "run", "--quiet", "--locked", "--features", "native"],
                         cwd=root, check=True),
                ],
            )


class RetryTests(unittest.TestCase):
    def test_future_and_stale_rate_limit(self):
        message = "error (status 429 Too Many Requests): Please try again after Fri, 18 Dec 2026 12:56:35 GMT"
        reset = 1797598595
        self.assertEqual(release.retry_delay(message, reset - 10), 15)
        self.assertEqual(release.retry_delay(message, reset + 1), 60)
        self.assertIsNone(release.retry_delay("error (status 403 Forbidden)", reset))

    @patch.object(release.time, "sleep")
    @patch.object(release, "published", side_effect=[None, None, "digest"])
    @patch.object(release.subprocess, "run")
    def test_upload_retries_only_the_limited_crate(self, run, published, sleep):
        run.side_effect = [
            subprocess.CompletedProcess([], 101, stderr="error (status 429 Too Many Requests)\n"),
            subprocess.CompletedProcess([], 0, stderr=""),
        ]
        self.assertEqual(release.upload("example", "0.1.0"), "digest")
        self.assertEqual(run.call_count, 2)
        self.assertEqual(run.call_args_list[0], run.call_args_list[1])
        self.assertEqual(published.call_count, 3)
        sleep.assert_called_once_with(60)

    @patch.object(release.time, "sleep")
    @patch.object(release, "published", return_value=None)
    @patch.object(release.subprocess, "run",
                  return_value=subprocess.CompletedProcess([], 101, stderr="error (status 403 Forbidden)\n"))
    def test_upload_does_not_retry_other_errors(self, run, _published, sleep):
        with self.assertRaisesRegex(ValueError, "cargo publish failed"):
            release.upload("example", "0.1.0")
        run.assert_called_once()
        sleep.assert_not_called()


class ArchiveTests(unittest.TestCase):
    name = "link-lattice-platform"
    version = "0.1.0"
    stem = f"{name}-{version}"

    def archive(self, sha, checksum, readme=b"unchanged", dep="0.1.0"):
        data = BytesIO()
        with tarfile.open(fileobj=data, mode="w:gz") as archive:
            members = {
                ".cargo_vcs_info.json": json.dumps({"git": {"sha1": sha}}).encode(),
                "README.md": readme,
                "Cargo.lock": ('version = 4\n[[package]]\nname = "link-lattice-model"\n'
                               f'version = "{dep}"\nchecksum = "{checksum}"\n'
                               'source = "registry+https://github.com/rust-lang/crates.io-index"\n').encode(),
            }
            for path, contents in members.items():
                member = tarfile.TarInfo(f"{self.stem}/{path}")
                member.size = len(contents)
                archive.addfile(member, BytesIO(contents))
        return data.getvalue()

    def test_resume_requires_both_provenance_and_unchanged_contents(self):
        payload = self.archive("old", "registry")
        checksum = sha256(payload).hexdigest()
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            local = root / f"{self.stem}.crate"
            local.write_bytes(self.archive("new", "staged"))
            with patch.object(release, "urlopen", side_effect=lambda *a, **k: BytesIO(payload)):
                with self.assertRaisesRegex(ValueError, "approved predecessor"):
                    release.verify_archive(self.name, self.version, "new", checksum)
                with self.assertRaisesRegex(ValueError, "registry checksum"):
                    release.verify_archive(self.name, self.version, "new", "wrong", resume_from="old", package_dir=root)
                release.verify_archive(self.name, self.version, "new", checksum, resume_from="old", package_dir=root)
                for changed, expected in [(self.archive("new", "staged", readme=b"changed"), "README.md"),
                                          (self.archive("new", "staged", dep="0.1.1"), "Cargo.lock")]:
                    local.write_bytes(changed)
                    with self.assertRaisesRegex(ValueError, expected):
                        release.verify_archive(self.name, self.version, "new", checksum, resume_from="old", package_dir=root)


if __name__ == "__main__":
    unittest.main()

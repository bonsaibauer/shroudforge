"""Exercise the VirusTotal gate offline with real package files and GitHub artifact digests."""

import hashlib
import io
import json
import os
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch
import zipfile

from receive_release_artifacts import finalize_report, receive, verify_report


class PublicationTests(unittest.TestCase):
    def setUp(self):
        work = tempfile.TemporaryDirectory()
        self.addCleanup(work.cleanup)
        root = Path(work.name)
        self.incoming = root / "incoming"
        self.incoming.mkdir()
        self.output = root / "publish"
        self.report = root / "report.json"

    def scan(self, counts, allow_partial=True):
        entries = []
        for name, count in counts.items():
            path = self.incoming / name
            path.write_bytes(name.encode())
            digest = hashlib.sha256(path.read_bytes()).hexdigest()
            entries.append({"archive": name, "sha256": digest, "stats": {"malicious": count},
                            "status": "findings" if count else "clean"})
        self.report.write_text(json.dumps({"files": entries, "status": "findings",
                                           "malicious_count": sum(counts.values())}))
        return finalize_report(self.report, allow_partial)

    def test_partial_release(self):
        allowed = ["cli-shroudforge-1.9.0-42-windows-x64.exe", "cli-shroudforge-1.9.0-42-macos-universal"]
        counts = {name: 2 for name in allowed}
        counts.update({"desktop-shroudforge-1.9.0-42-linux-x64.appimage": 1,
                       "desktop-shroudforge-1.9.0-42-linux-x64.deb": 0,
                       "cli-shroudforge-1.9.0-42-linux-x64": 3})
        policy = self.scan(counts)
        self.assertEqual(policy["blocked_platforms"], ["linux-x64"])
        with self.assertRaises(ValueError):
            verify_report(self.incoming, self.report, self.output)
        verify_report(self.incoming, self.report, self.output, allow_partial=True)
        self.assertEqual({p.name for p in self.output.iterdir()},
                         set(allowed))

    def test_release_preserves_exact_scanned_package_bytes(self):
        names = [
            "client-shroudforge-1.9.0-42.zip",
            "server-shroudforge-1.9.0-42.zip",
            "desktop-shroudforge-1.9.0-42-windows-x64.exe",
            "cli-shroudforge-1.9.0-42-windows-x64.exe",
        ]
        self.scan(dict.fromkeys(names, 0), allow_partial=False)
        verify_report(self.incoming, self.report, self.output)
        self.assertEqual({p.name for p in self.output.iterdir()},
                         set(names))
        for name in names:
            self.assertEqual((self.output / name).read_bytes(), (self.incoming / name).read_bytes())

    def test_release_rejects_changed_managed_zip_bytes(self):
        name = "server-shroudforge-1.9.0-42.zip"
        self.scan({name: 0}, allow_partial=False)
        (self.incoming / name).write_bytes(b"changed after scanning")
        with self.assertRaisesRegex(ValueError, "differs from completed scan"):
            verify_report(self.incoming, self.report, self.output)
        self.assertFalse(self.output.exists())

    def test_scan_receives_verified_managed_zips_before_platform_artifacts_arrive(self):
        names = ["client-shroudforge-1.9.0-42.zip", "server-shroudforge-1.9.0-42.zip"]
        artifact = io.BytesIO()
        with zipfile.ZipFile(artifact, "w") as bundle:
            for name in names:
                body = name.encode()
                bundle.writestr(name, body)

        artifact_digest = "sha256:" + hashlib.sha256(artifact.getvalue()).hexdigest()

        def github_request(path, output=None):
            if output is not None:
                output.write(artifact.getvalue())
            elif "artifacts?" in path:
                return {"artifacts": [{"id": 99, "name": "shroudforge-release-42", "expired": False,
                                       "digest": artifact_digest,
                                       "workflow_run": {"id": 42, "head_sha": "commit"}}]}
            else:
                return {"jobs": []}

        environment = {"GITHUB_REPOSITORY": "example/shroudforge", "GITHUB_RUN_ID": "42",
                       "GITHUB_REF_NAME": "1.9.0", "GITHUB_SHA": "commit"}
        with (patch.dict(os.environ, environment),
              patch("receive_release_artifacts.github", side_effect=github_request)):
            result = receive(self.incoming, self.output)
        self.assertFalse(result["complete"])
        self.assertEqual(result["packages"], names)
        self.assertEqual({p.name for p in self.incoming.iterdir()},
                         set(names))

        for index, artifact_digest in enumerate([None, "sha256:invalid", "sha256:" + "0" * 64]):
            with (self.subTest(digest=artifact_digest), patch.dict(os.environ, environment),
                  patch("receive_release_artifacts.github", side_effect=github_request),
                  self.assertRaisesRegex(ValueError, "GitHub.*digest")):
                receive(self.incoming, self.output / str(index))

    def test_standalone_zip_and_its_sidecar_are_rejected(self):
        standalone = "shroudforge-1.9.0-42.zip"
        self.scan({standalone: 0, "client-shroudforge-1.9.0-42.zip": 0}, allow_partial=False)
        with self.assertRaisesRegex(ValueError, "Standalone ZIP cannot be published"):
            verify_report(self.incoming, self.report, self.output)
        (self.incoming / standalone).unlink()
        (self.incoming / (standalone + ".sha256")).write_text("obsolete")
        self.scan({"client-shroudforge-1.9.0-42.zip": 0}, allow_partial=False)
        with self.assertRaisesRegex(ValueError, "Standalone ZIP cannot be published"):
            verify_report(self.incoming, self.report, self.output)
        self.assertFalse(self.output.exists())

    def test_windows_hold_includes_runtime_and_cannot_be_edited_out(self):
        runtime = "server-shroudforge-1.9.0-42.zip"
        policy = self.scan({runtime: 0, "desktop-shroudforge-1.9.0-42-windows-x64.exe": 4,
                            "cli-shroudforge-1.9.0-42-linux-arm64": 0})
        self.assertIn(runtime, policy["withheld_packages"])
        report = json.loads(self.report.read_text())
        report["policy"]["withheld_packages"] = []
        self.report.write_text(json.dumps(report))
        with self.assertRaises(ValueError):
            verify_report(self.incoming, self.report, self.output, allow_partial=True)
        self.assertFalse(self.output.exists())

    def test_no_eligible_target(self):
        with self.assertRaisesRegex(ValueError, "blocked publication"):
            self.scan({"cli-shroudforge-1.9.0-42-linux-x64": 4})
        with self.assertRaises(ValueError):
            verify_report(self.incoming, self.report, self.output, allow_partial=True)
        self.assertFalse(self.output.exists())

    def test_stable_requires_every_platform_but_does_not_add_unrelated_hits(self):
        counts = {"cli-shroudforge-2.10.3-42-linux-x64": 2, "cli-shroudforge-2.10.3-42-macos-universal": 2}
        self.scan(counts, allow_partial=False)
        verify_report(self.incoming, self.report)
        counts["cli-shroudforge-2.10.3-42-linux-x64"] = 4
        with self.assertRaisesRegex(ValueError, "blocked publication"):
            self.scan(counts, allow_partial=False)
        with self.assertRaises(ValueError):
            verify_report(self.incoming, self.report, self.output)
        self.assertFalse(self.output.exists())


if __name__ == "__main__":
    unittest.main()

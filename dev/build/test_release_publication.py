"""Exercise the VirusTotal gate offline with real package and sidecar files."""

import hashlib
import json
from pathlib import Path
import tempfile
import unittest

from receive_release_artifacts import finalize_report, verify_report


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
            (self.incoming / (name + ".sha256")).write_text(f"{digest}  {name}\n")
            entries.append({"archive": name, "sha256": digest, "stats": {"malicious": count},
                            "status": "findings" if count else "clean"})
        self.report.write_text(json.dumps({"files": entries, "status": "findings",
                                           "malicious_count": sum(counts.values())}))
        return finalize_report(self.report, allow_partial)

    def test_partial_release(self):
        allowed = ["cli-shroudforge-1.9.0-42-windows-x64.exe", "cli-shroudforge-1.9.0-42-macos-universal"]
        counts = {name: 1 for name in allowed}
        counts.update({"desktop-shroudforge-1.9.0-42-linux-x64.appimage": 1,
                       "desktop-shroudforge-1.9.0-42-linux-x64.deb": 0,
                       "cli-shroudforge-1.9.0-42-linux-x64": 1})
        policy = self.scan(counts)
        self.assertEqual(policy["blocked_platforms"], ["linux-x64"])
        with self.assertRaises(ValueError):
            verify_report(self.incoming, self.report, self.output)
        verify_report(self.incoming, self.report, self.output, allow_partial=True)
        self.assertEqual({p.name for p in self.output.iterdir()},
                         {name + suffix for name in allowed for suffix in ("", ".sha256")})

    def test_windows_hold_includes_runtime_and_cannot_be_edited_out(self):
        runtime = "server-shroudforge-1.9.0-42.zip"
        policy = self.scan({runtime: 0, "desktop-shroudforge-1.9.0-42-windows-x64.exe": 2,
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
            self.scan({"cli-shroudforge-1.9.0-42-linux-x64": 2})
        with self.assertRaises(ValueError):
            verify_report(self.incoming, self.report, self.output, allow_partial=True)
        self.assertFalse(self.output.exists())

    def test_stable_requires_every_platform_but_does_not_add_unrelated_hits(self):
        counts = {"cli-shroudforge-2.10.3-42-linux-x64": 1, "cli-shroudforge-2.10.3-42-macos-universal": 1}
        self.scan(counts, allow_partial=False)
        verify_report(self.incoming, self.report)
        counts["cli-shroudforge-2.10.3-42-linux-x64"] = 2
        with self.assertRaisesRegex(ValueError, "blocked publication"):
            self.scan(counts, allow_partial=False)
        with self.assertRaises(ValueError):
            verify_report(self.incoming, self.report, self.output)
        self.assertFalse(self.output.exists())


if __name__ == "__main__":
    unittest.main()

"""Receive completed package artifacts for the existing streaming VT scanner.

Only this workflow run's final packages are accepted. Build intermediates never
enter the scanner. All files are validated before an artifact becomes visible.
"""

import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import tempfile
import zipfile


def platform_policy(report, allow_partial=False):
    """Count engine verdicts per target, across all of its release files."""
    threshold = 3
    counts = {}
    targets = {}
    for entry in report["files"]:
        name = entry["archive"]
        if re.fullmatch(r"(?:client-|server-)?shroudforge-[\w.-]+\.zip", name):
            # Runtime packages ship the Windows x64 game loader.
            platform = "windows-x64"
        else:
            match = re.fullmatch(
                r"(?:desktop|cli)-shroudforge-[\w.-]+-((?:windows|linux)-(?:x64|arm64)|macos-universal)"
                r"(?:\.(?:exe|appimage|deb|dmg))?", name)
            if not match:
                raise ValueError(f"Unknown scan target: {name}")
            platform = match[1]
        targets[name] = platform
        if entry["status"] == "error" and report["status"] == "error":
            continue
        stats = entry.get("stats")
        count = stats.get("malicious") if isinstance(stats, dict) else None
        if (type(count) is not int or count < 0 or
                entry["status"] not in ("clean", "warning", "findings") or
                (count > 0) != (entry["status"] == "findings")):
            raise ValueError(f"Invalid VirusTotal count: {name}")
        counts[platform] = counts.get(platform, 0) + count
    if sum(counts.values()) != report["malicious_count"]:
        raise ValueError("VirusTotal totals differ from the package results.")
    blocked = sorted(key for key, count in counts.items() if count >= threshold)
    withheld = sorted(name for name, platform in targets.items() if platform in blocked)
    return {
        "malicious_by_platform": counts,
        "blocked_platforms": blocked,
        "withheld_packages": withheld,
        "partial_publication_allowed": allow_partial,
        "malicious_blocks_publication": bool(blocked) and (not allow_partial or len(withheld) == len(targets)),
        "malicious_blocking_threshold": threshold,
        "single_malicious_detection_is_advisory": True,
        "suspicious_is_advisory": True,
    }


def finalize_report(path, allow_partial=False):
    report = json.loads(path.read_text(encoding="utf-8"))
    policy = report["policy"] = platform_policy(report, allow_partial)
    temporary = path.with_name(path.name + ".tmp")
    temporary.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    temporary.replace(path)
    if report["status"] not in ("clean", "warning", "findings") or not report["files"]:
        raise ValueError(report.get("error") or "VirusTotal scan incomplete.")
    if policy["malicious_blocks_publication"]:
        raise ValueError("VirusTotal blocked publication. Affected platforms: " + ", ".join(policy["blocked_platforms"]))
    if policy["blocked_platforms"]:
        print("::warning::VirusTotal withheld " + ", ".join(policy["blocked_platforms"]))
    return policy


def github(path, output=None):
    result = subprocess.run(
        ["gh", "api", path], stdout=output or subprocess.PIPE,
        stderr=subprocess.PIPE, timeout=120, check=False,
    )
    if result.returncode:
        raise RuntimeError("GitHub artifact request failed. Check Actions read access and artifact availability.")
    return None if output else json.loads(result.stdout)


def sha256_file(path):
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for chunk in iter(lambda: handle.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def verified_sha256(path):
    sidecar = Path(str(path) + ".sha256").read_text(encoding="ascii").strip()
    match = re.fullmatch(r"([0-9a-fA-F]{64}) [ *](.+)", sidecar)
    if not match or match[2] != path.name:
        raise ValueError(f"Invalid package checksum sidecar: {path.name}")
    digest = sha256_file(path)
    if digest != match[1].lower():
        raise ValueError(f"Package checksum mismatch: {path.name}")
    return digest


def verify_report(directory, report_path, publish_directory=None, allow_partial=False):
    """Bind publication to the exact bytes that the early scanner received."""
    report = json.loads(report_path.read_text(encoding="utf-8"))
    files = report["files"]
    names = [entry["archive"] for entry in files]
    inputs = [path for path in directory.iterdir() if path.is_file()]
    for path in inputs:
        if re.fullmatch(r"shroudforge-.+\.zip(?:\.sha256)?", path.name):
            raise ValueError(f"Standalone ZIP cannot be published: {path.name}")
    packages = {path.name: path for path in inputs if
                not path.name.endswith(".sha256") and
                re.match(r"(?:client-|server-|desktop-|cli-)?shroudforge-", path.name)}
    if not packages or len(names) != len(set(names)) or set(names) != set(packages):
        raise ValueError("Published packages do not match the scanned inventory.")
    policy = platform_policy(report, allow_partial)
    if (report["status"] not in ("clean", "warning", "findings") or
            report.get("policy") != policy or policy["malicious_blocks_publication"]):
        raise ValueError("VirusTotal report does not permit publication.")
    for entry in files:
        package = packages[entry["archive"]]
        digest = verified_sha256(package)
        if digest != entry["sha256"]:
            raise ValueError(f"Package differs from completed scan: {entry['archive']}")
    if publish_directory is not None:
        # Stage only verified, permitted pairs. Never upload from the incoming directory.
        publish_directory.mkdir()
        for name in sorted(set(names) - set(policy["withheld_packages"])):
            for member in (name, name + ".sha256"):
                os.link(directory / member, publish_directory / member)
        if policy["blocked_platforms"]:
            print("::warning::Publishing a partial release. Withheld " + ", ".join(policy["blocked_platforms"]))


def receive(destination, state_directory):
    repository = os.environ["GITHUB_REPOSITORY"]
    run = os.environ["GITHUB_RUN_ID"]
    version = os.environ["GITHUB_REF_NAME"]
    commit = os.environ["GITHUB_SHA"]
    attempt = os.environ.get("GITHUB_RUN_ATTEMPT", "1")
    if not re.fullmatch(r"[\w.-]+/[\w.-]+", repository) or not run.isdecimal() or not attempt.isdecimal():
        raise ValueError("Invalid workflow repository or run ID.")
    if not re.fullmatch(r"\d+\.\d+\.\d+", version):
        raise ValueError("Invalid release version.")
    suffix = f"{version}-{run}"
    expected = {
        f"shroudforge-release-{run}": [
            f"{kind}-shroudforge-{suffix}.zip" for kind in ("client", "server")
        ]
    }
    for platform, extensions in (
        ("windows-x64", ("exe",)),
        ("linux-x64", ("appimage", "deb")), ("linux-arm64", ("appimage", "deb")),
        ("macos-universal", ("dmg",)),
    ):
        expected[f"platform-{platform}-{run}"] = [
            *(f"desktop-shroudforge-{suffix}-{platform}.{extension}" for extension in extensions),
            f"cli-shroudforge-{suffix}-{platform}" + (".exe" if platform.startswith("windows-") else ""),
        ]
    state_directory.mkdir(parents=True, exist_ok=True)
    destination.mkdir(parents=True, exist_ok=True)
    state_path = state_directory / "received.json"
    state = json.loads(state_path.read_text()) if state_path.exists() else {}
    endpoint = f"repos/{repository}/actions/runs/{run}"
    available = {}
    page = 1
    while True:
        entries = github(f"{endpoint}/artifacts?per_page=100&page={page}")["artifacts"]
        for artifact in entries:
            if artifact["name"] in expected and not artifact["expired"]:
                previous = available.get(artifact["name"])
                if previous is None or artifact["id"] > previous["id"]:
                    available[artifact["name"]] = artifact
        if len(entries) < 100:
            break
        page += 1
    for name, artifact in available.items():
        if name in state:
            if state[name] != artifact["id"]:
                raise ValueError(f"Artifact was replaced after scanning started: {name}")
            continue
        origin = artifact.get("workflow_run", {})
        if origin.get("id") != int(run) or origin.get("head_sha") != commit:
            raise ValueError(f"Artifact does not belong to this build: {name}")
        names = expected[name]
        members = {member for package in names for member in (package, package + ".sha256")}
        with tempfile.TemporaryDirectory(dir=state_directory) as work:
            work = Path(work)
            archive = work / "artifact.zip"
            with archive.open("wb") as handle:
                github(f"repos/{repository}/actions/artifacts/{artifact['id']}/zip", handle)
            with zipfile.ZipFile(archive) as bundle:
                if len(bundle.infolist()) != len(members) or set(bundle.namelist()) != members:
                    raise ValueError(f"Incomplete or unexpected package inventory: {name}")
                for member in bundle.infolist():
                    limit = 1024 if member.filename.endswith(".sha256") else 650_000_000
                    if member.file_size > limit:
                        raise ValueError(f"Package exceeds scan limits: {member.filename}")
                    bundle.extract(member, work)
            for package in names:
                verified_sha256(work / package)
            for member in members:
                if (destination / member).exists():
                    raise ValueError(f"Duplicate release file: {member}")
                (work / member).replace(destination / member)
        state[name] = artifact["id"]
        temporary = state_path.with_suffix(".tmp")
        temporary.write_text(json.dumps(state), encoding="utf-8")
        temporary.replace(state_path)
    missing = sorted(set(expected) - set(state))
    error = None
    if missing:
        # A failed producer must not turn into an hour of waiting or a clean scan.
        page = 1
        while True:
            jobs = github(f"{endpoint}/attempts/{attempt}/jobs?per_page=100&page={page}")["jobs"]
            failed = [job["name"] for job in jobs if job.get("conclusion") in
                      ("failure", "cancelled", "timed_out", "action_required", "startup_failure")]
            if failed:
                error = "Build failed before all packages arrived: " + ", ".join(failed)
                break
            if len(jobs) < 100:
                break
            page += 1
    return {"complete": not missing, "missing": missing, "error": error,
            "packages": [package for name in state for package in expected[name]]}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--directory", type=Path)
    parser.add_argument("--finalize-report", type=Path)
    parser.add_argument("--state-directory", type=Path)
    parser.add_argument("--verify-report", type=Path)
    parser.add_argument("--publish-directory", type=Path)
    parser.add_argument("--allow-partial", action="store_true", help="Allow eligible platforms in development builds only.")
    args = parser.parse_args()
    try:
        if args.finalize_report:
            result = finalize_report(args.finalize_report, args.allow_partial)
        elif not args.directory:
            parser.error("--directory is required for receipt and verification.")
        elif args.verify_report:
            verify_report(args.directory, args.verify_report, args.publish_directory, args.allow_partial)
            result = {"verified": True}
        elif args.state_directory:
            result = receive(args.directory, args.state_directory)
        else:
            raise ValueError("Provide a state directory for receipt or a report for publication verification.")
    except (OSError, ValueError, KeyError, RuntimeError, subprocess.SubprocessError, zipfile.BadZipFile) as error:
        result = {"complete": False, "packages": [], "error": str(error)}
    print(json.dumps(result))
    raise SystemExit(1 if result.get("error") else 0)

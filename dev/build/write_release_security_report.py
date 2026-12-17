#!/usr/bin/env python3
"""Write per-scanner and unified security reports for ShroudForge releases."""

from __future__ import annotations

import argparse
import json
import os
import re
from pathlib import Path
from typing import Any


def read_text(path: Path) -> str:
    try:
        return path.read_text(encoding="utf-8", errors="replace")
    except OSError:
        return ""


def write_json(path: Path, value: dict[str, Any]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(value, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")


def sarif_findings(path: Path) -> tuple[list[dict[str, str]], dict[str, int], str | None]:
    if not path.is_file():
        return [], {"error": 0, "warning": 0, "note": 0, "other": 0}, "The SARIF file was not generated."
    try:
        sarif = json.loads(read_text(path))
    except json.JSONDecodeError as error:
        return [], {"error": 0, "warning": 0, "note": 0, "other": 0}, f"The SARIF file contains invalid JSON: {error}"
    if not isinstance(sarif, dict):
        return [], {"error": 0, "warning": 0, "note": 0, "other": 0}, "The SARIF file must contain a JSON object."

    findings: list[dict[str, str]] = []
    counts = {"error": 0, "warning": 0, "note": 0, "other": 0}
    for run in sarif.get("runs", []) or []:
        if not isinstance(run, dict):
            continue
        rules: dict[str, str] = {}
        tool = run.get("tool") or {}
        driver = tool.get("driver") or {}
        for rule in driver.get("rules", []) or []:
            if not isinstance(rule, dict):
                continue
            description = rule.get("shortDescription")
            rules[rule.get("id", "")] = description.get("text", "") if isinstance(description, dict) else ""
        for result in run.get("results", []) or []:
            if not isinstance(result, dict):
                continue
            level = str(result.get("level", "other")).lower()
            if level not in counts:
                level = "other"
            counts[level] += 1
            location = ""
            locations = result.get("locations", []) or []
            if locations:
                physical = locations[0].get("physicalLocation") or {}
                artifact_location = physical.get("artifactLocation") or {}
                artifact = artifact_location.get("uri", "")
                region = physical.get("region") or {}
                line = region.get("startLine")
                location = f"{artifact}:{line}" if artifact and line else str(artifact)
            rule_id = str(result.get("ruleId", ""))
            message_entry = result.get("message") or {}
            message = str(message_entry.get("text", "")) if isinstance(message_entry, dict) else str(message_entry)
            findings.append(
                {
                    "level": level,
                    "rule_id": rule_id,
                    "title": rules.get(rule_id, "") or rule_id or "Finding",
                    "message": message,
                    "location": location,
                }
            )
    return findings, counts, None


def write_trivy_report(args: argparse.Namespace) -> None:
    sarif_path = Path(args.sarif)
    findings, counts, parse_error = sarif_findings(sarif_path)
    outcome = args.scan_outcome.lower()
    if outcome == "success" and parse_error is None:
        status = "findings" if findings else "clean"
    elif outcome in {"skipped", "cancelled"}:
        status = "skipped"
    else:
        status = "error"
    error = parse_error
    if outcome == "success" and parse_error:
        status = "error"

    report = {
        "scanner": "Trivy",
        "target": args.target,
        "version": args.version,
        "status": status,
        "scan_step_outcome": args.scan_outcome,
        "sarif_upload_status": args.sarif_upload_outcome,
        "sarif_file": sarif_path.name if sarif_path.is_file() else None,
        "finding_count": len(findings),
        "counts": counts,
        "findings": findings,
        "error": error,
    }
    write_json(Path(args.output), report)


def write_clamav_report(args: argparse.Namespace) -> None:
    log_path = Path(args.log)
    log = read_text(log_path)
    infected_match = re.findall(r"Infected files:\s*(\d+)", log, re.IGNORECASE)
    scanned_match = re.findall(r"Scanned files:\s*(\d+)", log, re.IGNORECASE)
    detected = [line.strip() for line in log.splitlines() if re.search(r"\sFOUND\s*$", line)]
    infected_count = int(infected_match[-1]) if infected_match else len(detected)
    scan_outcome = args.scan_outcome.lower()
    if scan_outcome == "success" and (infected_match or infected_count == 0):
        status = "findings" if infected_count else "clean"
    elif scan_outcome in {"skipped", "cancelled"}:
        status = "skipped"
    elif infected_count:
        status = "findings"
    else:
        status = "error"

    error = None
    if scan_outcome == "success" and not infected_match:
        error = "ClamAV completed the scan without a summary in the captured log."
        status = "error"
    elif scan_outcome == "failure" and not infected_count:
        error = "The ClamAV scan failed. See the attached raw log."
    if args.signature_update_outcome.lower() not in {"success", "skipped"}:
        error = error or "The ClamAV signature update did not complete successfully."
        if status == "skipped":
            status = "error"

    report = {
        "scanner": "ClamAV",
        "target": "Release ZIP files and extracted contents",
        "version": args.version or None,
        "status": status,
        "scan_step_outcome": args.scan_outcome,
        "signature_update_status": args.signature_update_outcome,
        "scanned_file_count": int(scanned_match[-1]) if scanned_match else None,
        "finding_count": infected_count,
        "findings": [{"level": "malware", "message": item} for item in detected],
        "error": error,
    }
    write_json(Path(args.output), report)


def load_report(path: Path, scanner: str, target: str, job_result: str) -> dict[str, Any]:
    if path.is_file():
        try:
            value = json.loads(read_text(path))
            if isinstance(value, dict):
                return value
        except json.JSONDecodeError as error:
            return {
                "scanner": scanner,
                "target": target,
                "status": "error",
                "finding_count": None,
                "error": f"Report JSON is invalid: {error}",
            }
    missing_status = "skipped" if job_result.lower() == "skipped" else "error"
    reason = "The scanner job was skipped before the report was created." if missing_status == "skipped" else "The scanner report is missing."
    return {
        "scanner": scanner,
        "target": target,
        "status": missing_status,
        "finding_count": None,
        "error": reason,
    }


def markdown_cell(value: Any) -> str:
    text = str(value if value is not None else "—")
    return (
        text.replace("&", "&amp;")
        .replace("<", "&lt;")
        .replace(">", "&gt;")
        .replace("|", "\\|")
        .replace("\r", " ")
        .replace("\n", " ")
        .replace("`", "\\`")
    )


def status_label(report: dict[str, Any]) -> str:
    status = report.get("status", "error")
    return {
        "clean": "✅ Clean",
        "warning": "⚠️ Review recommended",
        "findings": "🔎 Findings to review",
        "skipped": "⏭️ Skipped",
        "error": "❌ Scan incomplete",
    }.get(str(status).lower(), str(status))


def job_result_label(value: Any) -> str:
    return {
        "success": "✅ Passed",
        "failure": "❌ Failed",
        "cancelled": "⏹️ Cancelled",
        "skipped": "⏭️ Skipped",
        "completed": "✅ Passed",
        "in_progress": "⏳ Running",
        "queued": "🕒 Waiting",
        "pending": "🕒 Waiting",
        "requested": "🕒 Waiting",
    }.get(str(value).lower(), "❔ Unknown")


def sarif_status_label(value: Any) -> str:
    return {
        "success": "✅ Uploaded",
        "failure": "❌ Failed",
        "skipped": "⏭️ Skipped",
        "cancelled": "⏹️ Cancelled",
    }.get(str(value).lower(), "❔ Unknown")


def signature_status_label(value: Any) -> str:
    return {
        "success": "✅ Updated",
        "warning": "⚠️ Using existing signatures",
        "failure": "❌ Failed",
        "skipped": "⏭️ Skipped",
        "not_attempted": "🕒 Not started",
    }.get(str(value).lower(), str(value))


def finding_count(report: dict[str, Any]) -> Any:
    value = report.get("finding_count")
    if value is not None:
        return value
    return len(report.get("detections", []))


def report_notes(report: dict[str, Any]) -> str:
    notes: list[str] = []
    if report.get("version"):
        notes.append(f"Version: {report['version']}")
    if report.get("signature_update_status"):
        notes.append(f"Signature update: {signature_status_label(report['signature_update_status'])}")
    if report.get("signature_update_message"):
        notes.append(str(report["signature_update_message"]))
    for attempt in report.get("signature_update_attempts", []) or []:
        attempt_number = attempt.get("attempt", "?")
        attempt_status = signature_status_label(attempt.get("status", "unknown"))
        notes.append(f"Signature update attempt {attempt_number}: {attempt_status}")
        attempt_message = attempt.get("message")
        if attempt_message:
            notes.append(str(attempt_message))
    metadata = report.get("metadata", {})
    if isinstance(metadata, dict):
        if metadata.get("signature_version"):
            notes.append(f"Defender signature: {metadata['signature_version']}")
        if metadata.get("signature_last_updated"):
            notes.append(f"Updated: {metadata['signature_last_updated']}")
        if metadata.get("engine_version"):
            notes.append(f"Engine: {metadata['engine_version']}")
        if metadata.get("defender_service_status"):
            notes.append(f"Defender service: {metadata['defender_service_status']}")
        if metadata.get("defender_service_start_type"):
            notes.append(f"Defender service start type: {metadata['defender_service_start_type']}")
        if metadata.get("cloud_protection_level") is not None:
            notes.append(f"Cloud protection level: {metadata['cloud_protection_level']}")
        if metadata.get("real_time_protection_enabled") is not None:
            notes.append(f"Real-time protection: {metadata['real_time_protection_enabled']}")
    if str(report.get("scanner", "")).lower().startswith("microsoft defender"):
        if report.get("scan_attempt_count") is not None:
            notes.append(f"Scan attempts: {report['scan_attempt_count']}")
        for attempt in report.get("scan_attempt_errors", []) or []:
            attempt_number = attempt.get("attempt", "?")
            attempt_error = attempt.get("error")
            if attempt_error:
                notes.append(f"Attempt {attempt_number}: {attempt_error}")
            service_status = attempt.get("defender_service_status")
            service_start_type = attempt.get("defender_service_start_type")
            engine_version = attempt.get("engine_version")
            if service_status or service_start_type or engine_version:
                service_details = []
                if service_status:
                    service_details.append(f"service {service_status}")
                if service_start_type:
                    service_details.append(f"start type {service_start_type}")
                if engine_version:
                    service_details.append(f"engine {engine_version}")
                notes.append(f"Attempt {attempt_number} Defender state: {', '.join(service_details)}")
            recovery = attempt.get("recovery")
            if recovery:
                notes.append(f"Attempt {attempt_number} recovery: {recovery}")
    for warning in report.get("metadata_warnings", []) or []:
        notes.append(str(warning))
    if report.get("prepared_file_count") is not None:
        notes.append(f"Files prepared for scan: {report['prepared_file_count']}")
    if report.get("scanned_file_count") is not None:
        notes.append(f"Files scanned: {report['scanned_file_count']}")
    if str(report.get("scanner", "")).lower() == "virustotal":
        notes.append(f"Malicious: {report.get('malicious_count', 0)}")
        notes.append(f"Suspicious: {report.get('suspicious_count', 0)}")
        notes.append(f"Packages: {len(report.get('files', []) or [])}")
    if report.get("sarif_upload_status"):
        notes.append(f"SARIF: {sarif_status_label(report['sarif_upload_status'])}")
    if report.get("error"):
        notes.append(str(report["error"]))
    return ", ".join(notes) or "—"


def count_cell(report: dict[str, Any], key: str) -> Any:
    counts = report.get("counts", {})
    if isinstance(counts, dict) and key in counts:
        return counts[key]
    return "—"


def collect_details(reports: list[dict[str, Any]]) -> list[dict[str, str]]:
    details: list[dict[str, str]] = []
    for report in reports:
        scanner = str(report.get("scanner", "Scanner"))
        if scanner.lower() == "trivy":
            scanner = f"Trivy ({report.get('target', 'Scan')})"
        entries = report.get("findings", [])
        if scanner.lower().startswith("microsoft defender"):
            entries = report.get("detections", [])
        for entry in entries or []:
            if scanner.lower().startswith("microsoft defender"):
                title = str(entry.get("threat_name") or "Defender detection")
                location = ", ".join(str(item) for item in entry.get("resources", []))
                level = "Malware"
                message = title
            else:
                title = str(entry.get("title") or entry.get("rule_id") or entry.get("message") or "Finding")
                location = str(entry.get("location", ""))
                level = str(entry.get("level", "Finding"))
                message = str(entry.get("message", ""))
            details.append({"scanner": scanner, "level": level, "finding": title, "message": message, "location": location})
    return details


def virus_total_package_table(report: dict[str, Any]) -> list[str]:
    lines = ["", "### 📦 VirusTotal package results", ""]
    files = report.get("files") or []
    if not files:
        return lines + ["| Result | Details |", "|---|---|", "| ⚠️ No package results | Individual package analyses are not available. |"]
    policy = report.get("policy") or {}
    if policy.get("malicious_by_platform"):
        threshold = policy["malicious_blocking_threshold"]
        scope = "the affected platforms" if policy["partial_publication_allowed"] else "the entire release"
        lines.append(f"At {threshold} malicious detections on one platform, VirusTotal blocks {scope}. "
                     "Runtime ZIPs count towards Windows x64.")
        lines.extend(["", "| Platform | Malicious | Threshold reached |", "|---|---:|---|"])
        for platform, count in sorted(policy["malicious_by_platform"].items()):
            reached = "Yes" if platform in policy["blocked_platforms"] else "No"
            lines.append(f"| {markdown_cell(platform)} | {count} | {reached} |")
        lines.append("")
    lines.extend([
        "| Package | Result | Malicious | Suspicious | VirusTotal | SHA-256 |",
        "|---|---|---:|---:|---|---|",
    ])
    for file in files:
        if not isinstance(file, dict):
            continue
        stats = file.get("stats")
        completed = file.get("status") in {"clean", "findings", "warning"} and isinstance(stats, dict)
        digest = str(file.get("sha256") or "").lower()
        valid_hash = re.fullmatch(r"[a-f0-9]{64}", digest) is not None
        link = f"[{'Report' if completed else 'Lookup'}](https://www.virustotal.com/gui/file/{digest})" if valid_hash else "Not available"
        lines.append(
            f"| {markdown_cell(file.get('archive'))} | {markdown_cell(status_label(file))} | "
            f"{markdown_cell(stats.get('malicious') if completed else None)} | "
            f"{markdown_cell(stats.get('suspicious') if completed else None)} | "
            f"{link} | {digest if valid_hash else 'Not available'} |"
        )
    lines.extend([
        "",
        "| ℹ️ How to read this table | Counts belong to each package. A checksum lookup does not mean a scan completed. |",
    ])
    return lines


def load_performance_report(path: Path | None) -> dict[str, Any]:
    if path is None or not path.is_file():
        return {"jobs": [], "error": "Performance timing data was not collected."}
    try:
        report = json.loads(read_text(path))
    except json.JSONDecodeError as error:
        return {"jobs": [], "error": f"Performance timing data is invalid: {error}"}
    if not isinstance(report, dict) or not isinstance(report.get("jobs"), list):
        return {"jobs": [], "error": "Performance timing data has an unexpected format."}
    return report


def security_overview(reports: list[dict[str, Any]]) -> tuple[str, str]:
    statuses = {str(report.get("status", "error")).lower() for report in reports}
    if "error" in statuses:
        return "❌ Attention needed", "At least one scan could not finish. Check the scanner details below."
    if "skipped" in statuses:
        return "⚠️ Incomplete", "One or more scans did not run. Review the available results below."
    if statuses & {"findings", "warning"}:
        return "⚠️ Review results", "Scans found items to review. Open the findings table for details."
    return "✅ Checks complete", "All available scans completed without reported findings."


def performance_overview(report: dict[str, Any]) -> tuple[str, str, list[dict[str, Any]]]:
    jobs = [job for job in report.get("jobs", []) if isinstance(job, dict)]
    timed_jobs = [job for job in jobs if isinstance(job.get("duration_seconds"), (int, float))]
    if timed_jobs:
        return "✅ Data collected", f"Measured {len(timed_jobs)} jobs so far. Durations are listed below.", timed_jobs
    error = str(report.get("error") or "No job timing data was available.")
    return "⚠️ Data unavailable", error, []


def workflow_overview(jobs: list[dict[str, Any]]) -> tuple[str, str]:
    if not jobs:
        return "❔ Unknown", "GitHub did not return job status information."
    statuses = [str(job.get("status", "unknown")).lower() for job in jobs]
    failed = sum(status == "failure" for status in statuses)
    waiting = sum(status in {"queued", "pending", "requested"} for status in statuses)
    running = sum(status in {"in_progress", "waiting"} for status in statuses)
    cancelled = sum(status == "cancelled" for status in statuses)
    skipped = sum(status == "skipped" for status in statuses)
    if failed:
        noun = "job" if failed == 1 else "jobs"
        return "❌ Failed", f"{failed} {noun} failed. See the status table for their names."
    if running or waiting:
        activity = []
        if running:
            noun = "job is" if running == 1 else "jobs are"
            activity.append(f"{running} {noun} running")
        if waiting:
            noun = "job is" if waiting == 1 else "jobs are"
            activity.append(f"{waiting} {noun} waiting to start")
        return "⏳ In progress", " and ".join(activity) + "."
    if cancelled:
        noun = "job was" if cancelled == 1 else "jobs were"
        return "⏹️ Cancelled", f"{cancelled} {noun} cancelled before completion."
    if skipped:
        noun = "job was" if skipped == 1 else "jobs were"
        return "⚠️ Completed with skipped jobs", f"All started jobs finished. {skipped} {noun} skipped by workflow conditions."
    return "✅ Completed", "All reported jobs completed successfully."


def job_status_description(job: dict[str, Any]) -> str:
    value = str(job.get("status", "unknown")).lower()
    if value == "failure":
        failed_steps = [str(step) for step in job.get("failed_steps", []) if step]
        if failed_steps:
            return f"Failed at {', '.join(failed_steps)}. Open the linked job for the exact error."
    return {
        "success": "Finished successfully.",
        "completed": "Finished successfully.",
        "failure": "A command failed. Open this job's log for the exact error.",
        "cancelled": "Stopped before the job completed.",
        "skipped": "Not run because the workflow conditions did not match.",
        "in_progress": "Still running when this snapshot was collected.",
        "queued": "Waiting for required jobs to finish.",
        "pending": "Waiting for required jobs to finish.",
        "requested": "Waiting for a runner to start the job.",
        "waiting": "Waiting for required jobs to finish.",
    }.get(str(value).lower(), "GitHub did not provide a result.")


def duration_label(seconds: Any) -> str:
    if not isinstance(seconds, (int, float)):
        return "—"
    return f"{seconds / 60:.1f} min"


def finding_level_label(value: Any) -> str:
    level = str(value).lower()
    return {
        "error": "🔴 Error",
        "warning": "⚠️ Warning",
        "note": "ℹ️ Note",
        "malware": "🦠 Malware",
        "malicious": "🦠 Malicious",
        "suspicious": "⚠️ Suspicious",
    }.get(level, f"🔎 {level.title()}")


def write_aggregate(args: argparse.Namespace) -> None:
    report_root = Path(args.reports_dir)
    build_result = os.environ.get("BUILD_JOB_RESULT", "unknown")
    source_job = os.environ.get("TRIVY_SOURCE_JOB_RESULT", "unknown")
    defender_job = os.environ.get("DEFENDER_JOB_RESULT", "unknown")
    release_job = os.environ.get("RELEASE_SCAN_JOB_RESULT", "unknown")
    clamav_job = os.environ.get("CLAMAV_JOB_RESULT", "unknown")
    virustotal_job = os.environ.get("VIRUSTOTAL_JOB_RESULT", "unknown")
    run_id = os.environ.get("GITHUB_RUN_ID", "")
    repository = os.environ.get("GITHUB_REPOSITORY", "")

    source = load_report(report_root / "trivy-filesystem" / "trivy-filesystem.json", "Trivy", "Source code and dependencies", source_job)
    defender = load_report(report_root / "defender" / "defender-release-report.json", "Microsoft Defender Antivirus", "Release package", defender_job)
    release_trivy = load_report(report_root / "release" / "trivy-release.json", "Trivy", "Release package", release_job)
    clamav = load_report(report_root / "clamav" / "clamav-release.json", "ClamAV", "ZIP and extracted release files", clamav_job)
    virustotal = load_report(report_root / "virustotal" / "virustotal-release.json", "VirusTotal", "Release packages (runtime, desktop and CLI)", virustotal_job)
    performance = load_performance_report(Path(args.performance_report) if args.performance_report else None)

    reports = [source]
    if defender_job.lower() != "skipped":
        reports.append(defender)
    reports.append(release_trivy)
    if clamav_job.lower() != "skipped":
        reports.append(clamav)
    reports.append(virustotal)
    security_status, security_summary = security_overview(reports)
    performance_status, performance_summary, timed_jobs = performance_overview(performance)
    workflow_jobs = [
        job for job in performance.get("jobs", [])
        if isinstance(job, dict) and job.get("name") != "Security, performance and status reports"
    ]
    workflow_status, workflow_summary = workflow_overview(workflow_jobs)
    job_results = {
        "build_and_package": build_result,
        "trivy_filesystem": source_job,
        "release_scanners": release_job,
        "virustotal": virustotal_job,
    }
    if defender_job.lower() != "skipped":
        job_results["defender"] = defender_job
    if clamav_job.lower() != "skipped":
        job_results["clamav"] = clamav_job
    artifact_url = f"https://github.com/{repository}/actions/runs/{run_id}" if repository and run_id else None
    aggregate = {
        "run_id": run_id or None,
        "repository": repository or None,
        "ref": os.environ.get("GITHUB_REF_NAME") or None,
        "version": os.environ.get("RELEASE_VERSION") or None,
        "commit_sha": os.environ.get("GITHUB_SHA") or None,
        "job_results": job_results,
        "status_report": {
            "status": workflow_status,
            "summary": workflow_summary,
            "jobs": workflow_jobs,
        },
        "performance_report": performance,
        "scanners": reports,
        "report_artifact_url": artifact_url,
    }

    output_dir = Path(args.output_dir)
    output_dir.mkdir(parents=True, exist_ok=True)
    write_json(output_dir / "release-security-report.json", aggregate)

    lines = [
        "# 📊 Workflow reports",
        "",
        "| 🧾 Run details | Value |",
        "|---|---|",
        f"| Run | {markdown_cell(run_id or 'unknown')} |",
        f"| Version | {markdown_cell(os.environ.get('RELEASE_VERSION') or 'unknown')} |",
        f"| Commit | {markdown_cell(os.environ.get('GITHUB_SHA') or 'unknown')} |",
        "",
        "## 📊 Overview",
        "",
        "| Report | Result | Summary |",
        "|---|---|---|",
        f"| 🔐 Security report | {security_status} | {security_summary} |",
        f"| ⚡ Performance report | {performance_status} | {performance_summary} |",
        f"| 📋 Status report | {workflow_status} | {workflow_summary} |",
        "",
        "## 🔐 Security report",
        "",
        "| Scanner | What it checks | Result | Findings | Errors | Warnings | Details |",
        "|---|---|---|---:|---:|---:|---|",
    ]
    for report in reports:
        notes = report_notes(report)
        lines.append(
            f"| {markdown_cell(report.get('scanner'))} | {markdown_cell(report.get('target'))} | "
            f"{markdown_cell(status_label(report))} | {markdown_cell(finding_count(report))} | "
            f"{markdown_cell(count_cell(report, 'error'))} | {markdown_cell(count_cell(report, 'warning'))} | "
            f"{markdown_cell(notes)} |"
        )
    lines.extend(virus_total_package_table(virustotal))
    details = collect_details(reports)
    lines.extend(["", "### 🔎 Findings to review", ""])
    if details:
        lines.extend(
            [
                "| Scanner | Severity | Finding | Message | File or location |",
                "|---|---|---|---|---|",
            ]
        )
        for item in details:
            lines.append(
                f"| {markdown_cell(item['scanner'])} | {markdown_cell(finding_level_label(item['level']))} | "
                f"{markdown_cell(item['finding'])} | {markdown_cell(item['message'])} | "
                f"{markdown_cell(item['location'])} |"
            )
    else:
        lines.append("| Result | Details |\n|---|---|\n| ℹ️ No findings listed | No individual finding details were returned by the available scanner reports. |")

    lines.extend([
        "",
        "## ⚡ Performance report",
        "",
        "| Measurement | Result |",
        "|---|---|",
    ])
    if timed_jobs:
        elapsed = performance.get("elapsed_seconds")
        runner_seconds = performance.get("runner_seconds")
        slowest = max(timed_jobs, key=lambda job: job.get("duration_seconds", 0))
        lines.extend([
            f"| ⏱️ Workflow elapsed time so far | {markdown_cell(duration_label(elapsed))} |",
            f"| 🧮 Total runner time | {markdown_cell(duration_label(runner_seconds))} across {len(timed_jobs)} measured jobs |",
            f"| 🐢 Longest job so far | {markdown_cell(slowest.get('name'))} ({markdown_cell(duration_label(slowest.get('duration_seconds')))}) |",
            "| ℹ️ Snapshot scope | Captured before this report and any later publication jobs finish. |",
            "| ℹ️ How to read runner time | It adds durations of parallel jobs. It is not the workflow's elapsed time. |",
        ])
        lines.extend([
            "",
            "### ⏱️ Job durations",
            "",
            "| Job | Time |",
            "|---|---:|",
        ])
        for job in sorted(timed_jobs, key=lambda item: item.get("duration_seconds", 0), reverse=True):
            lines.append(f"| {markdown_cell(job.get('name'))} | ⏱️ {markdown_cell(duration_label(job.get('duration_seconds')))} |")
    else:
        lines.append(f"| ⚠️ Timing data | {markdown_cell(performance_summary)} |")

    lines.extend([
        "",
        "## 📋 Status report",
        "",
        "| Job | Result | What it means |",
        "|---|---|---|",
    ])
    if workflow_jobs:
        for job in workflow_jobs:
            result = job.get("status", "unknown")
            name = markdown_cell(job.get("name"))
            job_url = job.get("html_url")
            if isinstance(job_url, str) and job_url.startswith("https://github.com/") and ")" not in job_url:
                name = f"[{name}]({job_url})"
            lines.append(
                f"| {name} | {markdown_cell(job_result_label(result))} | "
                f"{markdown_cell(job_status_description(job))} |"
            )
    else:
        lines.append("| Workflow jobs | ❔ Unknown | GitHub did not return job status information. |")

    lines.extend([
        "",
        "## 📁 Detailed evidence",
        "",
        "| Item | Details |",
        "|---|---|",
        "| 📦 Report bundle | This bundle includes the Markdown report, unified JSON, performance timings, scanner JSON, SARIF files, raw logs, and VirusTotal analysis responses. |",
    ])
    if artifact_url:
        lines.append(f"| 🔗 Workflow run and artifacts | [Open run details and downloads]({artifact_url}) |")
    markdown = "\n".join(lines) + "\n"
    (output_dir / "release-security-report.md").write_text(markdown, encoding="utf-8")
    summary_path = os.environ.get("GITHUB_STEP_SUMMARY")
    if summary_path:
        with open(summary_path, "a", encoding="utf-8") as summary:
            summary.write(markdown)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    subparsers = parser.add_subparsers(dest="command", required=True)

    trivy = subparsers.add_parser("trivy")
    trivy.add_argument("--target", required=True)
    trivy.add_argument("--version", default="aquasecurity/trivy-action@v0.36.0")
    trivy.add_argument("--sarif", required=True)
    trivy.add_argument("--scan-outcome", required=True)
    trivy.add_argument("--sarif-upload-outcome", required=True)
    trivy.add_argument("--output", required=True)
    trivy.set_defaults(function=write_trivy_report)

    clamav = subparsers.add_parser("clamav")
    clamav.add_argument("--scan-outcome", required=True)
    clamav.add_argument("--signature-update-outcome", required=True)
    clamav.add_argument("--version", default="")
    clamav.add_argument("--log", required=True)
    clamav.add_argument("--output", required=True)
    clamav.set_defaults(function=write_clamav_report)

    aggregate = subparsers.add_parser("aggregate")
    aggregate.add_argument("--reports-dir", required=True)
    aggregate.add_argument("--output-dir", required=True)
    aggregate.add_argument("--performance-report")
    aggregate.set_defaults(function=write_aggregate)

    args = parser.parse_args()
    args.function(args)


if __name__ == "__main__":
    main()

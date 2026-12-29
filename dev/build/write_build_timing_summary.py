"""Write measured Actions job durations and statuses as a JSON report."""

import argparse
from datetime import datetime, timezone
import json
from pathlib import Path
import sys


def timestamp(value):
    return datetime.fromisoformat(value.replace("Z", "+00:00"))


def build_report(pages):
    now = datetime.now(timezone.utc)
    jobs = [job for page in pages for job in page.get("jobs", []) if isinstance(job, dict)]
    report_job_name = "Security, performance and status reports"
    jobs = [job for job in jobs if job.get("name") != report_job_name]
    started_jobs = [job for job in jobs if job.get("started_at")]
    if not started_jobs:
        raise ValueError("GitHub returned no started jobs.")
    durations = []
    job_statuses = []
    for job in jobs:
        started_at = job.get("started_at")
        completed_at = job.get("completed_at")
        duration_seconds = None
        if started_at:
            end = timestamp(completed_at) if completed_at else now
            duration_seconds = round(max(0, (end - timestamp(started_at)).total_seconds()))
            durations.append(duration_seconds)
        job_statuses.append(
            {
                "name": job.get("name") or "Unnamed job",
                "status": job.get("conclusion") or job.get("status") or "unknown",
                "duration_seconds": duration_seconds,
                "started_at": started_at,
                "completed_at": completed_at,
                "html_url": job.get("html_url"),
                "failed_steps": [
                    step.get("name")
                    for step in job.get("steps", [])
                    if isinstance(step, dict) and step.get("conclusion") == "failure"
                ],
            }
        )

    return {
        "captured_at": now.isoformat().replace("+00:00", "Z"),
        "elapsed_seconds": round((now - min(timestamp(job["started_at"]) for job in started_jobs)).total_seconds()),
        "runner_seconds": sum(durations),
        "jobs": job_statuses,
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    report = build_report(json.load(sys.stdin))
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")

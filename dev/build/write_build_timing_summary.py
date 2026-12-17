"""Summarize measured Actions job durations without estimating future savings."""

from datetime import datetime, timezone
import json
import os
import sys


def timestamp(value):
    return datetime.fromisoformat(value.replace("Z", "+00:00"))


def write_summary(pages, output):
    now = datetime.now(timezone.utc)
    jobs = [job for page in pages for job in page["jobs"] if job.get("started_at")]
    if not jobs:
        raise ValueError("GitHub returned no started jobs.")
    durations = [(job, max(0, ((timestamp(job["completed_at"]) if job.get("completed_at") else now)
                             - timestamp(job["started_at"])).total_seconds())) for job in jobs]
    elapsed = (now - min(timestamp(job["started_at"]) for job in jobs)).total_seconds()
    output.write("\n### Build timing snapshot\n\n")
    output.write(f"Elapsed so far: **{elapsed / 60:.1f} minutes**. ")
    output.write(f"Sum of job time so far: **{sum(seconds for _, seconds in durations) / 60:.1f} runner minutes** (unweighted).\n\n")
    output.write("Includes running jobs. This snapshot precedes publication. Cache results are in each build job's summary.\n\n")
    output.write("| Job | Minutes | Result |\n| --- | ---: | --- |\n")
    for job, seconds in sorted(durations, key=lambda entry: entry[1], reverse=True):
        name = job["name"].replace("|", "\\|").replace("\n", " ")
        result = job.get("conclusion") or job["status"]
        output.write(f"| {name} | {seconds / 60:.1f} | {result} |\n")


if __name__ == "__main__":
    with open(os.environ["GITHUB_STEP_SUMMARY"], "a", encoding="utf-8") as summary:
        write_summary(json.load(sys.stdin), summary)

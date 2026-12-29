#!/usr/bin/env python3
"""Refresh the download badges and Supported Mods table in README.md.

Run manually from the repository root with: python -S dev/update_readme_nexus.py
The mod IDs below are reviewed Nexus listings that need ShroudForge or ship a
ShroudForge edition. Nexus's declared reverse requirements are included too.
"""

import datetime
import html
import json
import os
import re
import sys
import urllib.error
import urllib.request
from pathlib import Path
from urllib.parse import quote


ROOT = Path(__file__).resolve().parent.parent
README = ROOT / "README.md"
API = "https://api-router.nexusmods.com/graphql"
GITHUB_RELEASES = "https://api.github.com/repos/bonsaibauer/shroudforge/releases"
GAME_ID = 5811
MOD_ID = 147
PAGE_SIZE = 50
USER_AGENT = "shroudforge-readme (+https://github.com/bonsaibauer/shroudforge)"

# These pages were reviewed because a mention of ShroudForge alone can also
# mean a credit, a conflict, or a mod that merely runs alongside the loader.
REVIEWED_MOD_IDS = {
    148, 185, 187, 198, 214, 221, 223, 228, 235, 240, 251, 261,
    274, 287, 288, 292, 293, 300, 304, 305, 308, 310, 315, 327,
    331, 334, 336, 339, 346, 347, 361, 368, 379, 380, 381, 399,
    400, 401, 403, 413, 417, 431, 441, 494, 542,
}

MODS_QUERY = """query($domain:String!, $offset:Int!, $count:Int!){
  mods(filter:{gameDomainName:[{value:$domain}]},
       sort:[{downloads:{direction:DESC}}], offset:$offset, count:$count){
    totalCount nodes{ modId name author summary downloads status uploader{ name } }
  }
}"""

REQUIRING_QUERY = """query($game:Int!, $mod:Int!, $offset:Int!){
  legacyMods(ids:[{gameId:$game, modId:$mod}]){ nodes{
    modRequirements{ modsRequiringThisMod(offset:$offset, count:40){
      totalCount nodes{ modId }
    } }
  } }
}"""


def graphql(query, variables):
    body = json.dumps({"query": query, "variables": variables}).encode("utf-8")
    request = urllib.request.Request(
        API, body, {"Content-Type": "application/json", "User-Agent": USER_AGENT}
    )
    try:
        with urllib.request.urlopen(request, timeout=30) as response:
            result = json.load(response)
    except (OSError, ValueError) as error:
        raise RuntimeError(f"Nexus API request failed: {error}") from error
    if result.get("errors"):
        raise RuntimeError(f"Nexus API error: {result['errors'][0]['message']}")
    return result["data"]


def fetch_mods():
    mods = []
    offset = 0
    while True:
        page = graphql(
            MODS_QUERY,
            {"domain": "enshrouded", "offset": offset, "count": PAGE_SIZE},
        )["mods"]
        nodes = page["nodes"]
        mods.extend(nodes)
        offset += PAGE_SIZE
        if not nodes or offset >= page["totalCount"]:
            break
    if len(mods) != page["totalCount"]:
        raise RuntimeError(
            f"Nexus returned {len(mods)} of {page['totalCount']} Enshrouded mods"
        )
    return mods


def fetch_requiring_ids():
    ids = set()
    offset = 0
    while True:
        nodes = graphql(
            REQUIRING_QUERY,
            {"game": GAME_ID, "mod": MOD_ID, "offset": offset},
        )["legacyMods"]["nodes"]
        if not nodes:
            raise RuntimeError("Nexus did not return the ShroudForge mod")
        page = nodes[0]["modRequirements"]["modsRequiringThisMod"]
        ids.update(int(mod["modId"]) for mod in page["nodes"])
        offset += 40
        if not page["nodes"] or offset >= page["totalCount"]:
            return ids


def fetch_github_downloads():
    total = 0
    page_number = 1
    headers = {"Accept": "application/vnd.github+json", "User-Agent": USER_AGENT}
    token = os.environ.get("GITHUB_TOKEN")
    if token:
        headers["Authorization"] = f"Bearer {token}"
    while True:
        request = urllib.request.Request(
            f"{GITHUB_RELEASES}?per_page=100&page={page_number}",
            headers=headers,
        )
        try:
            with urllib.request.urlopen(request, timeout=30) as response:
                releases = json.load(response)
        except (OSError, ValueError) as error:
            raise RuntimeError(f"GitHub releases request failed: {error}") from error
        if not isinstance(releases, list):
            raise RuntimeError("GitHub did not return a release list")
        for release in releases:
            for asset in release.get("assets", []):
                if not asset["name"].lower().endswith(".sha256"):
                    total += asset["download_count"]
        if len(releases) < 100:
            return total
        page_number += 1


def cell(value):
    value = html.unescape(str(value or ""))
    value = re.sub(r"\s+", " ", value).strip()
    return (value.replace("\\", "\\\\").replace("|", "\\|")
            .replace("<", "&lt;").replace(">", "&gt;"))


def summary(value):
    value = cell(value)
    if len(value) <= 120:
        return value
    return value[:117].rsplit(" ", 1)[0].rstrip(" ,;:") + "…"


def compact_downloads(downloads):
    """Round up to the next hundred, such as 10,5k or 10,6k."""
    if downloads < 1000:
        return str(downloads)
    rounded = ((downloads + 99) // 100) * 100
    whole, remainder = divmod(rounded, 1000)
    return f"{whole}{',' + str(remainder // 100) if remainder else ''}k"


def table_rows(mods, start_rank=1):
    rows = ["| # | Mod | Author | What it does | Downloads |",
            "| ---: | --- | --- | --- | ---: |"]
    for rank, mod in enumerate(mods, start_rank):
        mod_id = int(mod["modId"])
        url = f"https://www.nexusmods.com/enshrouded/mods/{mod_id}"
        author = mod.get("author") or (mod.get("uploader") or {}).get("name") or ""
        rows.append(
            f"| {rank} | [{cell(mod['name'])}]({url}) | {cell(author)} | "
            f"{summary(mod.get('summary'))} | {mod.get('downloads') or 0:,} |"
        )
    return rows


def render_table(mods, date):
    first, rest = mods[:12], mods[12:]
    lines = [
        f"**{len(mods)} ShroudForge mods** on Nexus Mods as of {date}. "
        "Includes mods that list ShroudForge as a requirement or offer a ShroudForge edition.",
        "",
        *table_rows(first),
    ]
    if rest:
        lines += [
            "", "<details>",
            f"<summary>{len(rest)} more ShroudForge mods</summary>",
            "", *table_rows(rest, 13), "", "</details>",
        ]
    return "\n".join(lines)


def replace_region(text, marker, body, newline):
    begin = f"<!-- {marker}:begin -->"
    end = f"<!-- {marker}:end -->"
    if text.count(begin) != 1 or text.count(end) != 1:
        raise RuntimeError(f"README.md needs exactly one {begin} and {end}")
    before, remaining = text.split(begin, 1)
    old, after = remaining.split(end, 1)
    if not old.startswith(newline) or not old.endswith(newline):
        raise RuntimeError(f"README.md has malformed {marker} markers")
    return before + begin + newline + body.replace("\n", newline) + newline + end + after


def main():
    github_downloads = fetch_github_downloads()
    mods = fetch_mods()
    own = next((mod for mod in mods if int(mod["modId"]) == MOD_ID), None)
    if not own or not own.get("downloads"):
        raise RuntimeError("Nexus returned no ShroudForge download count")
    requiring = fetch_requiring_ids()
    wanted = REVIEWED_MOD_IDS | requiring
    selected = [mod for mod in mods if int(mod["modId"]) in wanted
                and (mod.get("status") or "published") == "published"]
    selected.sort(key=lambda mod: -(mod.get("downloads") or 0))
    selected_ids = {int(mod["modId"]) for mod in selected}
    missing = REVIEWED_MOD_IDS - selected_ids
    if missing:
        raise RuntimeError(f"Reviewed Nexus mods missing or unpublished: {sorted(missing)}")
    downloads = own["downloads"]
    badge_label = compact_downloads(downloads)
    badge_count = quote(badge_label, safe="")
    nexus_badge = (
        "[![Nexus downloads]"
        f"(https://img.shields.io/badge/Nexus%20downloads-{badge_count}-orange)]"
        f"(https://www.nexusmods.com/enshrouded/mods/{MOD_ID})"
    )
    github_badge = (
        "[![GitHub downloads]"
        f"(https://img.shields.io/badge/GitHub%20downloads-"
        f"{quote(compact_downloads(github_downloads), safe='')}-blue)]"
        "(https://github.com/bonsaibauer/shroudforge/releases)"
    )
    date = datetime.datetime.now(datetime.timezone.utc).strftime("%d %B %Y").lstrip("0")
    original_bytes = README.read_bytes()
    old = original_bytes.decode("utf-8")
    newline = "\r\n" if "\r\n" in old else "\n"
    new = replace_region(old, "github:downloads", github_badge, newline)
    new = replace_region(new, "nexus:downloads", nexus_badge, newline)
    new = replace_region(new, "nexus:mods", render_table(selected, date), newline)
    if new != old:
        if README.read_bytes() != original_bytes:
            raise RuntimeError("README.md changed during update; run the script again")
        README.write_bytes(new.encode("utf-8"))
    print(f"README.md {'updated' if new != old else 'unchanged'}: "
          f"{compact_downloads(github_downloads)} GitHub downloads "
          f"({github_downloads:,} exact, excluding .sha256), "
          f"{badge_label} Nexus downloads ({downloads:,} exact), "
          f"{len(selected)} ShroudForge mods")


if __name__ == "__main__":
    try:
        main()
    except (RuntimeError, KeyError, TypeError, urllib.error.URLError) as error:
        print(f"update_readme_nexus: {error}", file=sys.stderr)
        sys.exit(1)

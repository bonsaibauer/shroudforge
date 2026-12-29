import { isStandaloneZipRetired, releasePackages } from "./github-releases.mjs";

const states = new Set(["available", "missing", "unavailable", "invalid"]);
const statuses = new Set(["clean", "findings", "warning", "incomplete"]);
const scannerStatuses = new Set(["clean", "findings", "warning", "error", "skipped", "unknown"]);
const jobResults = new Set(["success", "failure", "cancelled", "skipped", "unknown"]);
const scannerIds = ["trivy-source", "defender", "trivy-release", "clamav", "virustotal"];
const requiredScannerIds = ["trivy-source", "trivy-release", "virustotal"];
const statisticKeys = ["malicious", "suspicious", "undetected", "harmless", "timeout", "confirmed_timeout", "failure", "type_unsupported", "other"];
const isHash = value => typeof value === "string" && /^[a-f0-9]{64}$/.test(value);

function assert(condition, message) {
  if (!condition) throw new Error(message);
}

export function validateSecurityCatalog({ releases, securityReports, links, tags, repository }) {
  assert(securityReports && typeof securityReports === "object" && !Array.isArray(securityReports), "Website security summaries are missing.");
  assert(Object.keys(securityReports).length === releases.length, "Every release needs an explicit security summary.");
  const rendered = new Set(tags.map(tag => tag.attributes["data-security-release"]).filter(Boolean));
  let available = 0;
  for (const release of releases) {
    const summary = securityReports[release.tag];
    assert(summary && states.has(summary.state) && statuses.has(summary.status), `Invalid security summary: ${release.tag}`);
    assert(rendered.has(release.tag), `Security summary is not rendered: ${release.tag}`);
    if (summary.state !== "available") assert(summary.status === "incomplete", "Missing or invalid reports must never appear clean.");
    if (summary.lookupUrl) {
      assert(isHash(summary.archiveSha256) && summary.lookupUrl === `https://www.virustotal.com/gui/file/${summary.archiveSha256}`, "VirusTotal lookups must use the published loader checksum.");
      assert(links.has(summary.lookupUrl), `VirusTotal lookup is not rendered: ${release.tag}`);
    }
    if (summary.state === "available") {
      available++;
      const standaloneZipVerified = release.asset ? isHash(summary.archiveSha256) :
        isStandaloneZipRetired(release.version) || summary.virusTotal?.blocked?.includes("windows-x64");
      assert(release.securityReport && isHash(summary.bundleSha256) && standaloneZipVerified,
        "Available security evidence must identify its verified archives.");
      assert(summary.workflowUrl === `https://github.com/${repository}/actions/runs/${release.build}`, "Security workflow must match the release build.");
      assert(links.has(summary.workflowUrl), `Security workflow is not linked: ${release.tag}`);
      assert(Array.isArray(summary.scanners) && requiredScannerIds.every(id => summary.scanners.some(scanner => scanner.id === id)), "Security summary must include the active Trivy and VirusTotal scopes.");
      assert(summary.scanners.every(scanner => scannerIds.includes(scanner.id)), "Security summary contains an unsupported scanner scope.");
      assert(new Set(summary.scanners.map(scanner => scanner.id)).size === summary.scanners.length, "Security scanner scopes must be unique.");
      for (const scanner of summary.scanners) {
        assert(scannerIds.includes(scanner.id) && scannerStatuses.has(scanner.status) && jobResults.has(scanner.jobResult), "Security scanner state is invalid.");
        assert(scanner.findingCount === null || (Number.isSafeInteger(scanner.findingCount) && scanner.findingCount >= 0), "Security finding counts must be explicit nonnegative values or unknown.");
        if (scanner.jobResult !== "success") assert(summary.status === "incomplete", "An unsuccessful scanner job must leave the overall evidence incomplete.");
        if (["error", "skipped", "unknown"].includes(scanner.status)) assert(scanner.findingCount === null, "Unfinished scans must not imply zero findings.");
      }
    }
    if (summary.virusTotal) {
      const packages = releasePackages(release);
      const files = summary.virusTotal.files;
      assert(summary.state === "available" && Array.isArray(files) && files.length === packages.length, "VirusTotal must account for every published package.");
      assert(new Set(files.map(file => file.archive)).size === packages.length, "VirusTotal package entries must be unique.");
      for (const vt of files) {
        assert(packages.some(file => file.name === vt.archive) && scannerStatuses.has(vt.status), "VirusTotal package identity or status is invalid.");
        assert(vt.sha256 === summary.packageSha256[vt.archive], "VirusTotal results must match their own published package checksum.");
        assert(vt.url === (isHash(vt.sha256) ? `https://www.virustotal.com/gui/file/${vt.sha256}` : null), "VirusTotal package links must use verified checksums.");
        if (vt.stats) {
          assert(isHash(vt.sha256) && ["clean", "findings", "warning"].includes(vt.status), "Completed VirusTotal results require verified package identity.");
          assert(statisticKeys.every(key => Number.isSafeInteger(vt.stats[key]) && vt.stats[key] >= 0), "VirusTotal engine categories must be preserved explicitly.");
        } else {
          assert(summary.status === "incomplete" && ["error", "skipped", "unknown"].includes(vt.status), "Missing package evidence must not appear clean.");
        }
        if (vt.url) assert(links.has(vt.url), `VirusTotal package result is not linked: ${vt.archive}`);
        assert(tags.some(tag => tag.attributes["data-security-package"] === vt.archive), `VirusTotal package details are not rendered: ${vt.archive}`);
      }
    }
  }
  return available;
}

import { createHash } from "node:crypto";
import { unzipSync } from "fflate";
import { isStandaloneZipRetired, platformDefinitions, releasePackages, releasePackageLabel, validateRepository } from "./github-releases.mjs";

const maximumReportBytes = 10 * 1024 * 1024;
const maximumUnifiedReportBytes = 16 * 1024 * 1024;
const maximumExpandedReportBytes = 64 * 1024 * 1024;
const maximumChecksumBytes = 4096;
const unifiedReportPath = "unified/release-security-report.json";
const scanStatuses = new Set(["clean", "findings", "warning", "error", "skipped", "unknown"]);
const jobStatuses = new Set(["success", "failure", "cancelled", "skipped", "unknown"]);
const statKeys = ["malicious", "suspicious", "undetected", "harmless", "timeout", "confirmed_timeout", "failure", "type_unsupported", "other"];
const definitions = [
  { id: "trivy-source", name: "Trivy", scope: "Source code and dependencies", job: "trivy_filesystem" },
  { id: "defender", name: "Microsoft Defender Antivirus", scope: "Release ZIP files and extracted contents", job: "defender" },
  { id: "trivy-release", name: "Trivy", scope: "Release package", job: "release_scanners" },
  { id: "clamav", name: "ClamAV", scope: "Release ZIP files and extracted contents", job: "clamav" },
  { id: "virustotal", name: "VirusTotal", scope: "Published runtime, desktop and CLI packages", job: "virustotal" },
];
const requiredScannerIds = new Set(["trivy-source", "trivy-release", "virustotal"]);

class EvidenceError extends Error {
  constructor(state, message) {
    super(message);
    this.state = state;
  }
}

function object(value) {
  return value !== null && typeof value === "object" && !Array.isArray(value);
}

function sha256(value) {
  return typeof value === "string" && /^[a-f\d]{64}$/i.test(value) ? value.toLowerCase() : null;
}

function count(value) {
  return Number.isSafeInteger(value) && value >= 0;
}

function requireValid(condition, message = "The published security report is malformed.") {
  if (!condition) throw new EvidenceError("invalid", message);
}

function summary(state, message, { archiveSha256 = null, bundleSha256 = null, packageSha256 = {} } = {}) {
  archiveSha256 = sha256(archiveSha256);
  return {
    state,
    status: "incomplete",
    message,
    scanners: [],
    virusTotal: null,
    lookupUrl: archiveSha256 ? `https://www.virustotal.com/gui/file/${archiveSha256}` : null,
    workflowUrl: null,
    archiveSha256,
    bundleSha256: sha256(bundleSha256),
    packageSha256,
  };
}

function scannerId(report) {
  if (report.scanner === "Trivy" && report.target === "Source code and dependencies") return "trivy-source";
  if (report.scanner === "Trivy" && report.target === "Release package") return "trivy-release";
  if (report.scanner === "Microsoft Defender Antivirus") return "defender";
  if (report.scanner === "ClamAV") return "clamav";
  if (report.scanner === "VirusTotal") return "virustotal";
  return null;
}

function normalizeScanner(raw, definition, jobResults) {
  const job = definition.id === "clamav"
    ? jobResults.clamav ?? jobResults.release_scanners
    : jobResults[definition.job];
  const jobResult = jobStatuses.has(job) ? job : "unknown";
  let status = scanStatuses.has(raw?.status) ? raw.status : "unknown";
  const rawCount = definition.id === "defender" ? raw?.detection_count : raw?.finding_count;
  if (rawCount !== undefined && rawCount !== null) requireValid(count(rawCount));
  let findingCount = rawCount ?? null;
  if (raw?.scanned_file_count !== undefined && raw.scanned_file_count !== null) requireValid(count(raw.scanned_file_count));
  if (raw?.counts !== undefined) {
    requireValid(object(raw.counts));
    for (const value of Object.values(raw.counts)) requireValid(count(value));
  }
  if (status === "clean") {
    requireValid(findingCount === null || findingCount === 0, "The security report contains conflicting scan results.");
    if (findingCount === null) status = "unknown";
    if (definition.id === "defender" && raw.signature_update_status === "warning") status = "warning";
  }
  if (["error", "skipped", "unknown"].includes(status)) findingCount = null;
  return {
    id: definition.id,
    name: definition.name,
    scope: definition.scope,
    status,
    findingCount,
    jobResult,
    scannedFileCount: raw?.scanned_file_count ?? null,
  };
}

function analysisDate(value) {
  if (value === undefined || value === null) return null;
  const date = typeof value === "number" ? new Date(value * 1000) : typeof value === "string" ? new Date(value) : null;
  requireValid(date && Number.isFinite(date.getTime()), "VirusTotal analysis date is invalid.");
  return date.toISOString();
}

function normalizeVirusTotalFile(file, asset, expectedHash) {
  const result = {
    archive: asset.name, label: releasePackageLabel(asset), group: asset.group,
    sha256: expectedHash, url: expectedHash ? `https://www.virustotal.com/gui/file/${expectedHash}` : null,
    status: "unknown", stats: null, analysisDate: null,
  };
  if (!file) return result;
  requireValid(scanStatuses.has(file.status), "VirusTotal package status is invalid.");
  if (!expectedHash) return result;
  const unfinished = ["error", "skipped", "unknown"].includes(file.status);
  if (!file.sha256 && unfinished) return { ...result, status: file.status };
  requireValid(sha256(file.sha256) === expectedHash, "VirusTotal package checksum does not match the published release.");
  requireValid(file.report_url === result.url, "VirusTotal report URL does not match the package checksum.");
  if (unfinished) {
    requireValid(file.stats === null || file.stats === undefined, "Unfinished VirusTotal results must not claim completed statistics.");
    return { ...result, status: file.status };
  }
  requireValid(object(file.stats), "VirusTotal analysis statistics are missing.");
  const stats = {};
  for (const key of statKeys) {
    requireValid(count(file.stats[key]), "VirusTotal analysis statistics are invalid.");
    stats[key] = file.stats[key];
  }
  const expectedStatus = stats.malicious > 0 ? "findings" : stats.suspicious > 0 ? "warning" : "clean";
  requireValid(file.status === expectedStatus, "VirusTotal package status conflicts with its analysis statistics.");
  if (file.finding_count !== undefined) requireValid(count(file.finding_count) && file.finding_count === stats.malicious + stats.suspicious);
  if (file.api_response !== undefined) {
    const response = file.api_response;
    requireValid(object(response) && object(response.data) && object(response.data.attributes), "VirusTotal raw analysis metadata is malformed.");
    const attributes = response.data.attributes;
    if (attributes.status !== undefined) requireValid(attributes.status === "completed", "VirusTotal analysis has not completed.");
    const metadata = response.meta?.file_info;
    if (metadata?.sha256 !== undefined) requireValid(sha256(metadata.sha256) === expectedHash, "VirusTotal analysis identifies a different package checksum.");
    if (metadata?.size !== undefined) requireValid(count(metadata.size) && (asset.size === undefined || metadata.size === asset.size), "VirusTotal analysis identifies a different package size.");
    const rawStats = attributes.last_analysis_stats ?? attributes.stats;
    if (rawStats !== undefined) {
      requireValid(object(rawStats));
      for (const key of statKeys) {
        const rawKey = key === "confirmed_timeout" ? "confirmed-timeout" : key === "type_unsupported" ? "type-unsupported" : key;
        const value = rawStats[rawKey] ?? 0;
        requireValid(count(value) && value === stats[key], "VirusTotal raw statistics conflict with the report.");
      }
    }
  }
  return { ...result, status: expectedStatus, stats, analysisDate: analysisDate(file.analysis_date) };
}

function normalizeVirusTotal(report, release, hashes) {
  const packages = releasePackages(release);
  const inventory = new Map(packages.map(file => [file.name, file]));
  requireValid(inventory.size === packages.length, "Published package names are ambiguous.");
  const evidence = new Map();
  const withheld = new Map();
  const blocked = report?.policy?.blocked_platforms ?? [];
  requireValid(Array.isArray(blocked));
  if (blocked.length) {
    const policy = report.policy;
    requireValid(release.prerelease && policy.partial_publication_allowed === true && !policy.malicious_blocks_publication,
      "A platform hold cannot be published as a stable release.");
    const definitions = platformDefinitions(release.version, release.build);
    for (const target of blocked) {
      const entries = definitions.filter(file => file.platform === target);
      requireValid(entries.length && count(policy.malicious_blocking_threshold) && policy.malicious_blocking_threshold > 0);
      for (const file of entries) {
        requireValid(!inventory.has(file.name) && !withheld.has(file.name), "Blocked package appears in downloads.");
        withheld.set(file.name, file);
      }
    }
    requireValid(Array.isArray(policy.withheld_packages) && policy.withheld_packages.length === withheld.size &&
      [...withheld.keys()].every(name => policy.withheld_packages.includes(name)));
  }
  requireValid(isStandaloneZipRetired(release.version) || release.asset || blocked.includes("windows-x64"),
    "Missing standalone ZIP without a release hold.");
  if (report) {
    requireValid(Array.isArray(report.files) || ["error", "skipped", "unknown"].includes(report.status), "VirusTotal package evidence is missing.");
    for (const file of report.files || []) {
      requireValid(object(file) && (inventory.has(file.archive) || withheld.has(file.archive)), "VirusTotal evidence belongs to a different release package.");
      requireValid(!evidence.has(file.archive), "VirusTotal package evidence is duplicated.");
      evidence.set(file.archive, file);
    }
    if (report.archive_count !== undefined) requireValid(report.archive_count === evidence.size, "VirusTotal package count conflicts with its evidence.");
  }
  const files = packages.map(asset => normalizeVirusTotalFile(evidence.get(asset.name), asset, sha256(hashes[asset.name])));
  // Withheld files participate in the original totals but never produce download or lookup links.
  const heldResults = [...withheld.values()].map(asset => {
    const file = evidence.get(asset.name);
    const result = normalizeVirusTotalFile(file, asset, sha256(file?.sha256));
    requireValid(result.stats);
    return result;
  });
  for (const target of blocked) {
    const total = heldResults.filter(file => withheld.get(file.archive).platform === target)
      .reduce((sum, file) => sum + file.stats.malicious, 0);
    requireValid(total >= report.policy.malicious_blocking_threshold && total === report.policy.malicious_by_platform[target]);
  }
  if (report && [...evidence.keys()].every(name => withheld.has(name) || sha256(hashes[name]))) {
    const allResults = [...files, ...heldResults];
    const sums = Object.fromEntries(statKeys.map(key => [key, allResults.reduce((total, file) => total + (file.stats?.[key] || 0), 0)]));
    for (const [key, expected] of [["finding_count", sums.malicious + sums.suspicious], ["malicious_count", sums.malicious], ["suspicious_count", sums.suspicious], ["undetected_count", sums.undetected], ["harmless_count", sums.harmless]]) {
      if (report[key] !== undefined && report[key] !== null) requireValid(count(report[key]) && report[key] === expected, "VirusTotal totals conflict with the package analyses.");
    }
    if (["clean", "findings", "warning"].includes(report.status)) {
      requireValid(evidence.size > 0 && files.filter(file => evidence.has(file.archive)).every(file => file.stats), "VirusTotal summary claims completion without completed package results.");
      const expectedStatus = sums.malicious > 0 ? "findings" : sums.suspicious > 0 ? "warning" : "clean";
      requireValid(report.status === expectedStatus, "VirusTotal summary conflicts with its package statistics.");
    }
  }
  return { files, blocked };
}

export function normalizeSecurityReport(report, release, repository, checksums = {}) {
  const context = {
    archiveSha256: sha256(checksums.archiveSha256), bundleSha256: sha256(checksums.bundleSha256),
    packageSha256: Object.fromEntries(releasePackages(release).map(file => [file.name, sha256(file.name === release.asset?.name ? checksums.archiveSha256 : checksums.packageSha256?.[file.name])])),
  };
  if (!release.securityReport) return summary("missing", "No security report was published for this release.", context);
  try {
    requireValid((!release.asset || context.archiveSha256) && context.bundleSha256, "The release security checksums are missing or invalid.");
    requireValid(object(report) && Array.isArray(report.scanners) && object(report.job_results));
    requireValid(report.repository === repository && report.version === release.version && report.run_id === release.build,
      "The security report does not belong to this repository, version and build.");
    const reports = new Map();
    for (const scanner of report.scanners) {
      requireValid(object(scanner));
      const id = scannerId(scanner);
      if (id) {
        requireValid(!reports.has(id), "The security report contains duplicate scanner results.");
        reports.set(id, scanner);
      }
    }
    const activeDefinitions = definitions.filter(definition => requiredScannerIds.has(definition.id) || reports.has(definition.id));
    const scanners = activeDefinitions.map(definition => normalizeScanner(reports.get(definition.id), definition, report.job_results));
    const virusTotal = normalizeVirusTotal(reports.get("virustotal"), release, context.packageSha256);
    const workflowUrl = `https://github.com/${repository}/actions/runs/${release.build}`;
    requireValid(report.report_artifact_url === undefined || report.report_artifact_url === null || report.report_artifact_url === workflowUrl,
      "The security report workflow URL does not match its build.");
    let incomplete = report.job_results.build_and_package !== "success" ||
      scanners.some(scanner => ["error", "skipped", "unknown"].includes(scanner.status) || scanner.jobResult !== "success") || virusTotal.files.some(file => !file.stats);
    for (const raw of reports.values()) {
      if (raw.scan_step_outcome !== undefined && raw.scan_step_outcome !== "success") incomplete = true;
      if (raw.sarif_upload_status !== undefined && raw.sarif_upload_status !== "success") incomplete = true;
    }
    const status = incomplete ? "incomplete" : scanners.some(scanner => scanner.status === "findings") ? "findings" : scanners.some(scanner => scanner.status === "warning") ? "warning" : "clean";
    const message = {
      incomplete: "Some scan evidence is missing, unsuccessful or incomplete. Review the individual results.",
      findings: "The published scan report contains findings. Review the individual results and VirusTotal analysis.",
      warning: "The published scan report contains advisory warnings. Review the individual results.",
      clean: "No findings reported.",
    }[status];
    const notice = virusTotal.blocked.length ? ` Withheld after scanning: ${virusTotal.blocked.join(", ")}.` : "";
    return { ...summary("available", message + notice, context), status, scanners, virusTotal, workflowUrl };
  } catch (error) {
    return summary("invalid", error instanceof EvidenceError ? error.message : "The published security report is malformed.", context);
  }
}

function validDownloadUrl(value, repository, release, name) {
  try {
    const url = new URL(value);
    return url.protocol === "https:" && url.hostname === "github.com" && !url.port && !url.username && !url.password &&
      !url.search && !url.hash && decodeURIComponent(url.pathname) === `/${repository}/releases/download/${release.tag}/${name}`;
  } catch {
    return false;
  }
}

async function fetchBytes(url, maximumBytes) {
  let response;
  try {
    response = await fetch(url, { signal: AbortSignal.timeout(15_000), headers: { "User-Agent": "ShroudForge-download-website" } });
  } catch {
    throw new EvidenceError("unavailable", "Published security evidence could not be downloaded.");
  }
  if (!response.ok) {
    await response.body?.cancel();
    throw new EvidenceError("unavailable", "Published security evidence is temporarily unavailable.");
  }
  const length = Number(response.headers.get("content-length"));
  if (length > maximumBytes) {
    await response.body?.cancel();
    throw new EvidenceError("invalid", "Published security evidence exceeds the permitted size.");
  }
  if (!response.body) throw new EvidenceError("unavailable", "Published security evidence has no readable response body.");
  const reader = response.body.getReader();
  const chunks = [];
  let size = 0;
  try {
    while (true) {
      const { done, value } = await reader.read();
      if (done) break;
      size += value.byteLength;
      if (size > maximumBytes) {
        await reader.cancel();
        throw new EvidenceError("invalid", "Published security evidence exceeds the permitted size.");
      }
      chunks.push(value);
    }
  } catch (error) {
    if (error instanceof EvidenceError) throw error;
    throw new EvidenceError("unavailable", "Published security evidence could not be read completely.");
  }
  const bytes = new Uint8Array(size);
  let offset = 0;
  for (const chunk of chunks) {
    bytes.set(chunk, offset);
    offset += chunk.byteLength;
  }
  return bytes;
}

function parseChecksum(bytes, expectedName) {
  let text;
  try {
    text = new TextDecoder("utf-8", { fatal: true }).decode(bytes).trimEnd();
  } catch {
    throw new EvidenceError("invalid", "A published checksum file is malformed.");
  }
  const match = text.match(/^([a-f\d]{64})[ \t]+\*?([^\r\n]+)$/i);
  requireValid(match && match[2] === expectedName, "A published checksum file does not identify the expected archive.");
  return match[1].toLowerCase();
}

function readUnifiedReport(bytes) {
  let selected = 0;
  let totalSize = 0;
  try {
    const files = unzipSync(bytes, { filter: file => {
      requireValid(count(file.size) && count(file.originalSize));
      totalSize += file.originalSize;
      requireValid(totalSize <= maximumExpandedReportBytes && file.size <= maximumReportBytes, "The uncompressed security report exceeds the permitted size.");
      if (file.name !== unifiedReportPath) return false;
      requireValid(file.originalSize <= maximumUnifiedReportBytes, "The uncompressed unified security report exceeds the permitted size.");
      selected += 1;
      requireValid(selected === 1, "The security report bundle contains duplicate unified reports.");
      return true;
    } });
    requireValid(selected === 1 && files[unifiedReportPath]?.byteLength <= maximumUnifiedReportBytes, "The security report bundle does not contain its unified JSON report.");
    return JSON.parse(new TextDecoder("utf-8", { fatal: true }).decode(files[unifiedReportPath]));
  } catch (error) {
    if (error instanceof EvidenceError) throw error;
    throw new EvidenceError("invalid", "The published security report bundle is malformed.");
  }
}

async function readReleaseReport(release, repository) {
  const context = { archiveSha256: null, bundleSha256: null, packageSha256: {} };
  if (release.asset) {
    try {
      requireValid(release.checksum?.name === `${release.asset.name}.sha256` && validDownloadUrl(release.checksum.url, repository, release, release.checksum.name),
        "The release checksum URL is invalid.");
      context.archiveSha256 = parseChecksum(await fetchBytes(release.checksum.url, maximumChecksumBytes), release.asset.name);
      context.packageSha256[release.asset.name] = context.archiveSha256;
    } catch (error) {
      if (!release.securityReport) return summary("missing", "No security report was published and the release checksum could not be verified.");
      return summary(error instanceof EvidenceError ? error.state : "unavailable", error instanceof EvidenceError ? error.message : "Published security evidence could not be read.");
    }
  }
  for (const file of release.downloads || []) {
    context.packageSha256[file.name] = null;
    try {
      requireValid(file.checksum?.name === `${file.name}.sha256` && validDownloadUrl(file.checksum.url, repository, release, file.checksum.name));
      context.packageSha256[file.name] = parseChecksum(await fetchBytes(file.checksum.url, maximumChecksumBytes), file.name);
    } catch {
      // Other packages retain their verified evidence. This package cannot
      // expose a report or lookup until its own sidecar can be verified.
    }
  }
  if (!release.securityReport) return summary("missing", "No security report was published. VirusTotal links only look up the verified package checksums.", context);
  try {
    const reportName = `security-report-${release.version}-${release.build}.zip`;
    requireValid(release.securityReport.name === reportName && validDownloadUrl(release.securityReport.url, repository, release, reportName),
      "The published security report URL is invalid.");
    context.bundleSha256 = parseChecksum(await fetchBytes(`${release.securityReport.url}.sha256`, maximumChecksumBytes), reportName);
    const bytes = await fetchBytes(release.securityReport.url, maximumReportBytes);
    requireValid(createHash("sha256").update(bytes).digest("hex") === context.bundleSha256, "The security report bundle checksum does not match its published checksum.");
    return normalizeSecurityReport(readUnifiedReport(bytes), release, repository, context);
  } catch (error) {
    return summary(error instanceof EvidenceError ? error.state : "invalid", error instanceof EvidenceError ? error.message : "The published security evidence is malformed.", context);
  }
}

export async function readSecurityReports(releases, repository) {
  validateRepository(repository);
  const results = new Array(releases.length);
  let next = 0;
  await Promise.all(Array.from({ length: Math.min(4, releases.length) }, async () => {
    while (next < releases.length) {
      const index = next++;
      results[index] = await readReleaseReport(releases[index], repository);
    }
  }));
  const summaries = Object.fromEntries(releases.map((release, index) => [release.tag, results[index]]));
  const counts = {};
  for (const result of results) counts[result.state] = (counts[result.state] || 0) + 1;
  console.log(`Read release security evidence: ${Object.entries(counts).map(([state, total]) => `${total} ${state}`).join(", ") || "no releases"}.`);
  return summaries;
}

import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import test from "node:test";
import { zipSync, strToU8 } from "fflate";
import { normalizeSecurityReport, readSecurityReports } from "../tools/security-reports.mjs";
import { renderSecurityRow, renderVirusTotalLink } from "../src/render-security.mjs";
import { normalizeReleases, releasePackages } from "../tools/github-releases.mjs";
import { validateSecurityCatalog } from "../tools/validate-security.mjs";
import { renderPage } from "../src/render-page.mjs";
import config from "../config.mjs";

const repository = "example/shroudforge";
const archiveSha256 = "a".repeat(64);
const bundleSha256 = "b".repeat(64);
const checksums = { archiveSha256, bundleSha256 };

function releaseFixture(build = "42", version = "1.2.3") {
  const tag = `v${version}-build.${build}`;
  const base = `https://github.com/${repository}/releases/download/${tag}`;
  const name = `shroudforge-${version}-${build}.zip`;
  const reportName = `security-report-${version}-${build}.zip`;
  return {
    tag, version, build, prerelease: false,
    asset: { name, url: `${base}/${name}`, size: 1234, downloadCount: 0 },
    checksum: { name: `${name}.sha256`, url: `${base}/${name}.sha256` },
    securityReport: { name: reportName, url: `${base}/${reportName}` },
  };
}

function reportFixture(version = "1.2.3") {
  const stats = {
    malicious: 0, suspicious: 0, undetected: 66, harmless: 0,
    timeout: 1, confirmed_timeout: 0, failure: 1, type_unsupported: 7, other: 0,
  };
  return {
    repository, version, run_id: "42", ref: version, commit_sha: "c".repeat(40),
    report_artifact_url: `https://github.com/${repository}/actions/runs/42`,
    job_results: { build_and_package: "success", trivy_filesystem: "success", release_scanners: "success", virustotal: "success" },
    scanners: [
      { scanner: "Trivy", target: "Source code and dependencies", status: "clean", finding_count: 0, scan_step_outcome: "success", sarif_upload_status: "success" },
      { scanner: "Trivy", target: "Release package", status: "clean", finding_count: 0, scan_step_outcome: "success", sarif_upload_status: "success" },
      {
        scanner: "VirusTotal", status: "clean", finding_count: 0, malicious_count: 0, suspicious_count: 0,
        files: [{
          archive: `shroudforge-${version}-42.zip`, sha256: archiveSha256, status: "clean", finding_count: 0,
          report_url: `https://www.virustotal.com/gui/file/${archiveSha256}`, stats,
          analysis_date: 1793669673,
          api_response: { data: { attributes: { status: "completed" } }, meta: { file_info: { sha256: archiveSha256, size: 1234 } } },
        }],
      },
    ],
  };
}

function normalize(report = reportFixture(), release = releaseFixture(), hashes = checksums) {
  return normalizeSecurityReport(report, release, repository, hashes);
}

function multiPackageFixture(version = "1.2.3") {
  const release = releaseFixture("42", version);
  const report = reportFixture(version);
  const hashes = { ...checksums, packageSha256: {} };
  const definitions = [
    ["windows", "x64 Installer", "desktop", "windows-x64.exe"],
    ["windows", "ARM64 Installer", "desktop", "windows-arm64.exe"],
    ["linux", "x64 AppImage", "desktop", "linux-x64.appimage"],
    ["linux", "x64 DEB", "desktop", "linux-x64.deb"],
    ["linux", "ARM64 AppImage", "desktop", "linux-arm64.appimage"],
    ["linux", "ARM64 DEB", "desktop", "linux-arm64.deb"],
    ["macos", "Universal DMG", "desktop", "macos-universal.dmg"],
    ...["windows-x64.exe", "windows-arm64.exe", "linux-x64", "linux-arm64", "macos-universal"].map(target => ["tools", `CLI ${target}`, "cli", target]),
    ["tools", "Managed client ZIP", "client", null],
    ["tools", "Dedicated server ZIP", "server", null],
  ];
  release.downloads = definitions.map(([group, label, kind, target]) => {
    const name = `${kind}-shroudforge-${version}-42${target ? `-${target}` : '.zip'}`;
    const digest = createHash("sha256").update(name).digest("hex");
    hashes.packageSha256[name] = digest;
    const file = structuredClone(report.scanners[2].files[0]);
    Object.assign(file, { archive: name, sha256: digest, report_url: `https://www.virustotal.com/gui/file/${digest}` });
    file.api_response.meta.file_info.sha256 = digest;
    report.scanners[2].files.push(file);
    const url = `${release.asset.url.slice(0, release.asset.url.lastIndexOf('/') + 1)}${name}`;
    return { name, group, label, size: 1234, url, checksum: { name: `${name}.sha256`, url: `${url}.sha256` } };
  });
  if (version === "1.9.0") {
    release.asset = release.checksum = hashes.archiveSha256 = null;
    report.scanners[2].files.shift();
  }
  report.scanners[2].archive_count = report.scanners[2].files.length;
  return { release, report, hashes };
}

function githubReleaseFixture(release, files, prerelease) {
  const tag = prerelease ? release.tag.replace("-build.", "-dev.") : release.tag;
  const assets = files.flatMap(file => ["", ".sha256"].map(suffix => ({ name: file.name + suffix, state: "uploaded",
    browser_download_url: file.url.replace(release.tag, tag) + suffix, size: 1234, download_count: 0 })));
  return { tag_name: tag, assets, prerelease, draft: false,
    html_url: `https://github.com/${repository}/releases/tag/${tag}`, published_at: "2026-12-17T00:00:00Z" };
}

for (const [version, target] of [["1.2.3", "windows-x64"], ["1.2.3", "linux-x64"], ["1.9.0", "windows-x64"]]) {
  test(`${version} partial release keeps verified evidence without publishing ${target}`, () => {
    const { release, report, hashes } = multiPackageFixture(version);
    const vt = report.scanners[2];
    const held = vt.files.filter(file => file.archive.includes(target) ||
      (target === "windows-x64" && file.archive.endsWith(".zip")));
    const names = held.map(file => file.archive);
    for (const file of held.slice(0, 2)) {
      file.stats.malicious = file.finding_count = 1;
      file.status = "findings";
    }
    vt.status = "findings";
    vt.finding_count = vt.malicious_count = 2;
    vt.policy = { partial_publication_allowed: true, malicious_blocks_publication: false,
      withheld_packages: names, blocked_platforms: [target], malicious_blocking_threshold: 2,
      malicious_by_platform: { [target]: 2 } };
    const files = [...releasePackages(release), release.securityReport].filter(file => !names.includes(file.name));
    const raw = githubReleaseFixture(release, files, true);
    const [partial] = normalizeReleases([raw], repository);
    if (target === "windows-x64") hashes.archiveSha256 = null;
    const result = normalize(report, partial, hashes);
    assert.equal(result.state, "available", result.message);
    assert.equal(result.status, "findings");
    assert.ok(result.message.includes(target));
    assert.equal(result.virusTotal.files.length, vt.files.length - names.length);
    const html = renderPage({ releases: [partial], config, generatedAt: raw.published_at, siteUrl: config.siteUrl,
      securityReports: { [partial.tag]: result } });
    for (const name of names) assert.ok(!html.includes(name));
    for (const file of releasePackages(partial)) assert.ok(html.includes(file.url));
    assert.equal(normalize(report, release, checksums).state, "invalid");
    assert.equal(normalize(report, { ...partial, prerelease: false }, hashes).state, "invalid");
    vt.policy.withheld_packages.pop();
    assert.equal(normalize(report, partial, hashes).state, "invalid");
  });
}

test("1.9.0 stable and dev retain per-package evidence without a standalone ZIP", () => {
  const { release, report, hashes } = multiPackageFixture("1.9.0");
  const files = [...releasePackages(release), release.securityReport];
  for (const prerelease of [false, true]) {
    const raw = githubReleaseFixture(release, files, prerelease);
    const [published] = normalizeReleases([raw], repository);
    assert.equal(published.asset, null);
    assert.ok(published.downloads.every(file => file.checksum.name === `${file.name}.sha256`));
    const result = normalize(report, published, hashes);
    assert.equal(result.state, "available", result.message);
    assert.equal(result.status, "clean");
    assert.equal(result.archiveSha256, null);
    assert.deepEqual(result.packageSha256, hashes.packageSha256);
    const html = renderPage({ releases: [published], config, generatedAt: raw.published_at, siteUrl: config.siteUrl,
      securityReports: { [published.tag]: result } });
    const links = new Set(Array.from(html.matchAll(/href="([^"]+)"/g), match => match[1]));
    const tags = Array.from(html.matchAll(/(data-security-(?:package|release))="([^"]+)"/g),
      ([, key, value]) => ({ attributes: { [key]: value } }));
    assert.equal(validateSecurityCatalog({ releases: [published], securityReports: { [published.tag]: result },
      links, tags, repository }), 1);
    for (const name of ["client-shroudforge-1.9.0-42.zip.sha256", "security-report-1.9.0-42.zip.sha256"]) {
      const assets = raw.assets.filter(asset => asset.name !== name);
      assert.deepEqual(normalizeReleases([{ ...raw, assets }], repository), []);
    }
  }

  const standalone = releaseFixture("42", "1.9.0").asset;
  assert.deepEqual(normalizeReleases([githubReleaseFixture(release, [...files, standalone], false)], repository), []);
});

test("all platform, CLI and runtime packages retain their own verified results and rendered links", () => {
  const { release, report, hashes } = multiPackageFixture();
  const result = normalize(report, release, hashes);
  assert.equal(result.state, "available");
  assert.equal(result.status, "clean");
  assert.equal(result.virusTotal.files.length, 15);
  const html = renderSecurityRow(release, result, "fixture");
  for (const file of result.virusTotal.files) {
    assert.ok(html.includes(`data-security-package="${file.archive}"`));
    assert.ok(html.includes(`href="${file.url}"`));
    assert.ok(renderVirusTotalLink(result, { archive: file.archive, compact: true }).includes(file.url));
    assert.equal(file.stats.undetected, 66);
  }
  assert.equal(renderVirusTotalLink(result, { card: true }), "", "No single report should stand for all platforms");
  assert.ok(html.includes("Windows ARM64 Installer"));
  assert.ok(html.includes("macOS Universal DMG"));
  assert.equal(JSON.stringify(result).includes("api_response"), false);
});

test("package findings remain local and overall totals are verified across all packages", () => {
  const { release, report, hashes } = multiPackageFixture();
  const vt = report.scanners[2];
  Object.assign(vt.files[2], { status: "findings", finding_count: 1 });
  vt.files[2].stats.malicious = 1;
  Object.assign(vt, { status: "findings", finding_count: 1, malicious_count: 1 });
  const result = normalize(report, release, hashes);
  assert.equal(result.status, "findings");
  assert.equal(result.virusTotal.files.filter(file => file.status === "findings").length, 1);
  vt.malicious_count = 2;
  assert.equal(normalize(report, release, hashes).state, "invalid");
});

test("duplicate, foreign, mismatched and forged package evidence cannot provide clean results", () => {
  for (const corrupt of [
    vt => { vt.files.push(structuredClone(vt.files[1])); },
    vt => { vt.files[1].archive = "other-release.exe"; },
    vt => { vt.files[1].sha256 = archiveSha256; },
    vt => { vt.files[1].report_url = `https://evil.invalid/${vt.files[1].sha256}`; },
    vt => { vt.files[1].api_response.meta.file_info.size = 9999; },
  ]) {
    const { release, report, hashes } = multiPackageFixture();
    corrupt(report.scanners[2]);
    assert.equal(normalize(report, release, hashes).state, "invalid");
  }
});

test("missing and interrupted package analyses leave successful sibling results visible", () => {
  const { release, report, hashes } = multiPackageFixture();
  const vt = report.scanners[2];
  vt.files.pop();
  vt.archive_count--;
  Object.assign(vt.files[1], { status: "error", stats: null });
  vt.status = "error";
  report.job_results.virustotal = "cancelled";
  const result = normalize(report, release, hashes);
  assert.equal(result.state, "available");
  assert.equal(result.status, "incomplete");
  assert.equal(result.virusTotal.files.filter(file => file.stats).length, 13);
  assert.equal(result.virusTotal.files.filter(file => file.status === "error").length, 1);
  assert.equal(result.virusTotal.files.filter(file => file.status === "unknown").length, 1);
  assert.ok(renderVirusTotalLink(result, { archive: vt.files[1].archive }).includes("VirusTotal lookup"));
});

test("an unavailable package checksum prevents only that package from claiming a verified scan", () => {
  const { release, report, hashes } = multiPackageFixture();
  const missing = release.downloads[0].name;
  delete hashes.packageSha256[missing];
  const result = normalize(report, release, hashes);
  assert.equal(result.state, "available");
  assert.equal(result.status, "incomplete");
  const file = result.virusTotal.files.find(file => file.archive === missing);
  assert.equal(file.url, null);
  assert.equal(file.stats, null);
  assert.equal(result.virusTotal.files.filter(file => file.stats).length, 14);
  assert.equal(renderVirusTotalLink(result, { archive: missing }), "");
});

test("reader binds every package to its own sidecar without contacting VirusTotal", async t => {
  const { release, report, hashes } = multiPackageFixture();
  const bundle = zipSync({ "unified/release-security-report.json": strToU8(JSON.stringify(report)) });
  const bundleHash = createHash("sha256").update(bundle).digest("hex");
  const responses = new Map([
    [release.checksum.url, `${archiveSha256}  ${release.asset.name}\n`],
    [`${release.securityReport.url}.sha256`, `${bundleHash}  ${release.securityReport.name}\n`],
    [release.securityReport.url, bundle],
    ...release.downloads.map(file => [file.checksum.url, `${hashes.packageSha256[file.name]}  ${file.name}\n`]),
  ]);
  const calls = [];
  t.mock.method(globalThis, "fetch", async url => {
    calls.push(url);
    assert.ok(responses.has(url), `Unexpected request ${url}`);
    return new Response(responses.get(url));
  });
  const result = (await readSecurityReports([release], repository))[release.tag];
  assert.equal(result.status, "clean");
  assert.equal(calls.length, 17);
  assert.ok(calls.every(url => new URL(url).hostname === "github.com"));
  assert.equal(result.virusTotal.files.length, 15);
  responses.set(release.downloads[0].checksum.url, `${archiveSha256}  unrelated.exe\n`);
  const incomplete = (await readSecurityReports([release], repository))[release.tag];
  assert.equal(incomplete.state, "available");
  assert.equal(incomplete.status, "incomplete");
  assert.equal(incomplete.virusTotal.files.filter(file => file.stats).length, 14);
  assert.equal(incomplete.virusTotal.files.find(file => file.archive === release.downloads[0].name).url, null);
});

test("completed scans preserve VT engine outcomes without claiming that undetected means safe", () => {
  const result = normalize();
  assert.equal(result.state, "available");
  assert.equal(result.status, "clean");
  assert.deepEqual(result.scanners.map(scanner => scanner.id), ["trivy-source", "trivy-release", "virustotal"]);
  assert.equal(result.virusTotal.files[0].stats.undetected, 66);
  assert.equal(result.virusTotal.files[0].stats.timeout, 1);
  assert.equal(result.virusTotal.files[0].stats.failure, 1);
  assert.equal(result.virusTotal.files[0].stats.type_unsupported, 7);
  assert.equal(result.virusTotal.files[0].analysisDate, "2026-11-03T01:34:33.000Z");
  assert.equal(result.lookupUrl, `https://www.virustotal.com/gui/file/${archiveSha256}`);
  assert.equal(result.message, "No findings reported.");
  assert.equal(JSON.stringify(result).includes("api_response"), false);
});

test("optional release scanners return to the report when their jobs are enabled", () => {
  const report = reportFixture();
  report.job_results.defender = "success";
  report.job_results.clamav = "success";
  report.scanners.splice(1, 0,
    { scanner: "Microsoft Defender Antivirus", status: "clean", detection_count: 0, scanned_file_count: 128 },
    { scanner: "ClamAV", status: "clean", finding_count: 0, scanned_file_count: 129 },
  );
  const result = normalize(report);
  assert.equal(result.status, "clean");
  assert.deepEqual(result.scanners.map(scanner => scanner.id), ["trivy-source", "defender", "trivy-release", "clamav", "virustotal"]);
});

test("older release reports keep their historical Defender and ClamAV results visible", () => {
  const report = reportFixture();
  report.job_results.defender = "success";
  report.scanners.splice(1, 0, {
    scanner: "Microsoft Defender Antivirus", status: "clean", detection_count: 0, scanned_file_count: 128,
  });
  report.scanners.splice(3, 0, {
    scanner: "ClamAV", status: "clean", finding_count: 0, scanned_file_count: 129, scan_step_outcome: "success",
  });
  const result = normalize(report);
  const defender = result.scanners.find(scanner => scanner.id === "defender");
  const clamav = result.scanners.find(scanner => scanner.id === "clamav");
  assert.equal(defender.status, "clean");
  assert.equal(defender.jobResult, "success");
  assert.equal(clamav.status, "clean");
  assert.equal(clamav.jobResult, "success");
  assert.deepEqual(result.scanners.map(scanner => scanner.id), ["trivy-source", "defender", "trivy-release", "clamav", "virustotal"]);
});

test("one malicious VT finding remains a finding regardless of the publication threshold", () => {
  const report = reportFixture();
  const vt = report.scanners[2];
  Object.assign(vt, { status: "findings", finding_count: 1, malicious_count: 1 });
  Object.assign(vt.files[0], { status: "findings", finding_count: 1 });
  vt.files[0].stats.malicious = 1;
  const result = normalize(report);
  assert.equal(result.state, "available");
  assert.equal(result.status, "findings");
  assert.equal(result.virusTotal.files[0].stats.malicious, 1);
});

test("suspicious VT detections are visible as advisory warnings", () => {
  const report = reportFixture();
  const vt = report.scanners[2];
  Object.assign(vt, { status: "warning", finding_count: 1, suspicious_count: 1 });
  Object.assign(vt.files[0], { status: "warning", finding_count: 1 });
  vt.files[0].stats.suspicious = 1;
  assert.equal(normalize(report).status, "warning");
});

test("scanner errors never expose a zero-findings claim or raw error details", () => {
  const report = reportFixture();
  report.scanners[1].status = "error";
  report.scanners[1].error = "VT_API_KEY=private-secret-value";
  report.job_results.release_scanners = "failure";
  const result = normalize(report);
  assert.equal(result.status, "incomplete");
  assert.equal(result.scanners[1].status, "error");
  assert.equal(result.scanners[1].findingCount, null);
  assert.equal(result.scanners[1].jobResult, "failure");
  assert.equal(JSON.stringify(result).includes("private-secret-value"), false);
});

test("a failed VT attempt with a literal zero in the raw report has no reported finding count", () => {
  const report = reportFixture();
  report.scanners[2] = { scanner: "VirusTotal", status: "error", finding_count: 0, files: [] };
  report.job_results.virustotal = "failure";
  const result = normalize(report);
  assert.equal(result.state, "available");
  assert.equal(result.status, "incomplete");
  assert.equal(result.scanners[2].findingCount, null);
  assert.equal(result.virusTotal.files[0].status, "unknown");
  assert.equal(result.virusTotal.files[0].stats, null);
  assert.equal(result.lookupUrl, `https://www.virustotal.com/gui/file/${archiveSha256}`);
});

test("skipped and cancelled jobs retain their outcome and cannot become clean", () => {
  const report = reportFixture();
  Object.assign(report.scanners[0], { status: "skipped", finding_count: 0, scan_step_outcome: "cancelled" });
  report.job_results.trivy_filesystem = "cancelled";
  const result = normalize(report);
  assert.equal(result.status, "incomplete");
  assert.equal(result.scanners[0].status, "skipped");
  assert.equal(result.scanners[0].findingCount, null);
  assert.equal(result.scanners[0].jobResult, "cancelled");
});

test("an aggregate fallback for a missing VirusTotal report preserves unknown package results", () => {
  const report = reportFixture();
  report.scanners[2] = { scanner: "VirusTotal", status: "error", finding_count: null, error: "The scanner report is missing." };
  report.job_results.virustotal = "cancelled";
  const result = normalize(report);
  assert.equal(result.state, "available");
  assert.equal(result.status, "incomplete");
  assert.equal(result.virusTotal.files[0].status, "unknown");
  assert.equal(result.virusTotal.files[0].stats, null);
});

test("a completed scan and a failed workflow job remain separate facts", () => {
  const report = reportFixture();
  report.job_results.trivy_filesystem = "failure";
  report.scanners[0].sarif_upload_status = "failure";
  const result = normalize(report);
  assert.equal(result.scanners[0].status, "clean");
  assert.equal(result.scanners[0].jobResult, "failure");
  assert.equal(result.status, "incomplete");
});

test("a failed package build prevents an overall clean summary even when scanner jobs succeeded", () => {
  const report = reportFixture();
  report.job_results.build_and_package = "failure";
  const result = normalize(report);
  assert.equal(result.state, "available");
  assert.equal(result.status, "incomplete");
  assert.equal(result.scanners.every(scanner => scanner.status === "clean"), true);
});

test("legacy releases expose only a checksum lookup when no security bundle was published", () => {
  const release = releaseFixture();
  release.securityReport = null;
  const result = normalize(null, release, { archiveSha256 });
  assert.equal(result.state, "missing");
  assert.equal(result.status, "incomplete");
  assert.equal(result.virusTotal, null);
  assert.equal(result.archiveSha256, archiveSha256);
  assert.equal(result.lookupUrl, `https://www.virustotal.com/gui/file/${archiveSha256}`);
});

test("missing scanner evidence creates unknown placeholders instead of clean results", () => {
  const report = reportFixture();
  report.scanners.splice(1, 1);
  const result = normalize(report);
  assert.equal(result.state, "available");
  assert.equal(result.status, "incomplete");
  assert.equal(result.scanners[1].id, "trivy-release");
  assert.equal(result.scanners[1].status, "unknown");
  assert.equal(result.scanners[1].findingCount, null);
});

test("malformed scanner structures and fractional counts invalidate the report", () => {
  const malformed = reportFixture();
  malformed.scanners = "not a scanner array";
  assert.equal(normalize(malformed).state, "invalid");
  const fractional = reportFixture();
  fractional.scanners[2].files[0].stats.malicious = 0.5;
  assert.equal(normalize(fractional).state, "invalid");
});

test("repository, version and build are bound to the exact release", () => {
  for (const [key, value] of [["repository", "untrusted/repo"], ["version", "9.9.9"], ["run_id", "43"]]) {
    const report = reportFixture();
    report[key] = value;
    assert.equal(normalize(report).state, "invalid", key);
  }
});

test("VT archive names and checksums must identify the selected loader package", () => {
  const wrongArchive = reportFixture();
  wrongArchive.scanners[2].files[0].archive = "security-report-1.2.3-42.zip";
  assert.equal(normalize(wrongArchive).state, "invalid");
  const wrongChecksum = reportFixture();
  wrongChecksum.scanners[2].files[0].sha256 = "d".repeat(64);
  assert.equal(normalize(wrongChecksum).state, "invalid");
});

test("untrusted VT links and unfinished analyses are rejected", () => {
  const wrongUrl = reportFixture();
  wrongUrl.scanners[2].files[0].report_url = `https://www.virustotal.com.evil.invalid/gui/file/${archiveSha256}`;
  assert.equal(normalize(wrongUrl).state, "invalid");
  const queued = reportFixture();
  queued.scanners[2].files[0].api_response.data.attributes.status = "queued";
  assert.equal(normalize(queued).state, "invalid");
});

function mockEvidence(t, { bundle, bundleChecksum, archiveChecksum, reportStatus = 200 } = {}) {
  const release = releaseFixture();
  bundle ??= zipSync({ "unified/release-security-report.json": strToU8(JSON.stringify(reportFixture())) });
  bundleChecksum ??= createHash("sha256").update(bundle).digest("hex");
  const calls = [];
  t.mock.method(globalThis, "fetch", async (url, options) => {
    calls.push({ url, options });
    if (url === release.checksum.url) return new Response(archiveChecksum ?? `${archiveSha256}  ${release.asset.name}\n`);
    if (url === `${release.securityReport.url}.sha256`) return new Response(`${bundleChecksum}  ${release.securityReport.name}\n`);
    if (url === release.securityReport.url) return new Response(bundle, { status: reportStatus });
    throw new Error("Unexpected network request");
  });
  return { release, calls };
}

test("reader verifies both sidecars and reads only the unified JSON from the existing bundle", async t => {
  const { release, calls } = mockEvidence(t);
  const result = (await readSecurityReports([release], repository))[release.tag];
  assert.equal(result.state, "available");
  assert.equal(result.status, "clean");
  assert.equal(result.archiveSha256, archiveSha256);
  assert.match(result.bundleSha256, /^[a-f\d]{64}$/);
  assert.deepEqual(calls.map(call => call.url), [release.checksum.url, `${release.securityReport.url}.sha256`, release.securityReport.url]);
  assert.equal(calls.some(call => call.options.headers.Authorization), false);
});

test("bundle corruption is invalid evidence rather than a clean scan", async t => {
  const { release } = mockEvidence(t, { bundleChecksum: "f".repeat(64) });
  const result = (await readSecurityReports([release], repository))[release.tag];
  assert.equal(result.state, "invalid");
  assert.equal(result.status, "incomplete");
  assert.equal(result.virusTotal, null);
});

test("a SHA sidecar naming another package cannot provide a scan lookup", async t => {
  const { release, calls } = mockEvidence(t, { archiveChecksum: `${archiveSha256}  another.zip\n` });
  const result = (await readSecurityReports([release], repository))[release.tag];
  assert.equal(result.state, "invalid");
  assert.equal(result.lookupUrl, null);
  assert.equal(calls.length, 1);
});

test("report download failures remain unavailable and preserve a separately verified lookup", async t => {
  const { release } = mockEvidence(t, { reportStatus: 503 });
  const result = (await readSecurityReports([release], repository))[release.tag];
  assert.equal(result.state, "unavailable");
  assert.equal(result.status, "incomplete");
  assert.equal(result.archiveSha256, archiveSha256);
  assert.equal(result.virusTotal, null);
});

test("a ZIP without the canonical unified report is invalid", async t => {
  const bundle = zipSync({ "another/release-security-report.json": strToU8(JSON.stringify(reportFixture())) });
  const { release } = mockEvidence(t, { bundle });
  assert.equal((await readSecurityReports([release], repository))[release.tag].state, "invalid");
});

test("an oversized uncompressed ZIP member is rejected before extraction", async t => {
  const bundle = zipSync({ "unified/release-security-report.json": new Uint8Array(16 * 1024 * 1024 + 1) });
  const { release } = mockEvidence(t, { bundle });
  const result = (await readSecurityReports([release], repository))[release.tag];
  assert.equal(result.state, "invalid");
  assert.match(result.message, /uncompressed.*size/);
});

test("legacy checksum lookups use at most four concurrent public downloads", async t => {
  const releases = Array.from({ length: 9 }, (_, index) => ({ ...releaseFixture(String(index + 1)), securityReport: null }));
  let active = 0;
  let maximumActive = 0;
  let calls = 0;
  t.mock.method(globalThis, "fetch", async url => {
    active++;
    calls++;
    maximumActive = Math.max(active, maximumActive);
    await new Promise(resolve => setTimeout(resolve, 2));
    active--;
    const name = decodeURIComponent(new URL(url).pathname.split("/").at(-1)).slice(0, -".sha256".length);
    return new Response(`${archiveSha256}  ${name}\n`);
  });
  const results = await readSecurityReports(releases, repository);
  assert.equal(calls, releases.length);
  assert.equal(maximumActive, 4);
  for (const result of Object.values(results)) {
    assert.equal(result.state, "missing");
    assert.equal(result.virusTotal, null);
    assert.equal(result.lookupUrl, `https://www.virustotal.com/gui/file/${archiveSha256}`);
  }
});

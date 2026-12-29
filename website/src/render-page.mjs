import { icon } from './icons.mjs'
import { escapeHtml } from './html.mjs'
import { renderSecurityRow, renderVirusTotalLink } from './render-security.mjs'
import { releasePackages } from '../tools/github-releases.mjs'

export { escapeHtml } from './html.mjs'

export function renderSiteHeader(config, active = 'files') {
	const repositoryUrl = `https://github.com/${config.repository}`
	const link = (id, href, label, symbol, external = false) =>
		`<a class="nav-link${active === id ? ' nav-link-active' : ''}" href="${escapeHtml(href)}"${active === id ? ' aria-current="page"' : ''}>${icon(symbol)} ${label}${external ? icon('external', 'nav-external') : ''}</a>`
	return `<header class="site-header"><div class="header-inner"><a class="brand" href="/" aria-label="ShroudForge home"><img src="/assets/hammer.png" alt="" width="48" height="48" fetchpriority="high"><span>ShroudForge</span></a><nav class="primary-navigation" aria-label="Main navigation">${link('files', '/', 'Files', 'file')}${link('tools', '/tools/modding/mod-settings/', 'Tools', 'sliders')}${link('wiki', config.wikiUrl, 'Wiki', 'book-open', true)}${link('github', repositoryUrl, 'GitHub', 'github', true)}${link('discord', config.discordUrl, 'Discord', 'discord', true)}${link('youtube', config.youtubeUrl, 'YouTube', 'youtube', true)}</nav></div></header>`
}

function releaseId(release) {
	return `release-${encodeURIComponent(release.tag).replace(/%/g, '-')}`
}

function formatDate(value) {
	return new Intl.DateTimeFormat('en-GB', {
		day: '2-digit', month: 'short', year: 'numeric', timeZone: 'UTC',
	}).format(new Date(value))
}

export function renderSiteFooter({ config, generatedAt }) {
	const repositoryUrl = `https://github.com/${config.repository}`
	return `<footer class="site-footer"><div class="footer-inner"><span class="footer-brand">ShroudForge <span>Modding starts here.</span></span><div class="footer-links"><button class="theme-switch" id="theme-toggle" type="button" role="switch" aria-checked="true" aria-label="Light background" hidden><span>Light background</span><span class="theme-switch-track" aria-hidden="true"><span class="theme-switch-thumb"></span></span></button><a href="${repositoryUrl}">Source code ${icon('external')}</a><a href="${escapeHtml(config.statusUrl)}">Status ${icon('external')}</a><a href="${escapeHtml(config.discordUrl)}">Discord ${icon('external')}</a></div><p class="footer-meta">Release index updated <time datetime="${escapeHtml(generatedAt)}">${formatDate(generatedAt)}</time>. ShroudForge is a community project for Enshrouded. Not affiliated with or endorsed by Keen Games. Enshrouded and its content are the property of Keen Games GmbH.</p></div></footer>`
}

function formatSize(bytes) {
	if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`
	return `${(bytes / (1024 * 1024)).toFixed(1)} MB`
}

function badge(prerelease) {
	return `<span class="badge ${prerelease ? 'badge-development' : 'badge-stable'}"><span class="status-dot"></span>${prerelease ? 'Development' : 'Stable'}</span>`
}

const downloadGroups = [
	['windows', 'Windows'], ['linux', 'Linux'], ['macos', 'macOS'], ['tools', 'Server, CLI & ZIPs'],
]

function downloadPicker(release, buttonClass, anchorGroups = [], securityReport) {
	const files = releasePackages(release)
	const groups = downloadGroups.map(([key, title]) => {
		const entries = files.filter((file) => file.group === key)
		if (!entries.length) return ''
		const anchor = anchorGroups.includes(key) ? ` id="downloads-${key}"` : ''
		const rows = entries.map(({ label, name, url, size, checksum }) => `<li class="platform-file">
			<a href="${escapeHtml(url)}" download title="${escapeHtml(name)}">${icon('download')} ${label}</a>
			<span>${formatSize(size)}</span>
			${checksum ? `<details class="platform-checksum"><summary>SHA-256</summary><code>${escapeHtml(checksum)}</code></details>` : ''}
			${renderVirusTotalLink(securityReport, { archive: name, compact: true })}
		</li>`).join('')
		return `<section class="platform-group platform-${key}"${anchor}>
			<h3><img src="/assets/downloads/icon-${key}.svg" alt="" width="34" height="34"> ${escapeHtml(title)}</h3>
			<ul>${rows}</ul>
		</section>`
	}).join('')
	return `<details class="download-picker">
		<summary class="button ${buttonClass}">${icon('download')} Choose download ${icon('chevron', 'download-chevron')}</summary>
		<div class="platform-files">${groups}</div>
	</details>`
}

function downloadCard(release, { title, description, kind, anchorGroups }, securityReport) {
	const symbol = kind === 'stable' ? 'shield' : 'branch'
	if (!release) {
		return `<section class="download-card download-card-empty panel" aria-label="${title}">
			<div class="card-label">${icon(symbol)} ${title}</div>
			<h2>No ${kind === 'stable' ? 'stable' : 'development'} release yet</h2>
			<p>${kind === 'stable' ? 'A recommended download will appear here when a stable release is published.' : 'Development builds will appear here when a prerelease is published on GitHub.'}</p>
		</section>`
	}
	const buttonClass = kind === 'stable' ? 'button-primary' : 'button-secondary'
	return `<section class="download-card panel ${kind === 'stable' ? 'recommended-card' : ''}" aria-label="${title}">
		<div class="card-label">${icon(symbol)} ${title}${kind === 'stable' ? '<span class="recommended-label">Recommended</span>' : ''}</div>
		<div class="card-version"><h2>${escapeHtml(release.version)}</h2>${badge(release.prerelease)}</div>
		<p class="card-description">${description}</p>
		<div class="card-metadata"><span>Build ${escapeHtml(release.build)}</span><span aria-hidden="true">·</span><time datetime="${escapeHtml(release.publishedAt)}">${formatDate(release.publishedAt)}</time>${release.downloads.length ? '' : `<span aria-hidden="true">·</span><span>${formatSize(release.asset.size)}</span>`}</div>
		${release.downloads.length ? downloadPicker(release, buttonClass, anchorGroups, securityReport) : `<a class="button ${buttonClass} download" href="${escapeHtml(release.asset.url)}" aria-label="Download ${escapeHtml(release.asset.name)}">${icon('download')} Download ZIP</a>`}
		<a class="card-changelog" href="${escapeHtml(release.releaseUrl)}">View release notes ${icon('external')}</a>
		${release.downloads.length ? '' : renderVirusTotalLink(securityReport, { card: true })}
	</section>`
}

function releaseRow(release, securityReport) {
	const escapedVersion = escapeHtml(release.version)
	const search = [release.tag, release.version, release.build, ...releasePackages(release).map((file) => file.name)].join(' ')
	return `<tr id="${releaseId(release)}" data-release data-version="${escapedVersion}" data-channel="${release.prerelease ? 'development' : 'stable'}" data-search="${escapeHtml(search.toLowerCase())}">
		<td class="release-version-cell"><div class="release-version"><a class="version-link" href="${escapeHtml(release.releaseUrl)}">${escapedVersion}</a>${badge(release.prerelease)}</div><span class="release-build">Build ${escapeHtml(release.build)}</span></td>
		<td class="release-date"><time datetime="${escapeHtml(release.publishedAt)}">${formatDate(release.publishedAt)}</time></td>
		<td class="release-downloads"><div class="release-actions">${release.downloads.length ? '' : `<a class="button button-small" download href="${escapeHtml(release.asset.url)}" aria-label="Download ${escapeHtml(release.asset.name)}">${icon('download')} Download</a>`}<a class="notes-link" href="${escapeHtml(release.releaseUrl)}">Release notes ${icon('external')}</a></div>
			${release.downloads.length ? downloadPicker(release, 'button-small', [], securityReport) : ''}
			<details class="file-details"><summary>Files &amp; verification ${icon('chevron')}</summary><div class="file-details-content">${release.asset ? `<span class="asset-name">${escapeHtml(release.asset.name)}</span><span>${formatSize(release.asset.size)}${Number.isFinite(release.asset.downloadCount) ? ` · ${new Intl.NumberFormat('en').format(release.asset.downloadCount)} downloads` : ''}</span>` : ''}<div class="verification-links">${release.checksum ? `<span title="${escapeHtml(release.checksum)}">${icon('check')} SHA-256: <code>${escapeHtml(release.checksum)}</code></span>` : ''}${release.securityReport ? `<a href="${escapeHtml(release.securityReport.url)}">${icon('shield')} Security report</a>` : ''}</div></div></details>
		</td>
	</tr>${renderSecurityRow(release, securityReport, releaseId(release))}`
}

function renderSidebar(releases, repositoryUrl) {
	const versions = new Map()
	for (const release of releases) {
		if (!versions.has(release.version)) versions.set(release.version, release)
	}
	const latestVersion = versions.keys().next().value
	const allVersionsActive = latestVersion === undefined
	const versionLinks = [...versions].map(([version, release]) => {
		const active = version === latestVersion
		return `<a class="version-option${active ? ' is-active' : ''}" href="#${releaseId(release)}" data-version-link="${escapeHtml(version)}"${active ? ' aria-current="true"' : ''}><span>${escapeHtml(version)}</span></a>`
	}).join('')
	return `<aside class="sidebar" aria-label="Download navigation"><div class="version-panel panel"><h2>ShroudForge version</h2><nav aria-label="Release versions"><a class="version-option${allVersionsActive ? ' is-active' : ''}" href="#all-versions" data-version-link=""${allVersionsActive ? ' aria-current="true"' : ''}><span>All versions</span></a>${versionLinks}</nav></div><div class="sidebar-note">${icon('github')}<p>Official releases.<br>Downloaded directly from <a href="${repositoryUrl}">GitHub ${icon('external')}</a>.</p></div></aside>`
}

export function renderPage({ releases, generatedAt, siteUrl, config, securityReports = {} }) {
	const canonicalUrl = new URL('/', siteUrl).href
	const repositoryUrl = `https://github.com/${config.repository}`
	const stable = releases.find((release) => !release.prerelease)
	const development = releases.find((release) => release.prerelease)
	const stableAnchors = stable?.downloads.length ? ['tools', ...stable.downloads.map(({ group }) => group)] : []
	const developmentAnchors = downloadGroups.map(([key]) => key).filter((key) => !stableAnchors.includes(key))
	const title = `${config.name} Downloads | Enshrouded Modloader`
	const indexable = new URL(siteUrl).origin === new URL(config.siteUrl).origin
	const structuredData = {
		'@context': 'https://schema.org',
		'@graph': [{
			'@type': 'WebSite',
			'@id': `${canonicalUrl}#website`,
			name: config.name,
			url: canonicalUrl,
			inLanguage: 'en',
		}, {
			'@type': 'SoftwareApplication',
			'@id': `${canonicalUrl}#software`,
			name: config.name,
			url: canonicalUrl,
			description: config.description,
			applicationCategory: 'GameApplication',
			operatingSystem: 'Windows',
			image: new URL('/assets/hammer.png', siteUrl).href,
			...(stable ? { softwareVersion: stable.version, downloadUrl: stable.asset?.url ?? stable.releaseUrl, datePublished: stable.publishedAt } : {}),
			isAccessibleForFree: true,
			offers: { '@type': 'Offer', price: 0 },
			sameAs: repositoryUrl,
		}],
	}
	return `<!doctype html>
<html lang="en" data-theme="light">
<head>
	<meta charset="utf-8">
	<meta name="viewport" content="width=device-width, initial-scale=1">
	<title>${escapeHtml(title)}</title>
	<meta name="description" content="${escapeHtml(config.description)}">
	<meta name="theme-color" content="#ffffff">
	<meta name="color-scheme" content="light">
	<meta name="robots" content="${indexable ? 'index, follow, max-image-preview:large' : 'noindex, nofollow'}">
	<link rel="canonical" href="${escapeHtml(canonicalUrl)}">
	<link rel="icon" href="/assets/favicon.ico" type="image/x-icon" sizes="16x16 32x32 48x48">
	<link rel="icon" href="/assets/hammer.png" type="image/png" sizes="256x256">
	<link rel="apple-touch-icon" href="/assets/hammer.png">
	<link rel="preload" href="/assets/inter-latin.woff2" as="font" type="font/woff2" crossorigin>
	<script src="/assets/theme.js"></script>
	<link rel="stylesheet" href="/assets/styles.css">
	<meta property="og:type" content="website">
	<meta property="og:site_name" content="${escapeHtml(config.name)}">
	<meta property="og:title" content="${escapeHtml(title)}">
	<meta property="og:description" content="${escapeHtml(config.description)}">
	<meta property="og:url" content="${escapeHtml(canonicalUrl)}">
	<meta property="og:image" content="${escapeHtml(new URL('/assets/hammer.png', siteUrl).href)}">
	<meta property="og:image:alt" content="ShroudForge hammer emblem">
	<meta property="og:image:type" content="image/png">
	<meta property="og:image:width" content="256">
	<meta property="og:image:height" content="256">
	<meta name="twitter:card" content="summary">
	<meta name="twitter:title" content="${escapeHtml(title)}">
	<meta name="twitter:description" content="${escapeHtml(config.description)}">
	<meta name="twitter:image" content="${escapeHtml(new URL('/assets/hammer.png', siteUrl).href)}">
	<script type="application/ld+json">${JSON.stringify(structuredData).replace(/</g, '\\u003c')}</script>
	<script src="/assets/filters.js" defer></script>
	<script src="/assets/installation-guide.js" defer></script>
</head>
<body>
	<a class="skip-link" href="#main-content">Skip to downloads</a>
	${renderSiteHeader(config, 'files')}
	<div class="page-shell">
		${renderSidebar(releases, repositoryUrl)}
		<main id="main-content" class="main-content">
			<section class="page-intro" aria-labelledby="page-title"><div class="eyebrow">FOR ENSHROUDED</div><h1 id="page-title">ShroudForge downloads</h1><p>The free, open-source modloader for Enshrouded. Download the latest release and start making the game your own.</p></section>
			<div class="download-cards">${downloadCard(stable, { title: 'Latest stable', description: 'The recommended release for your next adventure.', kind: 'stable', anchorGroups: stableAnchors }, securityReports[stable?.tag])}${downloadCard(development, { title: 'Latest development', description: 'Try the newest changes. Development builds may be less stable.', kind: 'development', anchorGroups: developmentAnchors }, securityReports[development?.tag])}</div>
			<section class="installation-guide panel" aria-labelledby="installation-title">
				<h2 id="installation-title">Install the standalone ZIP manually</h2>
				<p>Right-click the ZIP file and choose <strong>“Extract All”</strong>. Open the extracted folder and copy all files and folders into the folder that contains <code>enshrouded.exe</code>.</p>
				<figure class="installation-tree">
					<figcaption class="visually-hidden">ShroudForge folder structure inside the Enshrouded game folder</figcaption>
					<pre><code><span class="tree-root">Enshrouded/</span>  <span class="tree-description">your game folder</span>
├─ <span class="tree-item">enshrouded.exe</span>  <span class="tree-description">the game</span>
├─ <span class="tree-item">dbghelp.dll</span>     <span class="tree-description">ShroudForge entrypoint</span>
├─ <span class="tree-item">shroudforge/</span>    <span class="tree-description">launcher, profiles, and settings</span>
│  └─ <span class="tree-item">shroudforge.exe</span>
└─ <span class="tree-item">mods/</span>           <span class="tree-description">mod packages</span></code></pre>
				</figure>
				<p>When updating manually from an older ShroudForge ZIP, remove its root <code>winmm.dll</code> and <code>dinput8.dll</code>, plus <code>shroudforge/shroudforge-runtime.dll</code> and <code>shroudforge/kfc-runtime.dll</code>. Keep proxy DLLs installed by other mods.</p>
				<p class="installation-path">A common Steam folder is:<span class="installation-path-row"><code id="installation-path">C:\\Program Files (x86)\\Steam\\steamapps\\common\\Enshrouded</code><button class="copy-path-button" id="copy-installation-path" type="button">${icon('copy')}<span class="copy-path-label" aria-live="polite">Copy path</span></button></span></p>
				<p class="installation-finish">That’s it. Start Enshrouded and press F9 to open the Modloader.</p>
			</section>
			<section class="archive-section" aria-labelledby="all-versions">
				<div class="archive-heading"><div><h2 id="all-versions">All versions</h2><p>Find a specific release or explore the latest builds.</p></div><span class="total-count">${releases.length} ${releases.length === 1 ? 'release' : 'releases'}</span></div>
				<div class="enhanced-filters" hidden><div class="search-field">${icon('search')}<label class="visually-hidden" for="release-search">Search releases</label><input id="release-search" type="search" placeholder="Search version or build…" autocomplete="off" spellcheck="false"></div><div class="channel-filters" role="group" aria-label="Release channel"><button type="button" class="filter-button is-active" data-channel-filter="all" aria-pressed="true">All</button><button type="button" class="filter-button" data-channel-filter="stable" aria-pressed="false">Stable</button><button type="button" class="filter-button" data-channel-filter="development" aria-pressed="false">Development</button></div></div>
				<div class="filter-status" hidden><p id="filter-result-count" role="status" aria-live="polite" aria-atomic="true"></p><button class="text-button" id="clear-filters" type="button" hidden>Clear filters</button></div>
				<div class="release-table-container panel"><table class="release-table"><caption class="visually-hidden">ShroudForge releases, publication dates, downloads and verification files</caption><thead><tr><th scope="col">Version</th><th scope="col">Released</th><th scope="col">Downloads</th></tr></thead><tbody>${releases.map((release) => releaseRow(release, securityReports[release.tag])).join('')}</tbody></table><div id="no-results" class="empty-state" ${releases.length ? 'hidden' : ''}>${icon('search')}<h3>${releases.length ? 'No matching releases' : 'Releases are on their way'}</h3><p>${releases.length ? 'Try another version, build number or release channel.' : 'Published downloads will appear here automatically.'}</p></div></div>
				<p class="archive-footnote">${icon('github')} Release files and release notes are hosted on <a href="${repositoryUrl}/releases">GitHub ${icon('external')}</a>.</p>
			</section>
		</main>
	</div>
	${renderSiteFooter({ config, generatedAt })}
</body>
</html>`
}

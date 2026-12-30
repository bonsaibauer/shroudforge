import type React from 'react'
import { useEffect, useRef, useState } from 'react'
import { useI18n } from '../../ui-resources/i18n'
import type {
  Catalog,
  CatalogItem,
  ModUpdate,
  ModpackUpdate,
  BlueprintUpdate,
  UpdaterCommand,
} from './update-types'
import { catalogInstallAction } from './catalog-install-action'
import { Empty, Loading } from '../../ui-resources/show-empty-state'
import { Icon } from '../../ui-resources/show-icon'
import { EnvironmentBadge } from '../../ui-resources/show-environment-badge'
import { PageHeader } from '../../ui-resources/show-page-header'
import { postRequest } from '../../transport/ui/send-host-command'
import { UpdateProgress } from './show-update-progress'
import { updateStateLabels } from './show-update-queue'
import { UpdaterAvailability } from './show-updater-availability'
import { CatalogProjectPage, type ProjectVersionFilters } from './show-catalog-project'
import { CatalogIcon } from './show-catalog-icon'
import { DiscoverFilter } from './show-discover-filter'
import { LoaderBadge } from './show-loader-badge'
import { CategoryBadge, uniqueCategories } from './show-category-badge'
import type { ModInfo } from '../../modloader/ui/mod-types'
import type { Snapshot } from '../../modloader/ui/ui-snapshot'
import './discover.css'

type SearchFilters = {
  query: string
  projectType: 'mod' | 'blueprint' | 'modpack' | 'server'
  loader: string[]
  category: string[]
  gameVersion: string[]
  environment: string[]
  sort: string
  limit: number
}

const emptyCatalog: Catalog = {
  state: 'idle',
  query: '',
  projectType: 'mod',
  projectTypes: [],
  loader: [],
  category: [],
  gameVersion: [],
  sort: 'relevance',
  limit: 20,
  page: 1,
  total: 0,
  items: [],
  categories: [],
  gameVersions: [],
}

function filtersFromUrl(catalog?: Catalog): SearchFilters {
  const params = new URLSearchParams(window.location.search)
  const requestedType = params.get('type')
  const projectType = ['mod', 'blueprint', 'modpack', 'server'].includes(requestedType || '')
    ? (requestedType as SearchFilters['projectType'])
    : (['mod', 'blueprint', 'modpack', 'server'].includes(catalog?.projectType || '')
        ? catalog?.projectType as SearchFilters['projectType']
        : 'mod')
  return {
    query: params.get('q') ?? catalog?.query ?? '',
    projectType,
    loader: filterValues(params.get('loader') ?? catalog?.loader, 'all'),
    category: filterValues(params.get('category') ?? catalog?.category),
    gameVersion: filterValues(params.get('gameVersion') ?? catalog?.gameVersion),
    environment: (params.get('environment') || '').split(',').filter((value) => value === 'client' || value === 'server'),
    sort: params.get('sort') ?? catalog?.sort ?? 'relevance',
    limit: pageSize(params.get('limit') ?? catalog?.limit),
  }
}

const discoverProjectTypes = [
  { value: 'mod', labelKey: 'discover.type.mods', singularKey: 'discover.type.mod' },
  { value: 'blueprint', labelKey: 'discover.type.blueprints', singularKey: 'discover.type.blueprint' },
  { value: 'modpack', labelKey: 'discover.type.modpacks', singularKey: 'discover.type.modpack' },
  { value: 'server', labelKey: 'discover.type.servers', singularKey: 'discover.type.server' },
] as const

type ProjectTab = 'description' | 'versions' | 'gallery'
const CATALOG_SEARCH_DEBOUNCE_MS = 300

function emptyProjectVersionFilters(): ProjectVersionFilters {
  return { channel: [], gameVersion: [], platform: [] }
}

function projectVersionFiltersFromUrl(params: URLSearchParams): ProjectVersionFilters {
  return {
    channel: filterValues(params.get('channel'), 'all'),
    gameVersion: filterValues(params.get('versionGame')),
    platform: filterValues(params.get('versionPlatform')),
  }
}

function readProjectTab(value: string | null): ProjectTab {
  return value === 'versions' || value === 'gallery' ? value : 'description'
}

function strings(values: string[] | undefined) {
  return (values || []).filter(Boolean)
}

function filterValues(value: string | string[] | null | undefined, allValue = '') {
  const values = Array.isArray(value) ? value : (value || '').split(',')
  return [...new Set(values.map((entry) => entry.trim()).filter((entry) => entry && entry !== allValue))]
}

function pageSize(value: string | number | undefined, fallback = 20) {
  const parsed = Number(value)
  return [20, 40, 60].includes(parsed) ? parsed : fallback
}

function paginationItems(current: number, total: number): Array<number | 'ellipsis'> {
  const pages = new Set([1, total])
  if (current <= 2) {
    pages.add(2)
    pages.add(3)
  } else if (current >= total - 1) {
    pages.add(total - 2)
    pages.add(total - 1)
  } else {
    pages.add(current)
    pages.add(current + 1)
  }

  const sorted = [...pages].filter((value) => value >= 1 && value <= total).sort((a, b) => a - b)
  const items: Array<number | 'ellipsis'> = []
  sorted.forEach((value, index) => {
    if (index > 0 && value - sorted[index - 1] > 1) items.push('ellipsis')
    items.push(value)
  })
  return items
}

function relativeDate(value: string | null | undefined, locale: string) {
  if (!value) return undefined
  const timestamp = Date.parse(value)
  if (!Number.isFinite(timestamp)) return undefined

  const delta = timestamp - Date.now()
  const formatter = new Intl.RelativeTimeFormat(locale, { numeric: 'auto' })
  const units = [
    ['year', 31_536_000_000],
    ['month', 2_592_000_000],
    ['week', 604_800_000],
    ['day', 86_400_000],
    ['hour', 3_600_000],
    ['minute', 60_000],
  ] as const

  for (const [unit, milliseconds] of units) {
    if (Math.abs(delta) >= milliseconds) {
      return formatter.format(Math.round(delta / milliseconds), unit)
    }
  }
  return formatter.format(Math.round(delta / 1000), 'second')
}

function compactNumber(value: number, locale: string) {
  return new Intl.NumberFormat(locale, {
    notation: 'compact',
    maximumFractionDigits: 2,
  }).format(value)
}

export function Discover({
  notice,
  homeRequest,
  fileServer,
  catalog: currentCatalog,
  updaterAvailable,
  enabled,
  installedMods,
  installedPacks,
  queue,
  modUpdates,
  BlueprintUpdates,
  modpackUpdates,
  gameVersion,
  onCommand,
}: {
  notice?: React.ReactNode
  homeRequest: number
  fileServer?: boolean
  catalog?: Catalog
  updaterAvailable: boolean
  enabled: boolean
  installedMods: Pick<ModInfo, 'id' | 'version'>[]
  installedPacks: Snapshot['modpacks']
  queue: Snapshot['updateQueue']
  modUpdates: ModUpdate[]
  BlueprintUpdates: BlueprintUpdate[]
  modpackUpdates: ModpackUpdate[]
  gameVersion: string
  onCommand: UpdaterCommand
}) {
  const { t, locale } = useI18n()
  const catalog = currentCatalog || emptyCatalog
  const pendingItem = (projectId: string) => queue?.items.find((item) =>
    item.payload?.projectId === projectId && !['complete', 'error', 'cancelled'].includes(item.state))
  const [filters, setFilters] = useState(() => ({
    ...filtersFromUrl(currentCatalog),
    ...(fileServer ? { projectType: 'mod' as const, environment: ['server'] } : {}),
  }))
  const [page, setPage] = useState(() =>
    Math.max(1, Number(new URLSearchParams(window.location.search).get('page')) || catalog.page || 1),
  )
  const [selectedProjectId, setSelectedProjectId] = useState<string | null>(() =>
    homeRequest === 0 ? new URLSearchParams(window.location.search).get('project') : null,
  )
  const [projectTab, setProjectTab] = useState<ProjectTab>(() =>
    readProjectTab(new URLSearchParams(window.location.search).get('tab')),
  )
  const [versionsPage, setVersionsPage] = useState(() =>
    Math.max(1, Number(new URLSearchParams(window.location.search).get('vpage')) || 1),
  )
  const [versionFilters, setVersionFilters] = useState<ProjectVersionFilters>(() =>
    projectVersionFiltersFromUrl(new URLSearchParams(window.location.search)),
  )
  const [selectedVersionId, setSelectedVersionId] = useState(
    () => new URLSearchParams(window.location.search).get('version') || '',
  )
  const discoverPageRef = useRef<HTMLDivElement>(null)
  const searchTimer = useRef<number | undefined>(undefined)
  const completedCatalogItems = useRef<Set<string> | null>(null)
  const listNeedsRefresh = useRef(false)
  const [detailLoading, setDetailLoading] = useState(false)
  const [pendingPack, setPendingPack] = useState<{ projectId: string; slug: string; versionId: string; title: string } | null>(null)
  const [selectedOptionals, setSelectedOptionals] = useState<string[]>([])
  const initializedPreview = useRef('')
  const started = useRef(false)
  const actionsEnabled = updaterAvailable && enabled
  const detail = catalog.detail?.id === selectedProjectId ? catalog.detail : null
  const detailProjectType = detail?.projectTypes.includes(filters.projectType)
    ? filters.projectType
    : detail?.projectTypes.find((type): type is SearchFilters['projectType'] =>
      type === 'mod' || type === 'modpack' || type === 'blueprint' || type === 'server') || filters.projectType
  const installedById = new Map(installedMods.map((mod) => [mod.id, mod]))
  const preview = pendingPack && catalog.packPreview?.id === pendingPack.slug && catalog.packPreview?.catalogVersionId === pendingPack.versionId ? catalog.packPreview : null
  const previewMemberId = (item: { id?: string; path?: string }) => item.id || item.path?.split('/').at(-1) || ''
  const requestPackPreview = (projectId: string, slug: string, versionId: string, title: string) => {
    initializedPreview.current = ''
    setPendingPack({ projectId, slug, versionId, title })
    setSelectedOptionals([])
    onCommand('preview-modpack', { projectId, versionId })
  }
  useEffect(() => {
    if (preview && catalog.packPreviewState === 'ready') {
      const key = `${pendingPack?.projectId}:${pendingPack?.versionId}`
      if (initializedPreview.current === key) return
      const existing = installedPacks.find((pack) => pack.id === preview.id)
      setSelectedOptionals(preview.mods.filter((item) => item.optional && (!existing || existing.mods.some((member) => member.id === previewMemberId(item) && member.selected))).map(previewMemberId))
      initializedPreview.current = key
    }
  }, [preview, catalog.packPreviewState, installedPacks, pendingPack])
  const updateByProjectId = new Map(modUpdates.map((update) => [update.projectId, update]))
  const BlueprintUpdateByProjectId = new Map(BlueprintUpdates.map((update) => [update.projectId, update]))
  const modpackUpdateByProjectId = new Map(modpackUpdates.map((update) => [update.projectId, update]))
  const availableUpdate = (projectType: string, projectId: string, modId?: string,
    installedVersionId?: string | null, installedVersionNumber?: string | null) => {
    if (projectType === 'mod') {
      const update = updateByProjectId.get(projectId)
      return (modId && update?.modId !== modId)
        || (update?.currentVersion && installedVersionNumber && update.currentVersion !== installedVersionNumber)
        ? undefined : update
    }
    const update = projectType === 'blueprint'
      ? BlueprintUpdateByProjectId.get(projectId)
      : projectType === 'modpack' ? modpackUpdateByProjectId.get(projectId) : undefined
    return update?.currentVersionId === installedVersionId ? update : undefined
  }
  const blockedUpdate = (projectType: string, update: ModUpdate | BlueprintUpdate | ModpackUpdate | undefined) =>
    (projectType === 'blueprint' && Boolean((update as BlueprintUpdate | undefined)?.modified))
    || (projectType === 'modpack' && Boolean(update) && (update as ModpackUpdate).canUpdate !== true)
  const detailInstalledMod = detailProjectType === 'mod' && detail
    ? installedById.get(detail.installedModId || detail.slug) : undefined
  const detailUpdate = detail ? availableUpdate(detailProjectType, detail.id, detailInstalledMod?.id || detail.installedModId,
    detail.installedVersionId, detailInstalledMod?.version) : undefined

  useEffect(() => {
    const completed = (queue?.items || [])
      .filter((item) => item.state === 'complete' && ['mod', 'modpack', 'blueprint'].includes(item.kind)
        && item.payload?.projectId)
      .map((item) => `${item.id}:${item.payload?.versionId || ''}`)
    if (completedCatalogItems.current === null) {
      completedCatalogItems.current = new Set(completed)
      return
    }
    const fresh = completed.some((item) => !completedCatalogItems.current?.has(item))
    completedCatalogItems.current = new Set(completed)
    if (!fresh || !actionsEnabled) return
    if (selectedProjectId) {
      listNeedsRefresh.current = true
      onCommand('load-catalog-project', { projectId: selectedProjectId })
    } else {
      onCommand('search-catalog', { ...filters, page })
    }
  }, [queue?.items, actionsEnabled, filters, page, selectedProjectId, onCommand])

  const writeUrl = (
    next: SearchFilters,
    nextPage: number,
    projectId: string | null,
    nextTab: ProjectTab = 'description',
    versionId?: string | null,
    nextVersionsPage = 1,
    nextVersionFilters = versionFilters,
  ) => {
    const params = new URLSearchParams(window.location.search)
    const values: Record<string, string> = {
      q: next.query,
      type: next.projectType,
      loader: next.loader.join(','),
      category: next.category.join(','),
      gameVersion: next.gameVersion.join(','),
      environment: next.environment.join(','),
      sort: next.sort,
      limit: String(next.limit),
      page: String(nextPage),
    }
    for (const [key, value] of Object.entries(values)) {
      if (value) params.set(key, value)
      else params.delete(key)
    }
    if (projectId) {
      params.set('project', projectId)
      params.set('tab', nextTab)
      if (versionId) params.set('version', versionId)
      else params.delete('version')
      if (nextVersionsPage > 1) params.set('vpage', String(nextVersionsPage))
      else params.delete('vpage')
      if (nextVersionFilters.channel.length) {
        params.set('channel', nextVersionFilters.channel.join(','))
      } else params.delete('channel')
      if (nextVersionFilters.gameVersion.length) {
        params.set('versionGame', nextVersionFilters.gameVersion.join(','))
      } else params.delete('versionGame')
      if (nextVersionFilters.platform.length) {
        params.set('versionPlatform', nextVersionFilters.platform.join(','))
      } else params.delete('versionPlatform')
    } else {
      params.delete('project')
      params.delete('tab')
      params.delete('version')
      params.delete('vpage')
      params.delete('channel')
      params.delete('versionGame')
      params.delete('versionPlatform')
    }
    const suffix = params.toString()
    window.history.pushState(
      { shroudforgeDiscover: true },
      '',
      `${window.location.pathname}${suffix ? `?${suffix}` : ''}${window.location.hash}`,
    )
  }

  const searchCatalog = (nextFilters: SearchFilters, nextPage = 1) => {
    setFilters(nextFilters)
    setPage(nextPage)
    setSelectedProjectId(null)
    setSelectedVersionId('')
    setProjectTab('description')
    setVersionsPage(1)
    setVersionFilters(emptyProjectVersionFilters())
    setDetailLoading(false)
    writeUrl(nextFilters, nextPage, null)
    if (searchTimer.current !== undefined) window.clearTimeout(searchTimer.current)
    searchTimer.current = window.setTimeout(() => {
      searchTimer.current = undefined
      onCommand('search-catalog', { ...nextFilters, page: nextPage })
    }, CATALOG_SEARCH_DEBOUNCE_MS)
  }

  const searchByCategory = (projectType: SearchFilters['projectType'], category: string) => {
    searchCatalog({
      query: '',
      projectType,
      loader: [],
      category: [category],
      gameVersion: [],
      environment: [],
      sort: 'relevance',
      limit: 20,
    }, 1)
  }

  const openProjectById = (projectId: string) => {
    setSelectedProjectId(projectId)
    setSelectedVersionId('')
    setProjectTab('description')
    setVersionsPage(1)
    const nextVersionFilters = emptyProjectVersionFilters()
    setVersionFilters(nextVersionFilters)
    setDetailLoading(true)
    writeUrl(filters, page, projectId, 'description', null, 1, nextVersionFilters)
    onCommand('load-catalog-project', { projectId })
  }

  const openProject = (item: CatalogItem) => {
    openProjectById(item.id)
  }

  const navigateProject = (
    nextTab: ProjectTab,
    versionId: string | null = null,
    nextVersionsPage = 1,
    nextVersionFilters = versionFilters,
  ) => {
    if (!selectedProjectId) return
    setProjectTab(nextTab)
    setSelectedVersionId(versionId || '')
    setVersionsPage(nextVersionsPage)
    setVersionFilters(nextVersionFilters)
    writeUrl(
      filters,
      page,
      selectedProjectId,
      nextTab,
      versionId,
      nextVersionsPage,
      nextVersionFilters,
    )
  }

  const closeProject = () => {
    setSelectedProjectId(null)
    setSelectedVersionId('')
    setProjectTab('description')
    setVersionsPage(1)
    setVersionFilters(emptyProjectVersionFilters())
    setDetailLoading(false)
    writeUrl(filters, page, null)
    if (listNeedsRefresh.current && actionsEnabled) {
      listNeedsRefresh.current = false
      onCommand('search-catalog', { ...filters, page })
    }
  }

  useEffect(() => {
    if (homeRequest === 0) return
    setPendingPack(null)
    if (selectedProjectId || new URLSearchParams(window.location.search).has('project')) {
      closeProject()
    }
  }, [homeRequest])

  useEffect(() => {
    if (!started.current) {
      started.current = true
      if (actionsEnabled && !selectedProjectId && catalog.state !== 'loading') {
        onCommand('search-catalog', { ...filters, page })
      }
      if (selectedProjectId) {
        listNeedsRefresh.current = true
        setDetailLoading(true)
        onCommand('load-catalog-project', { projectId: selectedProjectId })
      }
    }
  }, [])

  useEffect(() => () => {
    if (searchTimer.current !== undefined) window.clearTimeout(searchTimer.current)
  }, [])

  useEffect(() => {
    const closeFiltersOutside = (event: PointerEvent) => {
      const page = discoverPageRef.current
      const target = event.target
      if (!page || !(target instanceof Node)) return

      page
        .querySelectorAll<HTMLDetailsElement>(
          '.discover-option-filter[open]',
        )
        .forEach((filter) => {
          if (!filter.contains(target)) filter.open = false
        })
    }
    const closeFiltersOnEscape = (event: KeyboardEvent) => {
      if (event.key !== 'Escape') return
      discoverPageRef.current
        ?.querySelectorAll<HTMLDetailsElement>(
          '.discover-option-filter[open]',
        )
        .forEach((filter) => {
          filter.open = false
        })
    }

    document.addEventListener('pointerdown', closeFiltersOutside)
    document.addEventListener('keydown', closeFiltersOnEscape)
    return () => {
      document.removeEventListener('pointerdown', closeFiltersOutside)
      document.removeEventListener('keydown', closeFiltersOnEscape)
    }
  }, [])

  useEffect(() => {
    if (detail?.id === selectedProjectId) {
      setDetailLoading(false)
    } else if (selectedProjectId && catalog.detailState === 'error') {
      setDetailLoading(false)
    }
  }, [catalog.detailState, detail, selectedProjectId])

  useEffect(() => {
    const onPopState = () => {
      const params = new URLSearchParams(window.location.search)
      const nextFilters = filtersFromUrl(currentCatalog)
      const nextPage = Math.max(1, Number(params.get('page')) || 1)
      const nextProjectId = params.get('project')
      const nextTab = readProjectTab(params.get('tab'))
      const nextVersionId = params.get('version') || ''
      const nextVersionsPage = Math.max(1, Number(params.get('vpage')) || 1)
      const nextVersionFilters = projectVersionFiltersFromUrl(params)
      setFilters(nextFilters)
      setPage(nextPage)
      setProjectTab(nextTab)
      setVersionsPage(nextVersionsPage)
      setVersionFilters(nextVersionFilters)
      setSelectedVersionId(nextVersionId)
      setSelectedProjectId(nextProjectId)
      if (nextProjectId) {
        if (catalog.detail?.id !== nextProjectId) {
          setDetailLoading(true)
          onCommand('load-catalog-project', { projectId: nextProjectId })
        }
      } else if (actionsEnabled) {
        setDetailLoading(false)
        onCommand('search-catalog', { ...nextFilters, page: nextPage })
      }
    }
    window.addEventListener('popstate', onPopState)
    return () => window.removeEventListener('popstate', onPopState)
  }, [actionsEnabled, catalog.detail?.id, currentCatalog, onCommand])

  const submitSearch = (event: React.FormEvent) => {
    event.preventDefault()
    if (actionsEnabled) searchCatalog(filters, 1)
  }

  const totalPages = Math.max(
    1,
    Math.ceil((catalog.total || 0) / (catalog.limit || filters.limit || 20)),
  )
  const activeType = discoverProjectTypes.find((type) => type.value === filters.projectType) || discoverProjectTypes[0]
  const activeTypeLabel = t(activeType.labelKey)
  const searchPlaceholder = filters.projectType === 'mod'
    ? t('discover.placeholder')
    : t('discover.searchByType', { type: activeTypeLabel.toLowerCase() })
  const resultCount = catalog.total || catalog.items.length
  const installSelectedVersion = (requestedVersionId?: string) => {
    if (!detail || !actionsEnabled || pendingItem(detail.id)) return
    if (detailProjectType === 'server') return
    const versionId = requestedVersionId || selectedVersionId || detail.versions[0]?.id
    if (!versionId) return
    const installed = detailInstalledMod
    const update = detailUpdate
    const version = detail.versions.find((entry) => entry.id === versionId)
    const action = catalogInstallAction({
      versionId,
      versionNumber: version?.versionNumber,
      installed: Boolean(installed || detail.installedVersionId),
      installedVersionId: detail.installedVersionId,
      installedVersionNumber: installed?.version,
      updateVersionId: update?.latestVersionId,
      explicitVersion: Boolean(requestedVersionId),
    })
    if (action === 'installed' || action === 'unavailable') return
    if (action === 'update' && blockedUpdate(detailProjectType, update)) return
    if (action === 'update' && detailProjectType !== 'mod') {
      onCommand(detailProjectType === 'blueprint' ? 'update-blueprint' : 'update-modpack', {
        projectId: detail.id, title: detail.name, versionId, start: true,
      })
      return
    }
    if (detailProjectType === 'modpack') {
      requestPackPreview(detail.id, detail.slug, versionId, detail.name)
      return
    }
    const payload: Record<string, unknown> = {
      projectId: detail.id,
      title: detail.name,
      versionId,
      contentType: detailProjectType,
    }
    const installedModId = detailProjectType === 'mod' ? installed?.id || detail.installedModId : undefined
    onCommand(installedModId ? 'update-mod' : 'install-mod', {
      ...payload, start: true,
      ...(installedModId ? { modId: installedModId } : {}),
    })
  }

  return (
    <div
      ref={discoverPageRef}
      className={`discover-page${selectedProjectId ? ' project-open' : ''}`}
    >
      <PageHeader
        title={t('discover.title')}
        subtitle={t('discover.subtitle')}
        actions={
          <>
            <a
              className="button ghost discover-explore-link"
              href="https://shroudedit.com"
              target="_blank"
              rel="noopener noreferrer"
              onClick={(event) => {
                event.preventDefault()
                postRequest('open-url', { url: 'https://shroudedit.com' })
              }}
            >
              {t('discover.exploreShroudEdit')}
            </a>
            <button
              type="button"
              className="button danger"
              aria-label={t('wiki.clearCache')}
              title={t('wiki.clearCache')}
              disabled={!actionsEnabled}
              onClick={() => onCommand('clear-catalog-cache')}
            >
              <Icon name="trash" /> {t('wiki.clearCache')}
            </button>
          </>
        }
      />
      {pendingPack && <section className="card" aria-label={t('modpack.chooseMods')}>
        <h2>{t('modpack.chooseMods')} · {pendingPack.title}</h2>
        {catalog.packPreviewState === 'loading' && <p>{t('discover.detail.loading')}</p>}
        {catalog.packPreviewState === 'error' && <p className="notice warning">{catalog.packPreviewError}</p>}
        {preview?.mods.map((item) => {
          const id = previewMemberId(item)
          return <label className="settings-option" key={id}>
            <input type="checkbox" checked={!item.optional || selectedOptionals.includes(id)}
              disabled={!item.optional}
              onChange={(event) => setSelectedOptionals((current) => event.target.checked
                ? [...current, id]
                : current.filter((selected) => selected !== id))} />
            <span>{id} · {item.optional ? t('modpack.member.optional') : t('modpack.member.required')}</span>
          </label>
        })}
        <div className="settings-actions">
          <button className="button ghost" onClick={() => setPendingPack(null)}>{t('common.cancel')}</button>
          <button className="button" disabled={!preview || Boolean(pendingPack && pendingItem(pendingPack.projectId))} onClick={() => {
            if (!pendingPack) return
            onCommand('install-mod', { projectId: pendingPack.projectId, title: pendingPack.title,
              versionId: pendingPack.versionId, contentType: 'modpack', optionalMods: selectedOptionals })
            setPendingPack(null)
          }}>{t('discover.detail.installPack')}</button>
        </div>
      </section>}
      {!selectedProjectId && <>
      <UpdaterAvailability
        updaterAvailable={updaterAvailable}
        enabled={enabled}
        onCommand={onCommand}
      />
      <div className="discover-type-tabs" role="tablist" aria-label={t('discover.title')}>
        {discoverProjectTypes.filter(tab => !fileServer || tab.value === 'mod').map((tab) => (
          <button
            role="tab"
            type="button"
            key={tab.value}
            aria-selected={filters.projectType === tab.value}
            tabIndex={filters.projectType === tab.value ? 0 : -1}
            className={`discover-type-tab${filters.projectType === tab.value ? ' active' : ''}`}
            disabled={!actionsEnabled}
            onClick={() =>
              searchCatalog(
                {
                  ...filters,
                  projectType: tab.value,
                  loader: [],
                  category: [],
                  gameVersion: [],
                  environment: [],
                },
                1,
              )
            }
          >
            {t(tab.labelKey)}
          </button>
        ))}
      </div>
      <form className="discover-search" onSubmit={submitSearch}>
        <label className="discover-query">
          <Icon name="search" />
          <input
            value={filters.query}
            disabled={!actionsEnabled}
            onChange={(event) =>
              setFilters((current) => ({ ...current, query: event.target.value }))
            }
            onKeyDown={(event) => {
              if (event.key === 'Enter' && !event.nativeEvent.isComposing) {
                event.preventDefault()
                if (actionsEnabled) searchCatalog(filters, 1)
              }
            }}
            placeholder={searchPlaceholder}
            aria-label={searchPlaceholder}
          />
        </label>
      </form>
      <div className="discover-toolbar">
        <div className="discover-toolbar-filters">
          {filters.projectType === 'mod' && (
            <DiscoverFilter
              name="discover-loader"
              className="loader"
              multiple
              allValue="all"
              label={t('discover.filter.loader')}
              summary="label"
              value={filters.loader}
              options={[
                { value: 'all', label: t('common.all') },
                { value: 'shroudforge', label: 'ShroudForge' },
                { value: 'eml', label: 'EML' },
                { value: 'shroudtopia', label: 'Shroudtopia' },
              ]}
              disabled={!actionsEnabled}
              onChange={(loader) => searchCatalog({ ...filters, loader }, 1)}
            />
          )}
          {(filters.projectType === 'mod' || filters.projectType === 'modpack') && (
            <DiscoverFilter
              name="discover-environment"
              className="environment"
              multiple
              allValue=""
              label={t('discover.filter.environment')}
              summary="label"
              value={filters.environment}
              options={[
                { value: '', label: t('common.all') },
                { value: 'client', label: t('mod.environment.client') },
                { value: 'server', label: t('mod.environment.server') },
              ]}
              disabled={!actionsEnabled}
              onChange={(environment) => searchCatalog({ ...filters, environment }, 1)}
            />
          )}
          <DiscoverFilter
            name="discover-sort"
            className="sort"
            label={t('discover.filter.sort')}
            summary="value"
            value={filters.sort}
            options={[
              { value: 'relevance', label: t('discover.sort.relevance') },
              { value: 'downloads', label: t('discover.sort.downloads') },
              { value: 'newest', label: t('discover.sort.newest') },
              { value: 'updated', label: t('discover.sort.updated') },
            ]}
            disabled={!actionsEnabled}
            onChange={(sort) => searchCatalog({ ...filters, sort }, 1)}
          />
          <DiscoverFilter
            name="discover-page-size"
            className="page-size"
            label={t('wiki.itemsPerPage')}
            value={String(filters.limit)}
            options={[20, 40, 60].map((limit) => ({ value: String(limit), label: String(limit) }))}
            disabled={!actionsEnabled}
            onChange={(limit) => searchCatalog({ ...filters, limit: pageSize(limit) }, 1)}
          />
          <DiscoverFilter
            name="discover-category"
            className="category"
            multiple
            allValue=""
            label={t('wiki.filterCategory')}
            summary="label"
            value={filters.category}
            options={[
              { value: '', label: t('wiki.allCategories') },
              ...uniqueCategories(catalog.categories).map((category) => ({ value: category, label: category })),
            ]}
            disabled={!actionsEnabled}
            onChange={(category) => searchCatalog({ ...filters, category }, 1)}
          />
          <DiscoverFilter
            name="discover-game-version"
            className="game-version"
            multiple
            allValue=""
            label={t('discover.filter.gameVersion')}
            summary="label"
            value={filters.gameVersion}
            options={[
              { value: '', label: t('common.all') },
              ...strings(catalog.gameVersions).map((version) => ({ value: version, label: version })),
            ]}
            disabled={!actionsEnabled}
            onChange={(gameVersion) => searchCatalog({ ...filters, gameVersion }, 1)}
          />
        </div>
        <span className="discover-result-count">
          {filters.projectType === 'mod'
            ? t(resultCount === 1 ? 'discover.result' : 'discover.results', { count: resultCount })
            : t('discover.resultsByType', {
                count: new Intl.NumberFormat(locale).format(resultCount),
                type: t(resultCount === 1 ? activeType.singularKey : activeType.labelKey),
              })}
        </span>
        {totalPages > 1 && (
          <nav className="discover-pagination" aria-label={t('discover.title')}>
            <div className="discover-page-numbers">
              {paginationItems(page, totalPages).map((value, index) =>
                value === 'ellipsis' ? (
                  <span className="discover-page-ellipsis" key={`ellipsis-${index}`} aria-hidden="true">…</span>
                ) : (
                  <button
                    className={`discover-page-number${page === value ? ' active' : ''}`}
                    type="button"
                    key={value}
                    aria-label={t('wiki.pageIndicator', { current: value, total: totalPages })}
                    aria-current={page === value ? 'page' : undefined}
                    disabled={!actionsEnabled}
                    onClick={() => searchCatalog(filters, value)}
                  >
                    {value}
                  </button>
                ),
              )}
            </div>
            <button
              className="discover-page-next"
              type="button"
              aria-label={t('wiki.nextPage')}
              disabled={!actionsEnabled || page >= totalPages}
              onClick={() => searchCatalog(filters, page + 1)}
            >
              <Icon name="chevron" />
            </button>
          </nav>
        )}
      </div>
      </>}

      {selectedProjectId && (
        <CatalogProjectPage
          project={detail || null}
          projectType={detailProjectType}
          tab={projectTab}
          versionId={selectedVersionId}
          versionPage={versionsPage}
          versionFilters={versionFilters}
          loading={detailLoading}
          error={catalog.detailState === 'error' ? catalog.detailError : null}
          enabled={actionsEnabled && !Boolean(detail && pendingItem(detail.id))}
          installed={Boolean(detail?.installedVersionId || detailInstalledMod)}
          installedVersionId={detail?.installedVersionId}
          installedVersionNumber={detailInstalledMod?.version}
          updateVersionId={detailUpdate?.latestVersionId}
          updateBlocked={blockedUpdate(detailProjectType, detailUpdate)}
          onClose={closeProject}
          onTab={(tab) => navigateProject(tab)}
          onVersion={(versionId) => navigateProject('versions', versionId)}
          onVersionList={() => navigateProject('versions')}
          onVersionPage={(nextPage) => navigateProject('versions', null, nextPage)}
          onVersionFiltersChange={(nextFilters) =>
            navigateProject('versions', null, 1, nextFilters)
          }
          onInstall={installSelectedVersion}
          onOpenProject={openProjectById}
          onOpenLink={(url) => onCommand('open-url', { url })}
          onCategory={actionsEnabled
            ? (category) => searchByCategory(filters.projectType, category)
            : undefined}
        />
      )}
      {!selectedProjectId && (catalog.state === 'loading' ? (
        <Loading text={t('discover.catalog.loading')} />
      ) : catalog.state === 'error' ? (
        <>
          <Empty
            title={t('discover.catalog.unavailable')}
            text={catalog.message || t('discover.empty.text')}
            icon="search"
          />
          <div className="discover-retry">
            <button
              className="button"
              disabled={!actionsEnabled}
              onClick={() => searchCatalog(filters, page)}
            >
              {t('discover.catalog.retry')}
            </button>
          </div>
        </>
      ) : catalog.items.length ? (
        <>
          <div className="discover-list">
            {catalog.items.map((item) => {
              const installedId = item.installedModId || item.slug
              const installed = item.projectType === 'mod' ? installedById.get(installedId) : undefined
              const isInstalled = Boolean(installed || item.installedVersionId)
              const update = isInstalled ? availableUpdate(item.projectType, item.id, installed?.id || item.installedModId,
                item.installedVersionId, installed?.version) : undefined
              const action = catalogInstallAction({
                versionId: item.latestVersionId,
                versionNumber: item.version,
                installed: isInstalled,
                installedVersionId: item.installedVersionId,
                installedVersionNumber: installed?.version,
                updateVersionId: update?.latestVersionId,
              })
              const updateBlocked = action === 'update' && blockedUpdate(item.projectType, update)
              const updated = relativeDate(item.dateModified, locale)
              const categories = uniqueCategories(item.categories)
              return (
                <article className="discover-row" key={item.id} onClick={(event) => {
                  if (!(event.target as HTMLElement).closest('button, a, input, select')) openProject(item)
                }}>
                  <button className="discover-row-icon" type="button" onClick={() => openProject(item)} aria-label={item.name}>
                    <CatalogIcon
                      url={item.iconUrl}
                      className="discover-row-icon-image"
                    />
                  </button>
                  <div className="discover-row-content">
                    <div className="discover-row-title">
                      <h2><button type="button" onClick={() => openProject(item)}>{item.name}</button></h2>
                      <span>{t('discover.byAuthor', { author: item.author || t('discover.community') })}</span>
                    </div>
                    <p className="discover-row-summary">{item.summary}</p>
                    <div className="discover-badges">
                      {categories.map((category) => (
                        <CategoryBadge
                          value={category}
                          key={category}
                          onSelect={actionsEnabled
                            ? (value) => searchByCategory(item.projectType, value)
                            : undefined}
                        />
                      ))}
                      {categories.length > 0 && <span className="discover-badge-line-break" aria-hidden="true" />}
                      {strings(item.loaders).map((loader) => <LoaderBadge value={loader} key={loader} />)}
                      <EnvironmentBadge environment={item.environment} catalog />
                      {isInstalled && <span className="discover-badge installed">{t('mod.installed')}{installed?.version ? ` · ${installed.version}` : ''}</span>}
                      {action === 'update' && <span className="discover-badge update">{t('discover.status.update', { version: update?.latestVersion || '' })}</span>}
                    </div>
                  </div>
                  <div className="discover-row-aside">
                    {pendingItem(item.id)?.progress && <UpdateProgress release={{ currentVersion: '', updateAvailable: false, staged: false,
                      ...pendingItem(item.id)!.progress, state: pendingItem(item.id)!.state }} />}

                    {item.projectType !== 'server' && <button
                        className={`button discover-install-button${action === 'update' && !updateBlocked ? ' mod-update-available' : ''}`}
                        type="button"
                        disabled={!actionsEnabled || Boolean(pendingItem(item.id)) || updateBlocked || action === 'installed' || action === 'unavailable'}
                        onClick={() => {
                          if (action === 'update' && item.projectType === 'mod' && (installed || item.installedModId)) {
                            onCommand('update-mod', {
                              start: true,
                              modId: installed?.id || item.installedModId,
                              title: item.name,
                              versionId: item.latestVersionId,
                              contentType: 'mod',
                            })
                          } else if (action === 'update' && item.projectType !== 'mod') {
                            onCommand(item.projectType === 'blueprint' ? 'update-blueprint' : 'update-modpack', {
                              projectId: item.id, title: item.name, versionId: item.latestVersionId, start: true,
                            })
                          } else if (item.projectType === 'modpack' && item.latestVersionId) {
                            requestPackPreview(item.id, item.slug, item.latestVersionId, item.name)
                          } else if (action === 'install' || action === 'update') {
                            onCommand('install-mod', {
                              projectId: item.id,
                              title: item.name,
                              versionId: item.latestVersionId,
                              contentType: item.projectType,
                            })
                          }
                        }}
                      >
                        <Icon name="download" />
                        {pendingItem(item.id) ? t(updateStateLabels[pendingItem(item.id)!.state] || 'updates.queue.state.queued') : action === 'installed'
                          ? t('mod.installed')
                          : action === 'update'
                            ? t('updates.mods.available')
                            : item.projectType === 'blueprint'
                          ? t('blueprints.import')
                          : item.projectType === 'modpack'
                            ? t('discover.detail.installPack')
                            : t('common.install')}
                    </button>}
                    <div className="discover-row-meta">
                      {typeof item.downloads === 'number' && (
                        <span>
                          <Icon name="download" />
                          {compactNumber(item.downloads, locale)}
                        </span>
                      )}
                      {typeof item.follows === 'number' && (
                        <span className="discover-followers">
                          <Icon name="heart" />
                          {item.follows.toLocaleString(locale)}
                        </span>
                      )}
                      {updated && (
                        <span title={item.dateModified || undefined}>
                          <Icon name="history" />
                          {updated}
                        </span>
                      )}
                    </div>
                  </div>
                </article>
              )
            })}
          </div>
        </>
      ) : (
        <Empty
          title={filters.projectType === 'mod' ? t('discover.empty.title') : activeTypeLabel}
          text={catalog.state === 'ready'
            ? filters.projectType === 'mod'
              ? t('discover.empty.noResults')
              : t('discover.empty.noResultsOther')
            : catalog.message || t('discover.empty.text')}
          icon="search"
        />
      ))}
      {!selectedProjectId && notice}
    </div>
  )
}

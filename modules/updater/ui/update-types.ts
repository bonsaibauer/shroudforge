export type Release = {
  currentVersion: string
  installationDetected?: boolean
  fileServer?: boolean
  updaterAvailable?: boolean
  latestVersion?: string
  downloadUrl?: string
  desktopOnly?: boolean
  desktopUpdate?: boolean
  updateAvailable: boolean
  repairRequired?: boolean
  legacyMigrationRequired?: boolean
  mandatory?: boolean
  prerelease?: boolean
  state: string
  message?: string
  releaseUrl?: string
  staged: boolean
  downloadedBytes?: number
  totalBytes?: number
  bytesPerSecond?: number
  completedFiles?: number
  totalFiles?: number
  currentFile?: string
  currentFileBytes?: number
  currentFileTotalBytes?: number
}

export type UpdateQueueItem = {
  id: string
  kind: 'system' | 'mod' | 'schematic' | 'modpack' | 'maintenance' | 'installer'
  operation?: string
  title: string
  version?: string
  prerelease?: boolean
  state: string
  selected: boolean
  required?: boolean
  message?: string
  releaseUrl?: string
  finishedAt?: number
  runId?: string
  progress?: Pick<Release, 'downloadedBytes' | 'totalBytes' | 'bytesPerSecond' | 'completedFiles' | 'totalFiles' | 'currentFile' | 'currentFileBytes' | 'currentFileTotalBytes'>
  payload?: {
    repairRequired?: boolean
    migrateLegacy?: boolean
    desktopOnly?: boolean
    desktopUpdate?: boolean
    downloadUrl?: string
    installedVersion?: string
    installedBuild?: number
    baseVersion?: string
    build?: number
    projectId?: string
    versionId?: string
    removeMods?: boolean
    resetUserSettings?: boolean
    purgeData?: boolean
    restoreGamefiles?: boolean
  }
}

export type BackupManagement = {
  target: string
  originals?: {
    status: string
    capturedAt?: number
    source?: string
    detail?: string
    files?: Array<{ name: string; valid: boolean }>
  }
  workingBaseline?: { kfc: boolean; resources: boolean; complete: boolean }
  transaction?: { pending: boolean }
  rollback?: { systemUpdates: number; modPackages: number }
  restore?: { status: string; message?: string }
}

export type UpdateQueue = {
  items: UpdateQueueItem[]
  history?: UpdateQueueItem[]
  serverApproval?: { id: string }[] | null
  error?: string
  run?: {
    state: string
    runId?: string
    finishedAt?: number
    waitForGame?: boolean
    installing?: boolean
    cancelable?: boolean
    cancelRequested?: boolean
    activeItemId?: string | null
    itemIds?: string[]
    error?: string
    restartError?: string
  } | null
}

export type CatalogItem = {
  id: string
  slug: string
  projectType: 'mod' | 'schematic' | 'modpack' | 'server'
  projectTypes: string[]
  name: string
  summary: string
  iconUrl?: string
  author?: string | null
  downloads?: number | null
  follows?: number | null
  version?: string | null
  environment?: string | null
  dateModified?: string | null
  latestVersionId?: string | null
  loaders: string[]
  categories: string[]
  gameVersions: string[]
  gallery: string[]
  installedModId?: string
  installedVersionId?: string | null
}

export type Catalog = {
  state: string
  query: string
  projectType?: string
  loader?: string[]
  category?: string[]
  gameVersion?: string[]
  sort?: string
  page?: number
  limit?: number
  total?: number
  message?: string
  items: CatalogItem[]
  categories?: string[]
  gameVersions?: string[]
  projectTypes?: string[]
  detail?: CatalogProject | null
  detailState?: string
  detailError?: string | null
  packPreview?: {
    id: string
    catalogVersionId: string
    name: string
    version: string
    mods: Array<{ id?: string; path?: string; version?: string; optional?: boolean; url?: string }>
  } | null
  packPreviewState?: string
  packPreviewError?: string | null
}

export type CatalogProject = {
  id: string
  slug: string
  projectTypes: string[]
  name: string
  summary: string
  description: string
  downloads?: number
  follows?: number
  author?: string
  dateModified?: string
  dateCreated?: string
  iconUrl?: string
  links: Record<string, string | null | undefined>
  loaders: string[]
  categories: string[]
  gameVersions: string[]
  gallery: CatalogGalleryImage[]
  versionsCount: number
  versions: CatalogProjectVersion[]
  dependencies: Array<{ id: string; name: string; summary: string }>
  schematic?: Record<string, unknown> | null
  enshroudedMod?: Record<string, unknown> | null
  enshroudedServer?: CatalogEnshroudedServer | null
  serverAccessPasswords?: CatalogServerAccessPassword[]
  installedModId?: string
  installedVersionId?: string | null
}

export type CatalogGalleryImage = {
  url: string
  rawUrl: string
  title: string
  description: string
  created: string
}

export type CatalogProjectVersion = {
  id: string
  name: string
  versionNumber: string
  published: string
  changelog: string
  versionType: string
  environment?: string
  downloads?: number
  loaders: string[]
  gameVersions: string[]
  projectTypes: string[]
  files: Array<{
    id?: string
    filename?: string
    url?: string
    primary?: boolean
    size?: number
    hashes?: Record<string, string>
    malware?: {
      status: 'pending' | 'passed' | 'manually_approved' | 'blocked'
      analysis_url: string | null
      failed: boolean
    }
  }>
  dependencies: Array<Record<string, unknown>>
}

export type CatalogEnshroudedServerGroup = {
  name?: string
  role?: string
  can_kick_ban?: boolean
  can_access_inventories?: boolean
  can_edit_world?: boolean
  can_edit_base?: boolean
  can_extend_base?: boolean
  reserved_slots?: number
  password_visibility?: string
}

export type CatalogEnshroudedServer = {
  address?: string
  query_port?: number
  verified_plays_2w?: number
  region?: string | null
  languages?: string[]
  voice_chat_enabled?: boolean
  voice_chat_mode?: string
  text_chat_enabled?: boolean
  user_groups?: CatalogEnshroudedServerGroup[]
  ping?: {
    data?: {
      latency?: { secs?: number; nanos?: number } | null
      name?: string
      game_version?: string
      map?: string
      players_online?: number
      players_max?: number
      password_protected?: boolean
    } | null
  } | null
}

export type CatalogServerAccessPassword = {
  group_name: string
  password: string
}

export type ModUpdate = {
  projectId: string
  modId: string
  name: string
  currentVersion?: string
  latestVersion?: string
  latestVersionId: string
}

export type ModUpdateCheckResult = {
  checked: number
  failed: number
  checkedAt?: number
  errors?: string[]
}

export type SchematicUpdate = {
  projectId: string
  name: string
  currentVersionId: string
  latestVersionId: string
  latestVersion?: string
  modified: boolean
}

export type ModpackUpdate = {
  projectId: string
  name: string
  currentVersion: string
  currentVersionId: string
  latestVersion: string
  latestVersionId: string
  changes: Array<{ kind: string; projectId: string }>
  conflicts: string[]
  canUpdate: boolean
}

export type UpdaterViewData = {
  mode: string
  release: Release
  installationRoot?: string
  installationRootSelected?: boolean
  enabled?: boolean
  updateQueue?: UpdateQueue
  backupManagement?: BackupManagement
  modUpdates?: ModUpdate[]
  modCheckResult?: ModUpdateCheckResult | null
  modCheckRunning?: boolean
  schematicUpdates?: SchematicUpdate[]
  schematicCheckResult?: ModUpdateCheckResult | null
  modpackUpdates?: ModpackUpdate[]
  modpackCheckResult?: ModUpdateCheckResult | null
}

export type UpdaterCommand = (
  command: string,
  payload?: Record<string, unknown>,
) => string | void

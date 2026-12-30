import type { Activity } from '../../logging/ui/log-entry'
import type {
  Release,
  UpdateQueue,
  Catalog,
  BackupManagement,
} from '../../updater/ui/update-types'
import type { Settings } from '../../loader-config/ui/loader-settings'
import type { SentrySettings } from '../../loader-config/ui/loader-settings'
import { DEFAULT_UI_TARGET_SETTINGS } from '../../loader-config/ui/module-visibility'
import type { ModInfo } from './mod-types'
import type { DiagnosticStatus } from '../../runtime-diagnostics/ui/diagnostic-status'
import type { Notice } from '../../notifications/ui/notification-types'
import type { BlueprintInfo } from '../../blueprints/ui/blueprint-types'
export type { BlueprintInfo } from '../../blueprints/ui/blueprint-types'

export type RuntimeProblemCode =
  | 'profile-unavailable'
  | 'profile-selection-invalid'
  | 'profile-error'
  | 'provider-unavailable'
  | 'runtime-not-ready'

export type Snapshot = {
  saveTools?: { levelCap?: number }
  clientProfiles?: import('./client-profiles').ClientProfileState
  vanillaSession?: boolean | null
  uiVanilla?: boolean
  remoteModsReady?: boolean
  gameRunning?: boolean
  serverServiceSupported?: boolean
  steamLaunchOptions?: string
  deckMode?: boolean
  installationId?: string
  installationTarget?: 'client' | 'server'
  discordPresenceAvailable?: boolean
  discordPresenceStatus?: 'waitingForGame' | 'connecting' | 'discordNotRunning' | 'published' | 'unavailable' | null
  diagnostics?: DiagnosticStatus
  sentryLocal: SentrySettings
  sentryRemote: SentrySettings
  dllCandidates: DllCandidate[]
  dllChainEntries: DllLoadEntry[]
  windows?: Record<
    string,
    {
      visible: boolean
      requestedVisible?: boolean
      focusTarget?: string
      focusRequestId?: number
    }
  >
  configuration?: {
    gameProfileDiscovery?: {
      state: 'searching' | 'waiting-for-world' | 'beta-active'
      profileId?: string
    } | null
    modStates?: Record<string, { state: string; code?: string; detail: string }>
    errors: string[]
    checks: Array<{
      id: string
      group: string
      state: 'ok' | 'warning' | 'neutral'
      code?: RuntimeProblemCode
      detail: string
      phase?: string
      clients?: Array<{
        steamId: string
        playerName?: string
        state: 'ok' | 'warning' | 'neutral'
        loaderVersion?: string
        issues: Array<{
          code: string
          modId?: string
          clientVersion?: string
          serverVersion?: string
          detail?: string
        }>
      }>
    }>
    assets: { state: string; detail: string }
    lastUpdate?: { version: string; build: string; installedAt: number }
  }
  serverRights?: ServerRights
  connected: boolean
  remoteServerState: 'connecting' | 'connected' | 'disconnected'
  remoteServerPeer?: string | null
  mode: string
  gameVersion: string
  version: string
  mods: ModInfo[]
  modpacks: Array<{
    id: string
    name: string
    version: string
    mods: Array<{ id: string; source: string; optional: boolean; selected: boolean; installed: boolean }>
  }>
  blueprints: BlueprintInfo[]
  blueprintsPath: string
  blueprintsEnabled: boolean
  hotkeyConflicts: Array<{
    firstId: string
    secondId: string
    binding: string
  }>
  activity: Activity[]
  notices: Notice[]
  newsTemplates?: Record<
    string,
    { title: string; message: string; beta?: boolean; englishOnly?: boolean }
  >
  readNoticeIds: string[]
  readNoticeIdsServer: string[]
  release: Release
  releaseAnnouncement?: {
    updateAvailable: boolean
    latestVersion?: string
    releaseUrl?: string | null
    changelog?: string[]
  }
  updateQueue?: UpdateQueue
  backupManagement?: BackupManagement
  settings: Settings
  catalog?: Catalog
  locale: string
  localeSetting: string
}

export type ServerView = {
  mode: 'SERVER'
  gameVersion: string
  version: string
  configuration?: Snapshot['configuration']
  dllCandidates: DllCandidate[]
  dllChainEntries: DllLoadEntry[]
  hotkeyConflicts: Snapshot['hotkeyConflicts']
  notices: Notice[]
  newsTemplates?: Snapshot['newsTemplates']
  mods: ModInfo[]
  serverRights?: ServerRights
}

export type ServerViewDetails = Omit<ServerView, 'mods'>

export type ServerPermissionValues = {
  canKickBan: boolean
  canAccessInventories: boolean
  canEditWorld: boolean
  canEditBase: boolean
  canExtendBase: boolean
}

export type ServerPermissionGroup = ServerPermissionValues & {
  name: string
  isShroudForgeAdmin: boolean
  syncServerLogs: boolean
}

export type ServerPermissionPlayer = ServerPermissionValues & {
  steamId: string
  playerName?: string
  groupName?: string
  permissionsKnown: boolean
  isShroudForgeAdmin: boolean
}

export type ServerRights = {
  groups: ServerPermissionGroup[]
  players: ServerPermissionPlayer[]
}

export type DllCandidate = {
  packageDirectory: string
  name: string
  shippedProfile: string | null
  shippedProfileFiles: string[]
  filteredDlls: string[]
  manifestState: 'valid' | 'missing' | 'invalid'
  hasLua: boolean
  capabilities: string[]
  target: 'client' | 'server' | 'both'
  manifestEnabled: boolean | null
  iniState: 'missing' | 'enabled' | 'disabled' | 'invalid' | 'filtered'
  declaredDll: string | null
  dlls: Array<{ path: string; size: number; mode?: DllLoadMode }>
  availableProfiles: Array<{ id: string; name: string }>
  selectedProfile: string | null
  source: string
  loadEntries: DllLoadEntry[]
  issues: string[]
}

export type DllLoadMode = 'library' | 'dinput8'

export type DllLoadEntry = {
  statusId: string
  path: string
  mode: DllLoadMode
  source: string
}

export type DllManagerProfile = {
  id: string
  packageDirectory: string
  name: string
  target: 'client' | 'server' | 'both'
  enabled: boolean
  approved: boolean
  compatibilityProfile?: string
  files: Array<{ path: string; mode?: DllLoadMode }>
}

export type PageId =
  | 'play'
  | 'saves'
  | 'editor'
  | 'activity'
  | 'news'
  | 'discover'
  | 'installed'
  | 'updates'
  | 'recycle-bin'
  | 'compatibility'
  | 'settings'
  | 'server-management'
  | 'themes' // Legacy start page, opens the Themes tab in Settings.
  | 'wiki'

export type LinkDefinition = {
  id: string
  labelKey: string
  descriptionKey: string
  icon: string
  appearance: string
}

export const startPageOptions: PageId[] = [
  'play',
  'news',
  'activity',
  'discover',
  'installed',
  'updates',
  'recycle-bin',
  'compatibility',
  'settings',
]

export const empty: Snapshot = {
  dllCandidates: [],
  dllChainEntries: [],
  connected: false,
  remoteServerState: 'connecting',
  mode: 'DESKTOP',
  gameVersion: '',
  version: '',
  mods: [],
  modpacks: [],
  blueprints: [],
  blueprintsPath: '',
  blueprintsEnabled: true,
  hotkeyConflicts: [],
  activity: [],
  notices: [],
  readNoticeIds: [],
  readNoticeIdsServer: [],
  locale: 'en-GB',
  localeSetting: 'system',
  release: {
    currentVersion: '',
    updaterAvailable: false,
    updateAvailable: false,
    state: 'idle',
    staged: false,
  },
  releaseAnnouncement: { updateAvailable: false },
  updateQueue: { items: [] },
  backupManagement: {
    target: 'client',
    originals: { status: 'missing' },
    workingBaseline: { kfc: false, resources: false, complete: false },
    transaction: { pending: false },
    rollback: { systemUpdates: 0, modPackages: 0 },
    restore: { status: 'idle' },
  },
  sentryLocal: {
    enabled: false,
    consentVersion: 0,
    categories: {
      applicationErrors: true,
      modStartupErrors: true,
      updateFailures: true,
      selectedWarnings: true,
    },
  },
  sentryRemote: {
    enabled: false,
    consentVersion: 0,
    categories: {
      applicationErrors: true,
      modStartupErrors: true,
      updateFailures: true,
      selectedWarnings: true,
    },
  },
  settings: {
    targetUi: DEFAULT_UI_TARGET_SETTINGS,
    compactMode: false,
    reducedMotion: false,
    showNativeModMenu: true,
    discordRichPresence: true,
    zoomPercent: 100,
    usernameMode: 'auto',
    detectedUsername: null,
    effectiveUsername: 'Flameborn',
    usernameSource: 'fallback',
    messageNameFallback: 'Flameborn',
    logLevel: 'INFO',
    exportEnabled: true,
    runtimeProfileId: null,
    runtimeProfiles: [],
    diagnosticJobs: [],
    diagnosticJobErrors: [],
    diagnosticJobDirectory: '',
    diagnosticSelectedJobId: 'runtime.overview',
    paths: [],
    baseUrl: 'https://api.shroudedit.com',
    projectId: 'shroudforge',
  },
  catalog: { state: 'idle', query: '', items: [] },
}

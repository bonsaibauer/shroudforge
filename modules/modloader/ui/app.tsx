import { Desktop, InstallationPicker, isDesktop, launchGame, type DesktopTargets } from './desktop'
import { useDeckNavigation } from './use-deck-navigation'
import type { Settings } from '../../loader-config/ui/loader-settings'
import {
  isTargetUiVisible,
  resolveUiTargetSettings,
} from '../../loader-config/ui/module-visibility'
import { post, postRequest } from '../../transport/ui/send-host-command'
import { useEffect, useMemo, useRef, useState } from 'react'
import { I18nProvider, useI18n } from '../../ui-resources/i18n'
import { PageId, ServerView, Snapshot, empty } from './ui-snapshot'
import type { ServerViewDetails } from './ui-snapshot'
import type { NoticeAction } from '../../notifications/ui/notification-types'
import type { RuntimeProblemCode } from './ui-snapshot'
import type { ModInfo } from './mod-types'
import { logUiEvent } from '../../logging/ui/log-ui-event'
import { Chirper } from '../../notifications/ui/show-notice-popup'
import { useNotifications } from '../../notifications/ui/read-notifications'
import { countAvailableUpdates } from '../../updater/ui/list-available-updates'
import { useUpdateQueueToasts } from '../../updater/ui/use-update-queue-toasts'
import { Toasts, useCommandToasts } from '../../notifications/ui/show-toasts'
import { Nav, NavGroup } from '../../ui-resources/show-navigation'
import { ModIcon } from './show-mod-icon'
import { ModPage, NativeModPage } from './show-mod'
import { useUiUpdates } from './receive-ui-updates'
import { RemoteTargetSwitch, ServerAdminVisual, TopBar } from './show-top-bar'
import { Page } from './show-page'
import { UiErrorBoundary } from './show-ui-error'
import { compatibilityNavigationStatus } from './show-compatibility'
import type { CompatibilityTab } from './show-compatibility'
import { PageZoomProvider } from '../../ui-resources/show-page-header'
import { FeatureBanner } from '../../ui-resources/show-feature-banner'
import { Segmented } from '../../ui-resources/choose-segment'
import { Icon } from '../../ui-resources/show-icon'
import type { TranslationKey } from '../../ui-resources/i18n'
import { DEFAULT_WIKI_CATEGORY } from '../../wiki/mediawiki-api'
import { createRoot } from 'react-dom/client'
import flyingDragon from '../../../assets/branding/new/shroudforge-dragon-flight.svg'
import shroudEditHammer from '../../../assets/shroudedit-hammer.png'
import { ThemeEffects } from './themes/theme-effects'
import {
  SentryConsentDialog,
  saveSentrySettings,
  SENTRY_CONSENT_VERSION,
  type ShroudForgeWelcomeMod,
} from './show-sentry-settings'
import { isAnimatedTheme, themeForTarget } from './themes/theme-types'
import type { AnimatedThemeId, ThemeId } from './themes/theme-types'
import type { ModUpdate, UpdaterCommand } from '../../updater/ui/update-types'
import './styles.css'

const SHOW_SHROUDEDIT_COMING_SOON = true
const SHROUDEDIT_SUPPORT_EMAIL = 'support@shroudedit.com'

function runtimeProblemMessage(code: RuntimeProblemCode | undefined): TranslationKey {
  switch (code) {
    case 'profile-unavailable':
      return 'runtime.blocker.profileUnavailable'
    case 'profile-selection-invalid':
      return 'runtime.blocker.profileSelectionInvalid'
    case 'profile-error':
      return 'runtime.blocker.profileError'
    case 'provider-unavailable':
      return 'runtime.blocker.providerUnavailable'
    case 'runtime-not-ready':
      return 'runtime.blocker.runtimeNotReady'
    default:
      return 'runtime.blocker.generic'
  }
}

export function App({ targets }: { targets?: DesktopTargets } = {}) {
  const { t, setLocale } = useI18n()
  const [data, setData] = useState<Snapshot>(empty)
  const remoteFiles = targets?.entries[targets.index]?.profile
  const [page, setPage] = useState<PageId>(remoteFiles || targets?.runtimeP2p ? 'server-management' : 'news')
  const [discoverHomeRequest, setDiscoverHomeRequest] = useState(0)
  const [installedTab, setInstalledTab] = useState<'mods' | 'schematics' | 'modpacks'>('mods')
  const [selectedMod, setSelectedMod] = useState<string | null>(null)
  useDeckNavigation(data.deckMode === true, () => {
    const modal = document.querySelector<HTMLElement>('[aria-modal="true"]')
    if (modal) modal.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }))
    else if (selectedMod) setSelectedMod(null)
    else document.querySelector<HTMLElement>('.sidebar button:not(:disabled)')?.focus()
  })
  const [selectedWikiArticle, setSelectedWikiArticle] = useState<string | null>(null)
  const [wikiCategory, setWikiCategory] = useState(DEFAULT_WIKI_CATEGORY)
  const [compatibilityTab, setCompatibilityTab] = useState<CompatibilityTab>('mod-detection')
  const [dismissedBannerKey, setDismissedBannerKey] = useState<string | null>(null)
  const [chirper, setChirper] = useState(false)
  const [settings, setSettings] = useState<Settings>(empty.settings)
  const [remoteTarget, setRemoteTarget] = useState<'client' | 'server'>(targets?.runtimeP2p || targets?.entries[targets.index]?.server ? 'server' : 'client')
  const [serverView, setServerView] = useState<ServerView | null>(null)
  const [serverAdminAuthenticated, setServerAdminAuthenticated] = useState(false)
  const [serverAdminGroupName, setServerAdminGroupName] = useState<string | null>(null)
  const [serverAdminLoginPending, setServerAdminLoginPending] = useState(false)
  const [serverAdminLoginError, setServerAdminLoginError] = useState<string | null>(null)
  const [confirmServerVanilla, setConfirmServerVanilla] = useState(false)
  const [shroudForgeModsWelcomeOpen, setShroudForgeModsWelcomeOpen] = useState(false)
  const pendingServerLogin = useRef<string | null>(null)
  const lastRuntimePeer = useRef<string | null>(null)
  const pendingDragonRequest = useRef<string | null>(null)
  const pendingThemeEffects = useRef(new Map<string, AnimatedThemeId>())
  const pendingThemeSettings = useRef(new Map<string, { key: 'clientTheme' | 'serverTheme' | 'christmas'; value: ThemeId | boolean; previous: ThemeId | boolean }>())
  const themeEffectSequence = useRef(0)
  const selectedTheme = themeForTarget(
    settings.modulePreferences?.themes as Record<string, unknown> | undefined,
    remoteTarget,
  )
  const christmasEnabled = settings.modulePreferences?.themes?.christmas === true
  const selectedThemeRef = useRef<ThemeId>(selectedTheme)
  selectedThemeRef.current = selectedTheme
  const [themeBurst, setThemeBurst] = useState<{ id: number; theme: AnimatedThemeId } | null>(null)
  const [dragonFlight, setDragonFlight] = useState(0)
  const [read, setRead] = useState<Record<'client' | 'server', string[]>>({
    client: [],
    server: [],
  })
  const previousBannerKey = useRef<string | null>(null)
  const {
    messages: saveMessages,
    notifyCommandResult,
    dismissCommandToast,
  } = useCommandToasts()
  useUpdateQueueToasts(data.updateQueue, notifyCommandResult)
  useUiUpdates({
    data,
    setData,
    setSettings,
    setRead,
    setLocale,
    setPage,
    setSelectedMod,
    notifyCommandResult,
  })
  useEffect(() => {
    document.body.classList.toggle('compact', settings.compactMode)
    document.body.classList.toggle('reduced-motion', settings.reducedMotion)
  }, [settings.compactMode, settings.reducedMotion])
  useEffect(() => {
    if (targets) return
    setRemoteTarget(
      settings.modulePreferences?.modloaderUi?.remoteTarget === 'server'
        ? 'server'
        : 'client',
    )
  }, [settings.modulePreferences?.modloaderUi?.remoteTarget])
  useEffect(() => {
    if (!targets?.runtimeP2p) return
    const peer = data.connected && data.remoteServerState === 'connected'
      ? data.remoteServerPeer ?? null : null
    if (!peer || (lastRuntimePeer.current && lastRuntimePeer.current !== peer)) {
      pendingServerLogin.current = null
      setServerAdminLoginPending(false)
      setServerAdminAuthenticated(false)
      setServerAdminGroupName(null)
      setServerView(null)
    }
    lastRuntimePeer.current = peer
  }, [targets?.runtimeP2p, data.connected, data.remoteServerState, data.remoteServerPeer])
  useEffect(() => {
    const onCommandResult = (event: Event) => {
      const result = (event as CustomEvent<{
        requestId: string
        success: boolean
        message?: string
        groupName?: string
      }>).detail
      const pendingThemeSetting = result?.requestId
        ? pendingThemeSettings.current.get(result.requestId)
        : undefined
      if (result?.requestId && pendingThemeSetting) {
        pendingThemeSettings.current.delete(result.requestId)
        if (!result.success) {
          setSettings((current) => {
            const themes = current.modulePreferences?.themes ?? {}
            if (themes[pendingThemeSetting.key] !== pendingThemeSetting.value) return current
            return {
              ...current,
              modulePreferences: {
                ...current.modulePreferences,
                themes: { ...themes, [pendingThemeSetting.key]: pendingThemeSetting.previous },
              },
            }
          })
        }
      }
      const requestedEffect = result?.requestId
        ? pendingThemeEffects.current.get(result.requestId)
        : undefined
      if (result?.requestId && requestedEffect) {
        pendingThemeEffects.current.delete(result.requestId)
        if (result.success)
          setThemeBurst({ id: ++themeEffectSequence.current, theme: requestedEffect })
      }
      if (result?.requestId === pendingServerLogin.current) {
        pendingServerLogin.current = null
        setServerAdminLoginPending(false)
        setServerAdminAuthenticated(result.success)
        setServerAdminGroupName(
          result.success ? result.groupName ?? 'Server admin' : null,
        )
        setServerAdminLoginError(result.success ? null : result.message ?? 'Admin authentication failed')
      } else if (
        remoteTarget === 'server' &&
        !result?.success &&
        (result?.message?.startsWith('Server admin access expired') ||
          result?.message?.startsWith('Sign in with a server admin group'))
      ) {
        setServerAdminAuthenticated(false)
        setServerAdminGroupName(null)
        setServerView(null)
        setServerAdminLoginError(result.message ?? 'Server admin access expired')
      }
      if (result?.requestId === pendingDragonRequest.current) {
        pendingDragonRequest.current = null
        if (result.success && !settings.reducedMotion &&
            !window.matchMedia('(prefers-reduced-motion: reduce)').matches) {
          setDragonFlight((flight) => flight + 1)
        }
      }
    }
    window.addEventListener('shroudforge-command-result', onCommandResult)
    return () => window.removeEventListener('shroudforge-command-result', onCommandResult)
  }, [remoteTarget, settings.reducedMotion])

  useEffect(() => {
    if (!dragonFlight) return
    const timeout = window.setTimeout(() => setDragonFlight(0), 9000)
    return () => window.clearTimeout(timeout)
  }, [dragonFlight])

  useEffect(() => {
    if (!themeBurst) return
    const timeout = window.setTimeout(() => setThemeBurst(null), 4800)
    return () => window.clearTimeout(timeout)
  }, [themeBurst])

  const rememberThemeEffectRequest = (requestId: string | void) => {
    if (requestId && isAnimatedTheme(selectedThemeRef.current))
      pendingThemeEffects.current.set(requestId, selectedThemeRef.current)
  }
  const onUpdaterCommand: UpdaterCommand = (command, payload = {}) => {
    if (remoteFiles && command === 'install-mod' && typeof payload.projectId === 'string') {
      targets?.updateServer('plan-catalog', {
        projectId: payload.projectId,
        versionId: typeof payload.versionId === 'string' ? payload.versionId : undefined,
        modId: typeof payload.modId === 'string' ? payload.modId : undefined,
      })
      return
    }
    if (remoteFiles && (command === 'check-updates' || command === 'check-all-updates' || command === 'start-update-queue')) {
      if (command === 'start-update-queue') {
        targets?.updateServer('plan-queue', undefined, Array.isArray(payload.ids) ? payload.ids : [])
      } else {
        targets?.updateServer('check-release')
      }
      return
    }
    const requestId = postRequest(command, payload)
    if (
      (command === 'install-mod' && payload.contentType === 'mod') ||
      command === 'install-selected-mods'
    )
      rememberThemeEffectRequest(requestId)
    return requestId
  }
  const changeTheme = (theme: ThemeId) => {
    const key = remoteTarget === 'client' ? 'clientTheme' : 'serverTheme'
    const themes = settings.modulePreferences?.themes ?? {}
    const previous = themeForTarget(themes, remoteTarget)
    if (theme === previous) return
    setSettings((current) => ({
      ...current,
      modulePreferences: {
        ...current.modulePreferences,
        themes: { ...(current.modulePreferences?.themes ?? {}), [key]: theme },
      },
    }))
    const requestId = postRequest('save-setting', {
      scope: 'module', module: 'themes', key, value: theme,
    })
    pendingThemeSettings.current.set(requestId, { key, value: theme, previous })
  }
  const changeChristmas = (enabled: boolean) => {
    const previous = settings.modulePreferences?.themes?.christmas === true
    if (enabled === previous) return
    setSettings((current) => ({
      ...current,
      modulePreferences: {
        ...current.modulePreferences,
        themes: { ...(current.modulePreferences?.themes ?? {}), christmas: enabled },
      },
    }))
    const requestId = postRequest('save-setting', {
      scope: 'module', module: 'themes', key: 'christmas', value: enabled,
    })
    pendingThemeSettings.current.set(requestId, { key: 'christmas', value: enabled, previous })
  }

  useEffect(() => {
    const onRemoteModData = (event: Event) => {
      const detail = (event as CustomEvent<{
        mods?: ModInfo[]
        mod?: ModInfo
        serverView?: ServerViewDetails
        serverRights?: ServerView['serverRights']
      }>).detail
      if (Array.isArray(detail?.mods)) {
        const view = detail.serverView
        if (view) {
          const mods = detail.mods
          setServerView((current) => ({
            ...view,
            mode: 'SERVER',
            version: view.version ?? '',
            mods,
            serverRights: current?.serverRights ?? view.serverRights,
            dllCandidates: view.dllCandidates ?? [],
            dllChainEntries: view.dllChainEntries ?? [],
            hotkeyConflicts: view.hotkeyConflicts ?? [],
            notices: view.notices ?? [],
          }))
        }
      } else if (detail?.mod && typeof detail.mod.id === 'string') {
        const updated = detail.mod
        setServerView((current) =>
          current
            ? { ...current, mods: current.mods.map((mod) => ((mod.instanceKey ?? mod.id) === (updated.instanceKey ?? updated.id) ? updated : mod)) }
            : current,
        )
      } else if (detail?.serverRights) {
        setServerView((current) =>
          current
            ? { ...current, serverRights: detail.serverRights }
            : {
                mode: 'SERVER',
                gameVersion: '',
                version: '',
                dllCandidates: [],
                dllChainEntries: [],
                hotkeyConflicts: [],
                notices: [],
                mods: [],
                serverRights: detail.serverRights,
              },
        )
      }
    }
    window.addEventListener('shroudforge-remote-mod-data', onRemoteModData)
    return () =>
      window.removeEventListener('shroudforge-remote-mod-data', onRemoteModData)
  }, [])

  useEffect(() => {
    if (remoteTarget !== 'server' || data.vanillaSession || data.installationTarget === 'server') {
      setServerView(null)
      return
    }
    if (!serverAdminAuthenticated) return
    postRequest('fetch-server-mods', { locale: data.locale })
    postRequest('fetch-server-rights')
  }, [remoteTarget, serverAdminAuthenticated, data.locale, data.vanillaSession, data.installationTarget])

  const activeData: Snapshot = remoteTarget === 'server' && data.installationTarget !== 'server'
    ? {
        ...data,
        ...(serverView ?? {}),
        uiVanilla: data.vanillaSession === true,
        vanillaSession: serverView ? false : null,
        mode: 'SERVER',
        gameVersion: serverView?.gameVersion ?? '',
        mods: serverAdminAuthenticated ? serverView?.mods ?? [] : [],
        notices: serverAdminAuthenticated ? serverView?.notices ?? [] : [],
        newsTemplates: serverAdminAuthenticated ? serverView?.newsTemplates : {},
        configuration: serverAdminAuthenticated ? serverView?.configuration : undefined,
        dllCandidates: serverAdminAuthenticated ? serverView?.dllCandidates ?? [] : [],
        dllChainEntries: serverAdminAuthenticated ? serverView?.dllChainEntries ?? [] : [],
        hotkeyConflicts: serverAdminAuthenticated ? serverView?.hotkeyConflicts ?? [] : [],
        release: remoteTarget === 'server'
          ? { ...data.release, updateAvailable: false, staged: false }
          : data.release,
        releaseAnnouncement: remoteTarget === 'server'
          ? { updateAvailable: false }
          : data.releaseAnnouncement,
        readNoticeIds: read.server,
      }
    : { ...data, uiVanilla: data.vanillaSession === true, mode: data.installationTarget === 'server' ? 'SERVER' : data.mode, readNoticeIds: read[remoteTarget] }
  const displayedMods = activeData.mods
  const vanillaKey = remoteTarget === 'server' ? 'vanillaServer' : 'vanillaClient'
  const vanillaRequested = data.settings.modulePreferences?.modloaderUi?.[vanillaKey] === true
  const gameModeDisabled = !!remoteFiles || remoteTarget === 'server' && data.installationTarget !== 'server' &&
    (!serverAdminAuthenticated || data.vanillaSession === true)
  const localTarget = data.installationTarget === 'server' ? 'server' : 'client'
  const localSentryConsentPending = data.version !== '' && !data.release.legacyMigrationRequired &&
    data.sentryLocal.consentVersion < SENTRY_CONSENT_VERSION
  const remoteSentryConsentPending = data.version !== '' &&
    data.installationTarget === 'client' &&
    remoteTarget === 'server' &&
    serverAdminAuthenticated &&
    data.remoteServerState === 'connected' &&
    data.sentryRemote.consentVersion < SENTRY_CONSENT_VERSION
  const sentryConsentScope = localSentryConsentPending
    ? 'local'
    : remoteSentryConsentPending
      ? 'remote'
      : null
  const installedShroudForgeModIds = data.mods
    .filter((mod) => !mod.packId && !mod.nativeOnly)
    .map((mod) => mod.id)
  const saveSentryConsent = (
    value: import('../../loader-config/ui/loader-settings').SentrySettings,
    target: 'local' | 'server',
  ) => saveSentrySettings(value, target)
  const finishSentryConsent = (
    value: import('../../loader-config/ui/loader-settings').SentrySettings,
  ) => {
    if (sentryConsentScope === 'remote')
      setData((current) => ({ ...current, sentryRemote: value }))
    else {
      setData((current) => ({ ...current, sentryLocal: value }))
      if (data.sentryLocal.consentVersion === 0) setShroudForgeModsWelcomeOpen(true)
    }
  }
  const installShroudForgeMods = (
    mods: readonly ShroudForgeWelcomeMod[],
  ) => {
    const installedIds = new Set(installedShroudForgeModIds)
    const selectedMods = mods.filter((mod) => !installedIds.has(mod.id))
    if (selectedMods.length > 0) {
      onUpdaterCommand('install-selected-mods', {
        mods: selectedMods.map((mod) => ({ projectId: mod.id, title: mod.name })),
      })
    }
    setShroudForgeModsWelcomeOpen(false)
  }
  const consentDialogScope = shroudForgeModsWelcomeOpen ? 'local' : sentryConsentScope
  const consentDialogValue = consentDialogScope === 'remote'
    ? data.sentryRemote
    : data.sentryLocal
  const consentDialogTarget = consentDialogScope === 'remote'
    ? 'server'
    : localTarget
  const vanillaSessionActive = data.vanillaSession === true
  const showVanillaBanner = vanillaRequested || vanillaSessionActive
  const selectGameMode = (nextVanilla: boolean) => {
    if (nextVanilla === vanillaRequested || gameModeDisabled) return
    if (remoteTarget === 'server' && nextVanilla) {
      setConfirmServerVanilla(true)
      return
    }
    const requestId = postRequest('save-setting', {
      scope: 'module', module: 'modloaderUi', key: vanillaKey, value: nextVanilla,
    })
    if (!nextVanilla) pendingDragonRequest.current = requestId
  }
  useEffect(() => {
    if (!confirmServerVanilla) return
    const cancel = (event: KeyboardEvent) => {
      if (event.key !== 'Escape') return
      event.preventDefault()
      event.stopImmediatePropagation()
      setConfirmServerVanilla(false)
    }
    window.addEventListener('keydown', cancel, true)
    return () => window.removeEventListener('keydown', cancel, true)
  }, [confirmServerVanilla])

  useEffect(() => {
    if (remoteTarget !== 'server' || vanillaRequested ||
        (data.installationTarget !== 'server' && (!serverAdminAuthenticated || data.vanillaSession))) {
      setConfirmServerVanilla(false)
    }
  }, [remoteTarget, vanillaRequested, data.installationTarget, serverAdminAuthenticated, data.vanillaSession])

  const newsSource = {
    ...activeData,
    updatesEnabled: activeData.settings.modulePreferences?.updates?.enabled === true,
  }
  const {
    news,
    unread,
    chirperSeverity,
    chirperTitle,
    chirperItems,
    chirperMotion,
    markRead,
  } = useNotifications(
    newsSource,
    settings,
    remoteTarget,
    read[remoteTarget],
    setRead,
    remoteTarget === 'client'
      ? data.newsTemplates !== undefined
      : serverAdminAuthenticated && serverView !== null,
  )
  const activeMod = displayedMods.find((mod) => (mod.instanceKey ?? mod.id) === selectedMod)
  const activeModUpdate = activeMod && (activeData.settings.modulePreferences?.updates?.mods?.latestUpdates as ModUpdate[] | undefined)
    ?.find((update) => update.modId === activeMod.id && update.currentVersion === activeMod.version
      && update.latestVersion !== activeMod.version && Boolean(update.latestVersionId))
  const activeModUpdateQueued = Boolean(activeModUpdate && activeData.updateQueue?.items.some((item) =>
    item.id === `mod-update:${activeModUpdate.projectId}:${activeModUpdate.modId}`
      && !['complete', 'cancelled', 'error'].includes(item.state)))
  const compatibilityStatus = compatibilityNavigationStatus(activeData)
  const runtimeCheck = activeData.configuration?.checks.find((check) => check.id === 'runtime')
  const clientRuntimeCheck = data.configuration?.checks.find((check) => check.id === 'runtime')
  const targetUi = useMemo(
    () => resolveUiTargetSettings(settings.targetUi),
    [settings.targetUi],
  )
  const pageVisible = (id: PageId, target: 'client' | 'server' = remoteTarget) =>
    (targets?.runtimeP2p
      ? ['server-management', 'installed', 'settings', 'activity', 'compatibility', 'wiki', 'news'].includes(id)
      : remoteFiles
      ? id === 'updates' || id === 'server-management' || (['installed', 'discover'].includes(id) && !!data.remoteModsReady)
      : isTargetUiVisible('pages', id === 'themes' ? 'settings' : id, target, targetUi)) &&
    (id !== 'compatibility' ||
      ['modDetection', 'dllManager', 'modloaderUi', 'runtimeDiagnostics'].some((module) =>
        isTargetUiVisible('modules', module, target, targetUi),
      ))
  const firstVisiblePage = (target: 'client' | 'server'): PageId => {
    const pages: PageId[] = [
      'news',
      'activity',
      'installed',
      'compatibility',
      'discover',
      'updates',
      'recycle-bin',
      'settings',
      'server-management',
      'wiki',
    ]
    return pages.find((id) => pageVisible(id, target)) ?? 'settings'
  }
  useEffect(() => {
    if (!pageVisible(page)) {
      setPage(firstVisiblePage(remoteTarget))
      setSelectedMod(null)
      setSelectedWikiArticle(null)
    } else if (!pageVisible('installed') && selectedMod) {
      setSelectedMod(null)
    }
  }, [page, remoteTarget, selectedMod, targetUi])
  const serverAdminLoginRequiresWorld = !data.connected ||
    clientRuntimeCheck?.phase === 'main-menu' ||
    clientRuntimeCheck?.phase === 'waiting-world'
  const serverAdminLoginAvailable = data.installationTarget === 'client' && data.connected &&
    (data.mode === 'DESKTOP' || clientRuntimeCheck?.phase === 'normal') &&
    (data.mode !== 'DESKTOP' || Boolean(data.remoteServerPeer)) &&
    data.remoteServerState === 'connected'
  const serverAdminLoginSearching = data.installationTarget === 'client' && data.connected &&
    (data.mode === 'DESKTOP' || clientRuntimeCheck?.phase === 'normal') &&
    data.remoteServerState === 'connecting'
  const profileDiscovery = isTargetUiVisible('modules', 'gameProfileDiscovery', remoteTarget, targetUi)
    ? activeData.configuration?.gameProfileDiscovery
    : undefined
  const profileSearching = profileDiscovery?.state === 'searching'
  const profileWaitingForWorld = profileDiscovery?.state === 'waiting-for-world'
  const profileBetaActive = profileDiscovery?.state === 'beta-active'
  const profileDiscoveryPending = profileSearching || profileWaitingForWorld
  const runtimeBannerKey = data.vanillaSession !== true &&
    isTargetUiVisible('modules', 'runtimeDiagnostics', remoteTarget, targetUi) &&
    runtimeCheck?.state === 'warning'
    ? `runtime:${runtimeCheck.code ?? 'generic'}`
    : null
  const profileBannerKey = data.vanillaSession !== true && runtimeCheck?.state !== 'warning' &&
    profileDiscovery &&
    (profileDiscoveryPending || (profileBetaActive && !runtimeCheck?.code))
    ? `profile:${profileDiscovery.state}:${profileDiscovery.profileId ?? ''}`
    : null
  const activeBannerKey = runtimeBannerKey ?? profileBannerKey
  useEffect(() => {
    setDismissedBannerKey(null)
    if (previousBannerKey.current !== activeBannerKey) {
      const previous = previousBannerKey.current
      previousBannerKey.current = activeBannerKey
      if (activeBannerKey || previous) {
        logUiEvent({
          level: 'TRACE',
          source: 'modloader',
          operation: 'status-banner-changed',
          subject: activeBannerKey ?? 'none',
          message: `Active status banner changed from ${previous ?? 'none'} to ${activeBannerKey ?? 'none'}.`,
        })
      }
    }
  }, [activeBannerKey])
  const showRuntimeBlocker = runtimeBannerKey !== null &&
    dismissedBannerKey !== runtimeBannerKey
  const showProfileDiscovery = profileBannerKey !== null &&
    dismissedBannerKey !== profileBannerKey
  const dismissBanner = () => {
    if (activeBannerKey) {
      logUiEvent({
        level: 'DEBUG',
        source: 'modloader',
        operation: 'dismiss-status-banner',
        subject: activeBannerKey,
        message: 'User dismissed the status banner.',
      })
      setDismissedBannerKey(activeBannerKey)
      notifyCommandResult({
        requestId: `dismiss-${activeBannerKey}`,
        success: true,
        message: 'settings.modules.windowClosed',
        level: 'info',
      })
    }
  }
  const bannerDismiss = {
    label: t('common.dismiss'),
    onClick: dismissBanner,
  }
  useEffect(() => {
    if (!targets) return
    const open = () => { if (pageVisible('updates')) navigate('updates') }
    const openEditor = () => {
      if (pageVisible('installed') && data.mods.some(mod => mod.id === 'world-editor')) {
        setPage('installed')
        setSelectedMod(data.mods.find(mod => mod.id === 'world-editor')?.instanceKey ?? 'world-editor')
      }
    }
    window.addEventListener('shroudforge-open-updates', open)
    window.addEventListener('shroudforge-open-world-editor-settings', openEditor)
    return () => {
      window.removeEventListener('shroudforge-open-updates', open)
      window.removeEventListener('shroudforge-open-world-editor-settings', openEditor)
    }
  }, [targets, remoteTarget, targetUi])
  const changeRemoteTarget = (target: 'client' | 'server') => {
    if (target === remoteTarget) return
    if (targets) return targets.change(target === 'server')
    setRemoteTarget(target)
    setServerView(null)
    setSelectedMod(null)
    setServerAdminLoginError(null)
    if (!pageVisible(page, target)) {
      setSelectedWikiArticle(null)
      setPage(firstVisiblePage(target))
    }
    postRequest('save-setting', {
      scope: 'module',
      module: 'modloaderUi',
      key: 'remoteTarget',
      value: target,
    })
  }
  const wikiTarget = () => {
    const configured = targetUi.wikiLinkTarget
    const requested = configured === 'current' ? remoteTarget : configured
    if (pageVisible('wiki', requested)) return requested
    if (pageVisible('wiki', remoteTarget)) return remoteTarget
    const other = remoteTarget === 'client' ? 'server' : 'client'
    return pageVisible('wiki', other) ? other : requested
  }
  const navigateToWiki = (
    destination:
      | { type: 'article'; articleId: string }
      | { type: 'category'; category: string },
  ) => {
    const target = wikiTarget()
    if (!pageVisible('wiki', target)) return
    if (target !== remoteTarget) changeRemoteTarget(target)
    setSelectedMod(null)
    if (destination.type === 'category') {
      setWikiCategory(destination.category)
      setSelectedWikiArticle(null)
    } else {
      setSelectedWikiArticle(destination.articleId)
    }
    setPage('wiki')
  }
  const navigate = (next: PageId) => {
    if (next === 'wiki') {
      navigateToWiki({ type: 'category', category: wikiCategory || DEFAULT_WIKI_CATEGORY })
      return
    }
    if (!pageVisible(next)) return
    if (next === 'discover') setDiscoverHomeRequest((current) => current + 1)
    setSelectedMod(null)
    setSelectedWikiArticle(null)
    setPage(next)
  }
  const changeInstalledTab = (tab: 'mods' | 'schematics' | 'modpacks') => {
    if (targets?.runtimeP2p && tab !== 'mods') return
    if (
      tab === 'schematics' &&
      !(settings.modulePreferences?.schematics?.enabled ?? data.schematicsEnabled)
    ) return
    setInstalledTab(tab)
    if (tab !== 'mods') setSelectedMod(null)
  }
  useEffect(() => {
    if (
      !(settings.modulePreferences?.schematics?.enabled ?? data.schematicsEnabled) &&
      installedTab === 'schematics'
    ) {
      setInstalledTab('mods')
    }
  }, [data.schematicsEnabled, installedTab, settings.modulePreferences?.schematics?.enabled])
  const openWikiArticle = (articleId: string) =>
    navigateToWiki({ type: 'article', articleId })
  const openWikiHelpArticle = pageVisible('wiki', wikiTarget()) ? openWikiArticle : undefined
  const openWikiCategory = (category: string) =>
    navigateToWiki({ type: 'category', category })
  const openCompatibility = (tab: CompatibilityTab) => {
    if (!pageVisible('compatibility')) return
    setSelectedMod(null)
    setSelectedWikiArticle(null)
    setCompatibilityTab(tab)
    setPage('compatibility')
  }
  const savePageZoom = (zoomPercent: number) => {
    setSettings((current) => ({ ...current, zoomPercent }))
    postRequest('save-setting', {
      scope: 'general',
      key: 'zoomPercent',
      value: zoomPercent,
    })
  }

  const runNoticeAction = (action: NoticeAction) => {
    if (action.kind === 'open-installed-mods') navigate('installed')
    else if (action.kind === 'open-wiki') navigate('wiki')
    else if (action.kind === 'open-mod' && action.target) {
      if (activeData.mods.some((mod) => mod.id === action.target) && pageVisible('installed')) {
        setSelectedWikiArticle(null)
        setInstalledTab('mods')
        setPage('installed')
        setSelectedMod(activeData.mods.find((mod) => mod.id === action.target)?.instanceKey ?? action.target)
      } else navigate('installed')
    } else if (
      action.kind === 'open-debug-console' &&
      isTargetUiVisible('modules', 'debugConsole', remoteTarget, targetUi)
    )
      postRequest('set-window-visibility', {
        module: 'debugConsole',
        visible: true,
      })
    else if (
      action.kind === 'check-updates' &&
      pageVisible('updates')
    ) postRequest('check-updates')
    else if (action.kind === 'open-updates' && pageVisible('updates')) navigate('updates')
    else if (
      action.kind === 'queue-system-update' &&
      pageVisible('updates')
    )
      postRequest('queue-system-update')
  }

  return (
    <main className={`shell${data.deckMode ? ' deck-mode' : ''} ${remoteTarget === 'server' ? 'server-target-active' : ''}${selectedTheme !== 'standard' ? ` theme-active-${selectedTheme}` : ''}`}>
      <ThemeEffects theme={selectedTheme} burst={themeBurst} reducedMotion={settings.reducedMotion} />
      {dragonFlight > 0 && (
        <img key={dragonFlight} className="modded-dragon-flight"
          src={flyingDragon} alt="" aria-hidden="true" draggable={false} />
      )}
      <Toasts
        errors={activeData.configuration?.errors}
        messages={saveMessages}
        onDismissMessage={dismissCommandToast}
      />
      <TopBar
        data={activeData}
        remoteTarget={remoteTarget}
        serverAdminAuthenticated={serverAdminAuthenticated}
        serverAdminGroupName={serverAdminGroupName}
        serverAdminLoginAvailable={serverAdminLoginAvailable}
        serverAdminLoginRequiresWorld={serverAdminLoginRequiresWorld}
        serverAdminLoginSearching={serverAdminLoginSearching}
        serverAdminLoginPending={serverAdminLoginPending}
        serverAdminLoginError={serverAdminLoginError}
        onRemoteAdminLogin={(password) => {
          if (!serverAdminLoginAvailable) return
          setServerAdminLoginError(null)
          const requestId = postRequest('remote-admin-login', { password })
          pendingServerLogin.current = requestId
          setServerAdminLoginPending(true)
        }}
        onRemoteTargetChange={changeRemoteTarget}
        onOpenWikiCategory={openWikiCategory}
        onOpenWikiArticle={openWikiHelpArticle}
        showChirper={pageVisible('news')}
        christmasEnabled={christmasEnabled}
        isWikiPage={page === 'wiki'}
        unread={unread.length}
        severity={chirperSeverity}
        crowded={unread.length >= 5}
        motion={chirperMotion}
        title={chirperTitle}
        onChirper={() => setChirper(true)}
      />
      <PageZoomProvider
        zoomPercent={settings.zoomPercent ?? 100}
        onChange={savePageZoom}
      >
        <div className="workspace">
          <aside className="sidebar">
            <div className="sidebar-target">
              {isDesktop && activeData.installationTarget === 'client' && !activeData.gameRunning && activeData.installationId &&
                <div className="remote-target game-start-target">
                  <button type="button" className="active"
                    onClick={() => launchGame(activeData.installationId!)}>{t('desktop.start')}</button>
                </div>}
              <div className="remote-target game-mode-target" role="group"
                aria-label={`${t('vanilla.enable')} / ${t('vanilla.button')}`}
              >
                <button type="button" className={!vanillaRequested ? 'active' : ''}
                  aria-pressed={!vanillaRequested} disabled={gameModeDisabled}
                  onClick={() => selectGameMode(false)}>{t('vanilla.enable')}</button>
                <button type="button" className={vanillaRequested ? 'active' : ''}
                  aria-pressed={vanillaRequested} disabled={gameModeDisabled}
                  onClick={() => selectGameMode(true)}>{t('vanilla.button')}</button>
              </div>
              <RemoteTargetSwitch
                remoteTarget={remoteTarget}
                onChange={changeRemoteTarget}
              />
              {targets && <InstallationPicker key={activeData.installationId} targets={targets} snapshot={activeData} />}
            </div>
            <NavGroup
              title={t('nav.modloader')}
              version={activeData.version}
              className="nav-group-modloader"
            >
              {pageVisible('activity') && <Nav
                icon="activity"
                label={t('nav.activity')}
                active={!activeMod && page === 'activity'}
                onClick={() => navigate('activity')}
              />}
              {pageVisible('news') && <Nav
                icon="news"
                label={t('nav.news')}
                badge={unread.length || undefined}
                active={!activeMod && page === 'news'}
                onClick={() => navigate('news')}
              />}
              {pageVisible('compatibility') && <Nav
                icon="compatibility"
                label={t('nav.compatibility')}
                status={compatibilityStatus}
                statusLabel={compatibilityStatus === 'restart-required'
                  ? t('compatibility.status.restartRequired')
                  : undefined}
                active={!activeMod && page === 'compatibility'}
                onClick={() => openCompatibility('mod-detection')}
              />}
              {pageVisible('settings') && <Nav
                icon="settings"
                label={t('nav.settings')}
                active={!activeMod && (page === 'settings' || page === 'themes')}
                onClick={() => navigate('settings')}
              />}
              {pageVisible('server-management') && <Nav
                icon="server"
                label={t('nav.serverManagement')}
                active={!activeMod && page === 'server-management'}
                onClick={() => navigate('server-management')}
              />}
              {pageVisible('wiki') && (
                <Nav
                  icon="wiki"
                  label={t('nav.wiki')}
                  active={!activeMod && page === 'wiki'}
                  onClick={() => navigate('wiki')}
                />
              )}
            </NavGroup>
            <NavGroup title={t('nav.modsManagement')}>
              {pageVisible('discover') && <Nav
                icon="discover"
                label={t('nav.discover')}
                active={!activeMod && page === 'discover'}
                onClick={() => navigate('discover')}
              />}
              {pageVisible('installed') && <Nav
                icon="installed"
                label={t('nav.installed')}
                badge={displayedMods.length || undefined}
                active={!activeMod && page === 'installed'}
                onClick={() => navigate('installed')}
              />}
              {pageVisible('updates') && <Nav
                icon="updates"
                label={t('nav.updates')}
                badge={countAvailableUpdates({
                  release: activeData.release,
                  modUpdates: activeData.settings.modulePreferences?.updates?.mods?.latestUpdates,
                  schematicUpdates: activeData.settings.modulePreferences?.updates?.schematics?.latestUpdates,
                  modpackUpdates: activeData.settings.modulePreferences?.updates?.modpacks?.latestUpdates,
                }, activeData.updateQueue, t) || undefined}
                active={!activeMod && page === 'updates'}
                onClick={() => navigate('updates')}
              />}
              {pageVisible('recycle-bin') && <Nav
                icon="trash"
                label={t('nav.recycleBin')}
                active={!activeMod && page === 'recycle-bin'}
                onClick={() => navigate('recycle-bin')}
              />}
            </NavGroup>
            {pageVisible('installed') && <NavGroup className="nav-group-mods" title={t('nav.mods')}>
              <div className="sidebar-mods">
                {displayedMods.map((mod) => (
                  <button
                    key={mod.instanceKey ?? mod.id}
                    className={`nav-item ${activeMod?.instanceKey === mod.instanceKey ? 'active' : ''}`}
                    onClick={() => {
                      setInstalledTab('mods')
                      setSelectedMod(mod.instanceKey ?? mod.id)
                    }}
                  >
                    <ModIcon mod={mod} variant="nav" />
                    <span>{mod.name}{mod.packId ? ` · ${mod.packId}` : ''}</span>
                  </button>
                ))}
              </div>
            </NavGroup>}
          </aside>
          <section className="content">
            {page === 'discover' && !activeMod && SHOW_SHROUDEDIT_COMING_SOON && (
              <FeatureBanner
                variant="promo"
                brand="SHROUDEDIT"
                title={t('discover.teaser.title')}
                titleId="shroudedit-teaser-title"
                description={t('discover.teaser.description')}
                media={<img src={shroudEditHammer} alt="" />}
                badge={t('discover.teaser.badge')}
              >
                <p className="feature-banner-contact">
                  {t('discover.teaser.contact')}
                </p>
                <div className="feature-banner-actions">
                  <button
                    className="button ghost"
                    type="button"
                    onClick={() =>
                      postRequest('open-url', {
                        url: `mailto:${SHROUDEDIT_SUPPORT_EMAIL}`,
                      })
                    }
                  >
                    {SHROUDEDIT_SUPPORT_EMAIL}
                  </button>
                </div>
              </FeatureBanner>
            )}
            {showVanillaBanner && (
              <FeatureBanner
                variant="warning"
                brand="ShroudForge"
                title={t(vanillaSessionActive ? 'vanilla.banner.title' : 'vanilla.banner.pendingTitle')}
                titleId="vanilla-mode-banner-title"
                description={t(!vanillaSessionActive
                  ? 'vanilla.banner.pending'
                  : vanillaRequested || remoteTarget !== localTarget
                    ? 'vanilla.banner.select'
                    : 'vanilla.banner.restart', {
                  mode: t('vanilla.enable'),
                  target: t(localTarget === 'server'
                    ? 'settings.modules.serverTargetVisibility.serverTarget'
                    : 'settings.modules.serverTargetVisibility.clientTarget'),
                })}
                media={<Icon name="warning" />}
                badge={t('vanilla.button')}
                role="status"
              />
            )}
            {showProfileDiscovery && (
              <FeatureBanner
                variant={profileBetaActive ? 'warning' : 'info'}
                brand="ShroudForge"
                title={t(profileWaitingForWorld
                  ? 'runtime.profileDiscovery.waitingWorldTitle'
                  : profileBetaActive
                    ? 'runtime.profileDiscovery.betaTitle'
                    : 'runtime.profileDiscovery.searchingTitle')}
                titleId="runtime-profile-discovery-title"
                description={profileWaitingForWorld
                  ? t('runtime.profileDiscovery.waitingWorldDescription')
                  : profileBetaActive
                    ? t('runtime.profileDiscovery.betaDescription')
                    : t('runtime.profileDiscovery.searchingDescription')}
                media={<Icon name={profileBetaActive ? 'warning' : 'refresh'} />}
                badge={t(profileWaitingForWorld
                  ? 'runtime.profileDiscovery.waitingWorldBadge'
                  : profileBetaActive
                    ? 'runtime.profileDiscovery.betaBadge'
                    : 'runtime.profileDiscovery.searchingBadge')}
                role="status"
                dismiss={bannerDismiss}
              >
                <div className="feature-banner-actions">
                  <button className="button ghost" onClick={() => openWikiArticle('game-profile-discovery')}>
                    {t('runtime.profileDiscovery.openGuide')}
                  </button>
                </div>
              </FeatureBanner>
            )}
            {showRuntimeBlocker && (
              <FeatureBanner
                variant="error"
                brand="ShroudForge"
                title={t('runtime.blocker.title')}
                titleId="runtime-blocker-title"
                description={t(runtimeProblemMessage(runtimeCheck?.code))}
                media={<Icon name="warning" />}
                badge={t('compatibility.status.error')}
                role="alert"
                dismiss={bannerDismiss}
              >
                <div className="feature-banner-actions runtime-blocker-actions">
                  <button
                    className="button ghost"
                    onClick={() => openCompatibility('engine')}
                  >
                    {t('common.details')}
                  </button>
                  {pageVisible('updates') && (
                    <button
                      className="button ghost"
                      onClick={() => {
                        navigate('updates')
                        window.setTimeout(() => postRequest('check-updates'), 2000)
                      }}
                    >
                      {activeData.release.updateAvailable && activeData.release.latestVersion
                        ? t('runtime.blocker.updateTo', {
                            version: activeData.release.latestVersion,
                          })
                        : t('runtime.blocker.checkUpdates')}
                    </button>
                  )}
                  <button
                    className="button ghost"
                    onClick={() =>
                      postRequest('open-url', {
                        url: 'https://github.com/bonsaibauer/shroudforge/issues/new?template=version_mismatch.yml',
                      })
                    }
                  >
                    {t('runtime.blocker.reportVersion')}
                  </button>
                </div>
              </FeatureBanner>
            )}
            {activeMod ? (
              <>
                {page === 'installed' && !targets?.runtimeP2p && (
                  <Segmented
                    value={installedTab}
                    onChange={(value) => changeInstalledTab(value as 'mods' | 'schematics' | 'modpacks')}
                    items={[
                      ['mods', t('installed.tab.mods')],
                      ['modpacks', t('installed.tab.modpacks')],
                      ...((settings.modulePreferences?.schematics?.enabled ?? activeData.schematicsEnabled)
                        ? ([['schematics', t('installed.tab.schematics')]] as [string, string][])
                        : []),
                    ]}
                  />
                )}
                {activeMod.nativeOnly ? <NativeModPage
                  key={activeMod.instanceKey ?? activeMod.id}
                  mod={activeMod}
                  openDllManager={() => openCompatibility('dll-manager')}
                  remoteTarget={remoteTarget}
                /> : <ModPage
                  key={activeMod.instanceKey ?? activeMod.id}
                  mod={activeMod}
                  status={activeData.configuration?.modStates?.[activeMod.instanceKey ?? activeMod.id] ?? activeData.configuration?.modStates?.[activeMod.id]}
                  dependencyStates={activeData.configuration?.modStates || {}}
                  remoteTarget={remoteTarget}
                  update={activeModUpdate || undefined}
                  updateQueued={activeModUpdateQueued}
                  onEnableRequest={rememberThemeEffectRequest}
                />}
              </>
            ) : (
              <Page
                id={page}
                discoverHomeRequest={discoverHomeRequest}
                data={activeData}
                settings={settings}
                setSettings={setSettings}
                notifyCommandResult={notifyCommandResult}
                news={news}
                wikiArticleId={selectedWikiArticle}
                wikiCategory={wikiCategory}
                selectWikiArticle={setSelectedWikiArticle}
                openWikiArticle={openWikiArticle}
                openWikiHelpArticle={openWikiHelpArticle}
                openWikiCategory={openWikiCategory}
                unread={unread}
                read={read[remoteTarget]}
                markRead={markRead}
                runNoticeAction={runNoticeAction}
                openNews={() => navigate('news')}
                selectMod={setSelectedMod}
                onUpdaterCommand={onUpdaterCommand}
                openUpdates={() => navigate('updates')}
                themeTarget={remoteTarget}
                selectedTheme={selectedTheme}
                christmasEnabled={christmasEnabled}
                onChristmasChange={changeChristmas}
                onThemeChange={changeTheme}
                onThemeTargetChange={changeRemoteTarget}
                compatibilityTab={compatibilityTab}
                setCompatibilityTab={setCompatibilityTab}
                installedTab={installedTab}
                setInstalledTab={changeInstalledTab}
                serverAdminAuthenticated={serverAdminAuthenticated}
              />
            )}
          </section>
        </div>
      </PageZoomProvider>
      {(sentryConsentScope || shroudForgeModsWelcomeOpen) && (
        <SentryConsentDialog
          page={shroudForgeModsWelcomeOpen ? 'mods' : 'consent'}
          value={consentDialogValue}
          target={consentDialogTarget}
          saveTarget={shroudForgeModsWelcomeOpen ? 'local' : consentDialogScope === 'remote' ? 'server' : 'local'}
          canInstallMods={data.release.updaterAvailable === true &&
            data.settings.modulePreferences?.updates?.enabled === true}
          installedModIds={installedShroudForgeModIds}
          onSave={saveSentryConsent}
          onSaved={finishSentryConsent}
          onFinishMods={() => setShroudForgeModsWelcomeOpen(false)}
          onInstallMods={installShroudForgeMods}
        />
      )}
      {confirmServerVanilla && (
        <div className="overlay server-admin-overlay" role="presentation">
          <section className="modal server-admin-modal" role="alertdialog" aria-modal="true"
            aria-labelledby="server-vanilla-title" aria-describedby="server-vanilla-impact">
            <header>
              <div>
                <small>SHROUDFORGE · SERVER</small>
                <h2 id="server-vanilla-title">{t('vanilla.serverWarning.title')}</h2>
              </div>
              <button className="window-control window-close" type="button"
                onClick={() => setConfirmServerVanilla(false)} aria-label={t('common.close')}
                title={t('common.close')}>×</button>
            </header>
            <div className="modal-body">
              <ServerAdminVisual warning />
              <p>{t('vanilla.serverWarning.prompt')}</p>
              <p id="server-vanilla-impact">{t('vanilla.serverWarning.impact')}</p>
              <p>{t('vanilla.serverWarning.recover')}</p>
              <code className="vanilla-server-code">shroudforge/config/modloader-config.json</code>
              <p>{t('vanilla.serverWarning.setting')}</p>
              <code className="vanilla-server-code">"vanillaServer": false</code>
              <p>{t('vanilla.serverWarning.restart')}</p>
              <div className="remote-admin-actions">
                <button className="button ghost" type="button" autoFocus
                  onClick={() => setConfirmServerVanilla(false)}>{t('common.cancel')}</button>
                <button className="button" type="button" onClick={() => {
                  setConfirmServerVanilla(false)
                  postRequest('save-setting', {
                    scope: 'module', module: 'modloaderUi', key: 'vanillaServer', value: true,
                  })
                }}>{t('vanilla.serverWarning.confirm')}</button>
              </div>
            </div>
          </section>
        </div>
      )}
      {chirper && (
        <Chirper
          items={chirperItems}
          close={() => setChirper(false)}
          all={() => {
            setChirper(false)
            navigate('news')
          }}
          markRead={markRead}
          runNoticeAction={runNoticeAction}
          openWikiArticle={(articleId) => {
            setChirper(false)
            openWikiArticle(articleId)
          }}
        />
      )}
    </main>
  )
}

window.addEventListener('error', (event) =>
  post('ui-error', {
    message: `${event.message} (${event.filename}:${event.lineno}:${event.colno})`,
  }),
)

window.addEventListener('unhandledrejection', (event) =>
  post('ui-error', {
    message: `Unhandled promise rejection: ${String(event.reason)}`,
  }),
)

createRoot(document.getElementById('root')!).render(
  <I18nProvider>
    <UiErrorBoundary>
      {isDesktop ? <Desktop>{targets => <App key={`${targets.entries[targets.index].id}:${targets.session}`} targets={targets} />}</Desktop> : <App />}
    </UiErrorBoundary>
  </I18nProvider>,
)

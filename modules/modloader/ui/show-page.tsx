import type { Settings } from '../../loader-config/ui/loader-settings'
import type { ReactNode } from 'react'
import { PageId, Snapshot } from './ui-snapshot'
import type {
  NewsItem,
  NoticeAction,
} from '../../notifications/ui/notification-types'
import type { CommandResult } from '../../notifications/ui/notification-types'
import { NewsPage } from '../../notifications/ui/show-news'
import { Updates } from '../../updater/ui/show-updates'
import { UpdatePreferences } from '../../updater/ui/edit-update-preferences'
import { Discover } from '../../updater/ui/show-mod-catalog'
import { Installed } from './show-installed-mods'
import { SettingsPage } from '../../loader-config/ui/show-loader-settings'
import { ActivityPage } from '../../logging/ui/show-activity'
import { Compatibility } from './show-compatibility'
import type { CompatibilityTab } from './show-compatibility'
import { RecycleBin } from '../../updater/ui/show-recycle-bin'
import type { ModUpdate, UpdaterCommand } from '../../updater/ui/update-types'
import { WikiPage } from '../../wiki/ui/show-wiki'
import { ServerManagement } from './show-server-management'
import { ThemesSettings } from './themes/show-themes'
import type { ThemeId, ThemeTarget } from './themes/theme-types'
import { SaveTools } from '../../save-editor/ui/show-save-tools'
import { PlayPage } from './show-play'

export function Page({
  id,
  launchControls,
  discoverHomeRequest,
  discoverNotice,
  toolsNavigation,
  profilePicker,
  data,
  settings,
  setSettings,
  notifyCommandResult,
  news,
  wikiArticleId,
  wikiCategory,
  selectWikiArticle,
  openWikiArticle,
  openWikiHelpArticle,
  openWikiCategory,
  unread,
  read,
  markRead,
  runNoticeAction,
  openNews,
  selectMod,
  onUpdaterCommand,
  openUpdates,
  openInstalled,
  openDiscover,
  playOptions,
  updatesVisible,
  compatibilityTab,
  setCompatibilityTab,
  installedTab,
  setInstalledTab,
  serverAdminAuthenticated,
  themeTarget,
  selectedTheme,
  christmasEnabled,
  onChristmasChange,
  onThemeChange,
  onThemeTargetChange,
}: {
  id: PageId
  launchControls: ReactNode
  discoverHomeRequest: number
  discoverNotice?: ReactNode
  toolsNavigation?: ReactNode
  profilePicker?: ReactNode
  data: Snapshot
  settings: Settings
  setSettings(v: Settings): void
  notifyCommandResult(result: CommandResult): void
  news: NewsItem[]
  wikiArticleId: string | null
  wikiCategory: string
  selectWikiArticle(articleId: string | null): void
  openWikiArticle(articleId: string): void
  openWikiHelpArticle?(articleId: string): void
  openWikiCategory(category: string): void
  unread: NewsItem[]
  read: string[]
  markRead(ids: string[], isRead?: boolean): void
  runNoticeAction(action: NoticeAction): void
  openNews(): void
  selectMod(id: string): void
  onUpdaterCommand: UpdaterCommand
  openUpdates(): void
  openInstalled?: () => void
  openDiscover?: (projectId?: string) => void
  playOptions: ReactNode
  updatesVisible: boolean
  compatibilityTab: CompatibilityTab
  setCompatibilityTab(tab: CompatibilityTab): void
  installedTab: 'mods' | 'schematics' | 'modpacks'
  setInstalledTab(tab: 'mods' | 'schematics' | 'modpacks'): void
  serverAdminAuthenticated: boolean
  themeTarget: ThemeTarget
  selectedTheme: ThemeId
  christmasEnabled: boolean
  onChristmasChange(enabled: boolean): void
  onThemeChange(theme: ThemeId): void
  onThemeTargetChange(target: ThemeTarget): void
}) {
  const wikiPreferences = settings.modulePreferences?.wiki ?? data.settings.modulePreferences?.wiki
  const wikiModuleSettings = data.uiVanilla ? { ...wikiPreferences, enabled: false } : wikiPreferences
  if (id === 'editor' || id === 'saves') return <SaveTools page={id} snapshot={data} />
  if (id === 'play')
    return <PlayPage catalog={data.catalog} profilePicker={profilePicker} playOptions={playOptions} launchControls={launchControls}
      catalogEnabled={data.release.updaterAvailable === true && data.settings.modulePreferences?.updates?.enabled === true}
      onUpdaterCommand={onUpdaterCommand}
      openInstalled={openInstalled} openDiscover={openDiscover} openUpdates={updatesVisible ? openUpdates : undefined} />
  if (id === 'activity')
    return <ActivityPage activity={data.activity} mods={data.mods} navigation={toolsNavigation} />
  if (id === 'news')
    return (
      <NewsPage
        items={news}
        unread={unread}
        read={read}
        markRead={markRead}
        runNoticeAction={runNoticeAction}
        openWikiArticle={openWikiArticle}
      />
    )
  if (id === 'discover')
    return (
      <Discover
        notice={discoverNotice}
        fileServer={data.release.fileServer}
        homeRequest={discoverHomeRequest}
        catalog={data.catalog}
        updaterAvailable={data.release.updaterAvailable === true}
        enabled={data.settings.modulePreferences?.updates?.enabled === true}
        installedMods={data.mods.map(({ id, version }) => ({ id, version }))}
        installedPacks={data.modpacks}
        queue={data.updateQueue}
        modUpdates={(data.settings.modulePreferences?.updates?.mods?.latestUpdates || []) as ModUpdate[]}
        schematicUpdates={data.settings.modulePreferences?.updates?.schematics?.latestUpdates || []}
        modpackUpdates={data.settings.modulePreferences?.updates?.modpacks?.latestUpdates || []}
        gameVersion={data.gameVersion}
        onCommand={onUpdaterCommand}
      />
    )
  if (id === 'installed')
    return (
      <Installed
        mods={data.mods}
        modpacks={data.modpacks}
        removable={data.mode !== 'SERVER'}
        schematics={data.schematics}
        schematicConversionMode={settings.modulePreferences?.schematics?.conversionMode ?? 'automatic'}
        schematicsEnabled={settings.modulePreferences?.schematics?.enabled ?? data.schematicsEnabled}
        select={selectMod}
        tab={installedTab}
        setTab={setInstalledTab}
      />
    )
  if (id === 'updates')
    return (
      <Updates
        data={{
          mode: data.mode,
          release: data.release,
          installationRootSelected: true,
          enabled: data.settings.modulePreferences?.updates?.enabled === true,
          updateQueue: data.updateQueue,
          backupManagement: data.backupManagement,
          modUpdates:
            data.settings.modulePreferences?.updates?.mods?.latestUpdates,
          modCheckResult:
            data.settings.modulePreferences?.updates?.mods?.lastCheckResult,
          schematicUpdates: data.settings.modulePreferences?.updates?.schematics?.latestUpdates,
          schematicCheckResult: data.settings.modulePreferences?.updates?.schematics?.lastCheckResult,
          modpackUpdates: data.settings.modulePreferences?.updates?.modpacks?.latestUpdates,
          modpackCheckResult: data.settings.modulePreferences?.updates?.modpacks?.lastCheckResult,
        }}
        onCommand={onUpdaterCommand}
        serverTarget={data.installationTarget === 'server' || data.mode === 'SERVER'}
        maintenanceWindow={data.serverServiceSupported === true && Boolean(settings.modulePreferences?.updates?.automatic?.serverWindow)}
        preferences={data.release.fileServer && <UpdatePreferences
          fileServer
          system={settings.modulePreferences?.updates?.system || {}}
          automatic={settings.modulePreferences?.updates?.automatic || {}}
          enabled={settings.modulePreferences?.updates?.enabled === true}
          updaterAvailable={data.release.updaterAvailable === true}
          onCommand={onUpdaterCommand}
          changeEnabled={value => onUpdaterCommand('save-setting', { scope: 'module', module: 'updates', key: 'enabled', value })}
          changeSystem={(key, value) => onUpdaterCommand('save-setting', { scope: 'module', module: 'updates.system', key, value })}
          changeAutomatic={(key, value) => onUpdaterCommand('save-setting', { scope: 'module', module: 'updates.automatic', key, value })}
        />}
      />
    )
  if (id === 'recycle-bin') {
    const recycleBin = settings.modulePreferences?.updates?.recycleBin
    return (
      <RecycleBin
        navigation={toolsNavigation}
        retentionDays={recycleBin?.retentionDays ?? 30}
        automaticCleanup={recycleBin?.automaticCleanup !== false}
        updaterAvailable={data.release.updaterAvailable === true}
        enabled={data.settings.modulePreferences?.updates?.enabled === true}
      />
    )
  }
  if (id === 'compatibility')
    return (
      <Compatibility
        data={data}
        wikiModuleSettings={wikiModuleSettings}
        openWikiHelpArticle={openWikiHelpArticle}
        openWikiCategory={openWikiCategory}
        news={news}
        openNews={openNews}
        selectMod={selectMod}
        tab={compatibilityTab}
        setTab={setCompatibilityTab}
        openLog={() =>
          runNoticeAction({
            id: 'open-debug-console',
            kind: 'open-debug-console',
          })
        }
      />
    )
  if (id === 'wiki')
    return (
      <WikiPage
        selectedArticleId={wikiArticleId}
        category={wikiCategory}
        onSelectArticle={selectWikiArticle}
        onOpenCategory={openWikiCategory}
        moduleSettings={wikiModuleSettings}
        notifyCommandResult={notifyCommandResult}
      />
    )
  if (id === 'server-management')
    return (
      <ServerManagement
        data={data}
        launchControls={launchControls}
        gameRunning={data.gameRunning}
        installationDetected={data.release.installationDetected}
        currentVersion={data.release.currentVersion}
        serviceSettings={data.serverServiceSupported ? settings.modulePreferences?.updates?.automatic || {} : undefined}
        openUpdates={openUpdates}
        onCommand={onUpdaterCommand}
        serverRights={data.serverRights}
        authenticated={serverAdminAuthenticated}
      />
    )
  return (
    <SettingsPage key={id} data={data} settings={settings} setSettings={setSettings} openWikiHelpArticle={openWikiHelpArticle}
      openWikiCategory={openWikiCategory} notifyCommandResult={notifyCommandResult}
      serverAdminAuthenticated={serverAdminAuthenticated}
      initialTab={id === 'themes' ? 'themes' : 'general'}
      themes={
        <ThemesSettings
          target={themeTarget}
          selected={selectedTheme}
          christmasEnabled={christmasEnabled}
          onChristmasChange={onChristmasChange}
          onTargetChange={onThemeTargetChange}
          onThemeChange={onThemeChange}
        />
      }
    />
  )
}

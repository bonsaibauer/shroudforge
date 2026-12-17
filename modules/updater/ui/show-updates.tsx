import { useI18n } from '../../ui-resources/i18n'
import { useState, type ReactNode } from 'react'
import { Icon } from '../../ui-resources/show-icon'
import { PageHeader } from '../../ui-resources/show-page-header'
import { Segmented } from '../../ui-resources/choose-segment'
import { UpdateQueuePanel, type AvailableUpdate } from './show-update-queue'
import type {
  ModUpdateCheckResult,
  UpdaterCommand,
  UpdaterViewData,
} from './update-types'
import { UpdaterAvailability } from './show-updater-availability'
import { useSystemInstallationActions } from './show-system-installation-actions'

export function Updates({
  data,
  onCommand,
  preferences,
  maintenanceWindow,
  serverTarget,
  desktop = false,
}: {
  data: UpdaterViewData
  onCommand: UpdaterCommand
  preferences?: ReactNode
  maintenanceWindow?: boolean
  serverTarget?: boolean
  desktop?: boolean
}) {
  const { t } = useI18n()
  const [tab, setTab] = useState('all')
  const queue = data.updateQueue || { items: [] }
  const fileServer = data.release.fileServer === true
  const showDesktopMigration = !fileServer && !desktop && /^v?1\.[0-8]\./.test(data.release.currentVersion)
  const modUpdates = data.modUpdates || []
  const checking =
    ['all', 'mods', 'schematics', 'modpacks'].includes(tab)
      ? data.modCheckRunning === true
      : data.release.state === 'checking'
  const checkCommand = fileServer ? 'check-updates' : {
    all: 'check-all-updates',
    mods: 'check-mod-updates',
    schematics: 'check-schematic-updates',
    modpacks: 'check-modpack-updates',
  }[tab] || 'check-updates'
  const updaterAvailable = data.release.updaterAvailable === true
  const enabled = data.enabled === true
  const actionsEnabled = updaterAvailable && enabled
  const installerQueuePending = queue.items.some(
    (item) =>
      item.kind === 'installer' &&
      !['complete', 'cancelled', 'error'].includes(item.state),
  )
  const queueActionsEnabled = updaterAvailable && (enabled || installerQueuePending)
  const available: AvailableUpdate[] = []
  if (data.release.updateAvailable && !data.release.repairRequired && data.release.latestVersion) available.push({
    item: { id: `system:${data.release.latestVersion}`, kind: 'system', title: 'ShroudForge',
      version: `${data.release.currentVersion} → ${data.release.latestVersion}`,
      prerelease: data.release.prerelease, selected: false, state: 'available' },
    command: 'queue-system-update',
  })
  for (const update of modUpdates) available.push({
    item: { id: `mod-update:${update.projectId}:${update.modId}`, kind: 'mod', title: update.name || update.modId,
      version: `${update.currentVersion || ''} → ${update.latestVersion || update.latestVersionId}`, selected: false, state: 'available', payload: { versionId: update.latestVersionId } },
    command: 'update-mod', payload: { modId: update.modId, title: update.name || update.modId, versionId: update.latestVersionId },
  })
  for (const update of data.schematicUpdates || []) available.push({
    item: { id: `schematic-update:${update.projectId}`, kind: 'schematic', title: update.name,
      version: `${update.currentVersionId} → ${update.latestVersion || update.latestVersionId}`, selected: false, state: 'available', payload: { versionId: update.latestVersionId } },
    command: 'update-schematic', payload: { projectId: update.projectId, versionId: update.latestVersionId, title: update.name },
    blocked: update.modified ? t('updates.schematics.modified') : undefined,
  })
  for (const update of data.modpackUpdates || []) available.push({
    item: { id: `modpack-update:${update.projectId}`, kind: 'modpack', title: update.name,
      version: `${update.currentVersion} → ${update.latestVersion}`, selected: false, state: 'available', payload: { versionId: update.latestVersionId } },
    command: 'update-modpack', payload: { projectId: update.projectId, versionId: update.latestVersionId, title: update.name },
    blocked: update.canUpdate ? undefined : update.conflicts.join(' ') || t('updater.failed'),
  })
  const installationActions = useSystemInstallationActions({
    selectedRoot: data.installationRoot || '',
    rootSelected: data.installationRootSelected !== false,
    updaterAvailable,
    installationDetected: data.release.installationDetected === true,
    legacyMigrationRequired: data.release.legacyMigrationRequired === true,
    latestVersion: data.release.latestVersion,
    backupManagement: data.backupManagement,
    queue,
    onCommand,
  })
  return (
    <>
      <PageHeader
        eyebrow={t('nav.modsManagement')}
        title={t('updates.title')}
        subtitle={t('updates.subtitle')}
        actions={
          <>
            {!fileServer && installationActions.repairAction}
            {showDesktopMigration && installationActions.desktopMigrationAction}
            <button
              className="button"
              onClick={() => onCommand(checkCommand)}
              disabled={!actionsEnabled || checking}
            >
              <Icon name="refresh" />
              {checking ? t('updates.checking') : t('updates.check')}
            </button>
            {!fileServer && installationActions.uninstallAction}
          </>
        }
      />
      {!fileServer && installationActions.options}
      {preferences && <details>
        <summary>{t('settings.title')}</summary>
        {preferences}
      </details>}
      <UpdaterAvailability
        updaterAvailable={updaterAvailable}
        enabled={enabled}
        onCommand={onCommand}
      />
      <Segmented
        value={tab}
        onChange={setTab}
        items={[
          ['all', t('common.all')],
          ['system', t('updates.system')],
          ['mods', t('updates.mods')],
          ...(!fileServer ? [
            ['schematics', t('updates.schematics')],
            ['modpacks', t('updates.modpacks')],
          ] as [string, string][] : []),
          ['history', t('updates.history')],
        ]}
      />
      <UpdateQueuePanel
        queue={queue} available={available} tab={tab} release={data.release}
        disabled={!queueActionsEnabled} cancelDisabled={!updaterAvailable} onCommand={onCommand}
        maintenanceWindow={maintenanceWindow} fileServer={fileServer} serverTarget={serverTarget ?? data.mode === 'SERVER'}
      />
      {tab !== 'history' && <>
        <UpdateCheckStatus checks={[
          { tab: 'mods', label: t('updates.mods'), result: data.modCheckResult },
          { tab: 'schematics', label: t('updates.schematics'), result: data.schematicCheckResult },
          { tab: 'modpacks', label: t('updates.modpacks'), result: data.modpackCheckResult },
        ].filter((check) => tab === 'all' || tab === 'system' || tab === check.tab)} />
      </>}
    </>
  )
}

function UpdateCheckStatus({ checks }: {
  checks: Array<{ label: string; result?: ModUpdateCheckResult | null }>
}) {
  const { t, locale } = useI18n()
  const completed = checks.filter((check): check is { label: string; result: ModUpdateCheckResult & { checkedAt: number } } =>
    Boolean(check.result?.checkedAt))
  const errors = [...new Set(checks.flatMap((check) => check.result?.errors || []))]
  return (
    <>
      {completed.length > 0 && (
        <p className="hint settings-module-hint">
          {t('updates.lastChecked', {
            summary: completed.map(({ label, result }) => `${label}: ${result.checked}`).join(' · '),
            failed: completed.reduce((sum, check) => sum + check.result.failed, 0),
            time: new Date(Math.max(...completed.map((check) => check.result.checkedAt)) * 1000).toLocaleString(locale),
          })}
        </p>
      )}
      {errors.map((error) => (
        <div className="notice warning" role="status" key={error}>
          <span className="notice-icon"><Icon name="warning" /></span>
          <div><p>{error}</p></div>
        </div>
      ))}
    </>
  )
}

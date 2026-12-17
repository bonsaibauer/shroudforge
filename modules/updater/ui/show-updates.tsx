import { useI18n } from '../../ui-resources/i18n'
import { useState } from 'react'
import { Icon } from '../../ui-resources/show-icon'
import { PageHeader } from '../../ui-resources/show-page-header'
import { Segmented } from '../../ui-resources/choose-segment'
import { UpdateQueuePanel } from './show-update-queue'
import { availableDesktopUpdate, listAvailableUpdates, preferredDesktopInstaller } from './list-available-updates'
import type {
  ModUpdateCheckResult,
  UpdaterCommand,
  UpdaterViewData,
} from './update-types'
import { DesktopInstallerOptions } from './choose-desktop-installer'
import { UpdaterAvailability } from './show-updater-availability'
import { useSystemInstallationActions } from './show-system-installation-actions'

export function Updates({
  data,
  onCommand,
}: {
  data: UpdaterViewData
  onCommand: UpdaterCommand
}) {
  const { t } = useI18n()
  const [tab, setTab] = useState('all')
  const [installerName, setInstallerName] = useState('')
  const [downloadOnly, setDownloadOnly] = useState(false)
  const installers = data.release.desktopInstallers || []
  const installer = installers.find((option) => option.name === installerName)
    || preferredDesktopInstaller(data.release)
  const queue = data.updateQueue || { items: [] }
  const checking =
    ['all', 'mods', 'schematics', 'modpacks'].includes(tab)
      ? data.modCheckRunning === true
      : data.release.state === 'checking'
  const checkCommand = {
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
  const available = listAvailableUpdates(data, t)
  const desktopUpdate = availableDesktopUpdate(data.release, installer, downloadOnly)
  if (desktopUpdate && installer) {
    available.push({
      ...desktopUpdate,
      options: <DesktopInstallerOptions installers={installers} installer={installer}
        downloadOnly={downloadOnly} disabled={!actionsEnabled}
        onChoose={(name) => { setInstallerName(name); setDownloadOnly(false) }}
        onDownloadOnly={setDownloadOnly} />,
    })
  }
  const installationActions = useSystemInstallationActions({
    selectedRoot: data.installationRoot || '',
    rootSelected: data.installationRootSelected !== false,
    updaterAvailable,
    installationDetected: data.release.installationDetected === true,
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
            {installationActions.repairAction}
            <button
              className="button"
              onClick={() => onCommand(checkCommand)}
              disabled={!actionsEnabled || checking}
            >
              <Icon name="refresh" />
              {checking ? t('updates.checking') : t('updates.check')}
            </button>
            {installationActions.uninstallAction}
          </>
        }
      />
      {installationActions.options}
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
          ['schematics', t('updates.schematics')],
          ['modpacks', t('updates.modpacks')],
          ['history', t('updates.history')],
        ]}
      />
      <UpdateQueuePanel
        queue={queue} available={available} tab={tab} release={data.release}
        disabled={!queueActionsEnabled} cancelDisabled={!updaterAvailable} onCommand={onCommand}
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

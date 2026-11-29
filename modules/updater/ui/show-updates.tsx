import { useI18n } from '../../ui-resources/i18n'
import { useState } from 'react'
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
  commandError,
}: {
  data: UpdaterViewData
  onCommand: UpdaterCommand
  commandError?: string
}) {
  const { t } = useI18n()
  const [tab, setTab] = useState('all')
  const queue = data.updateQueue || { items: [] }
  const modUpdates = data.modUpdates || []
  const modCheckResult = data.modCheckResult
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
  const moduleUnavailable =
    !!commandError &&
    /disabled in Settings|is disabled in module settings/i.test(
      commandError,
    )
  const queueFailureMessages = [
    queue.error,
    queue.run?.error,
    ...queue.items
      .filter((item) => item.state === 'error')
      .map((item) => item.message),
  ].filter((message): message is string => Boolean(message))
  const duplicateQueueError =
    data.release.state === 'error' &&
    queueFailureMessages.some(
      (message) =>
        data.release.message === message || data.release.message?.includes(message),
    )
  const commandErrorAlreadyShown =
    !!commandError &&
    ((tab !== 'history' && queueFailureMessages.includes(commandError)) ||
      (tab !== 'mods' &&
        tab !== 'history' &&
        data.release.state === 'error' &&
        data.release.message === commandError))
  const available: AvailableUpdate[] = []
  if (data.release.updateAvailable && data.release.latestVersion) available.push({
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
      {commandError && !commandErrorAlreadyShown && (
        <p
          className={moduleUnavailable ? 'notice warning' : 'notice error'}
          role={moduleUnavailable ? 'status' : 'alert'}
        >
          {moduleUnavailable ? t('settings.moduleUnavailable') : commandError}
        </p>
      )}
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
        {!duplicateQueueError && data.release.state === 'error' && data.release.message &&
          <p className="notice error" role="alert">{data.release.message}</p>}
        {(tab === 'all' || tab === 'mods') && <ModCheckStatus checkResult={modCheckResult} />}
        {(tab === 'all' || tab === 'schematics') && <ContentUpdateStatus kind="schematic" checkResult={data.schematicCheckResult} />}
        {(tab === 'all' || tab === 'modpacks') && <ContentUpdateStatus kind="modpack" checkResult={data.modpackCheckResult} />}
      </>}
    </>
  )
}

function ContentUpdateStatus({
  kind,
  checkResult,
}: {
  kind: 'schematic' | 'modpack'
  checkResult?: ModUpdateCheckResult | null
}) {
  const { t } = useI18n()
  return (
    <>
      {checkResult?.checkedAt && (
        <p className="hint settings-module-hint">
          {t('updates.content.lastChecked', {
            type: t(kind === 'schematic' ? 'updates.schematics' : 'updates.modpacks'),
            checked: checkResult.checked,
            failed: checkResult.failed,
            time: new Date(checkResult.checkedAt * 1000).toLocaleString(),
          })}
        </p>
      )}
      {checkResult?.errors?.map((error, index) => (
        <p className="notice warning" key={index}>{error}</p>
      ))}
    </>
  )
}

function ModCheckStatus({
  checkResult,
}: {
  checkResult?: ModUpdateCheckResult | null
}) {
  const { t } = useI18n()
  return (
    <>
      {checkResult?.checkedAt && (
        <p className="hint settings-module-hint">
          {t('updates.mods.lastChecked', {
            checked: checkResult.checked,
            failed: checkResult.failed,
            time: new Date(checkResult.checkedAt * 1000).toLocaleString(),
          })}
        </p>
      )}
      {checkResult?.errors?.map((error, index) => (
        <p className="notice warning" key={index}>{error}</p>
      ))}
    </>
  )
}

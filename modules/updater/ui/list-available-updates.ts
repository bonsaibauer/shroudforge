import type { TranslationKey } from '../../ui-resources/i18n'
import type { AvailableUpdate } from './show-update-queue'
import type { DesktopInstaller, Release, UpdateQueue, UpdateQueueItem, UpdaterViewData } from './update-types'

type AvailableData = Pick<UpdaterViewData, 'release' | 'modUpdates' | 'schematicUpdates' | 'modpackUpdates'>

export function listAvailableUpdates(data: AvailableData, t: (key: TranslationKey) => string): AvailableUpdate[] {
  const available: AvailableUpdate[] = []
  if (data.release.updateAvailable && data.release.latestVersion) available.push({
    item: { id: `system:${data.release.latestVersion}`, kind: 'system', title: 'ShroudForge',
      version: `${data.release.currentVersion} → ${data.release.latestVersion}`,
      prerelease: data.release.prerelease, selected: false, state: 'available' },
    command: 'queue-system-update',
  })
  for (const update of data.modUpdates || []) available.push({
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
  return available
}

export function preferredDesktopInstaller(release: Release): DesktopInstaller | undefined {
  return release.desktopInstallers?.find((option) => option.recommended)
    || release.desktopInstallers?.find((option) => option.canInstall)
    || release.desktopInstallers?.[0]
}

export function availableDesktopUpdate(release: Release, installer = preferredDesktopInstaller(release), downloadOnly = false): AvailableUpdate | undefined {
  if (!installer || release.currentVersion !== '1.8.6') return
  const start = installer.canInstall && !downloadOnly
  return {
    item: {
      id: 'installer:desktop-transition:1.9.0', kind: 'installer',
      operation: start ? 'desktop-install' : 'desktop-download',
      title: 'ShroudForge Desktop', version: '1.8.6 → ' + installer.version,
      prerelease: installer.prerelease, selected: false, state: 'available',
      payload: { versionId: installer.name, desktopInstaller: installer },
    },
    command: 'queue-desktop-installer',
    payload: { id: installer.name, start },
  }
}

export function completedUpdate(item: UpdateQueueItem, completed: UpdateQueueItem[]) {
  if (item.payload?.desktopInstaller) return false
  return completed.some((previous) => previous.id === item.id && (item.kind === 'system'
    || (previous.payload?.versionId || previous.version) === (item.payload?.versionId || item.version)))
}

export function countAvailableUpdates(data: AvailableData, queue: UpdateQueue | undefined, t: (key: TranslationKey) => string) {
  const available = listAvailableUpdates(data, t)
  const desktop = availableDesktopUpdate(data.release)
  if (desktop) available.push(desktop)
  const completed = [...(queue?.history || []), ...(queue?.items || [])].filter((item) => item.state === 'complete')
  return available.filter(({ item, blocked }) => !blocked && !completedUpdate(item, completed)).length
}

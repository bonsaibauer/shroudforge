import type { TranslationKey } from '../../ui-resources/i18n'
import type { AvailableUpdate } from './show-update-queue'
import type { UpdateQueue, UpdateQueueItem, UpdaterViewData } from './update-types'

type AvailableData = Pick<UpdaterViewData, 'release' | 'modUpdates' | 'schematicUpdates' | 'modpackUpdates'>

export function listAvailableUpdates(data: AvailableData, t: (key: TranslationKey) => string): AvailableUpdate[] {
  const available: AvailableUpdate[] = []
  if (data.release.updateAvailable && !data.release.repairRequired && data.release.latestVersion) available.push({
    item: { id: `system:${data.release.latestVersion}`, kind: 'system', title: data.release.desktopOnly ? 'ShroudForge Desktop' : 'ShroudForge',
      version: `${data.release.currentVersion} → ${data.release.latestVersion}`,
      prerelease: data.release.prerelease, selected: false, state: 'available',
      payload: { downloadUrl: data.release.downloadUrl, desktopOnly: data.release.desktopOnly } },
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

export function completedUpdateFilter(queue: UpdateQueue | undefined) {
  const completed = [...(queue?.history || []), ...(queue?.items || [])].filter((item) => item.state === 'complete')
  const completedSystemIds = new Set(completed.filter((item) => item.kind === 'system').map((item) => item.id))
  const completedVersions = new Set(completed.filter((item) => item.kind !== 'system')
    .map((item) => `${item.id}:${item.payload?.versionId || item.version}`))
  return (item: UpdateQueueItem) => item.kind === 'system'
    ? completedSystemIds.has(item.id)
    : completedVersions.has(`${item.id}:${item.payload?.versionId || item.version}`)
}

export function countAvailableUpdates(data: AvailableData, queue: UpdateQueue | undefined, t: (key: TranslationKey) => string): number {
  const wasCompleted = completedUpdateFilter(queue)
  const available = listAvailableUpdates(data, t)
  return new Set(available.filter(({ item, blocked }) => !blocked && !wasCompleted(item))
    .map(({ item }) => item.id)).size
}

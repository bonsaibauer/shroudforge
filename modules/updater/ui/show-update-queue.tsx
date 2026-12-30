import { useEffect, useState } from 'react'
import { useI18n, type TranslationKey } from '../../ui-resources/i18n'
import type { Release, UpdateQueue, UpdateQueueItem, UpdaterCommand } from './update-types'
import { Card } from '../../ui-resources/show-card'
import { Icon } from '../../ui-resources/show-icon'
import { completedUpdateFilter } from './list-available-updates'
import { UpdateProgress } from './show-update-progress'
import { UpdatePackage } from './show-update-package'

export const updateStateLabels: Record<string, TranslationKey> = {
  available: 'updates.mods.available', queued: 'updates.queue.state.queued',
  downloading: 'updates.queue.state.downloading', verifying: 'updater.verifying',
  extracting: 'updater.extracting', staged: 'updater.staged',
  waitingForGame: 'updates.queue.afterExit', installing: 'updater.installing',
  awaitingDesktop: 'updater.installation.awaitingDesktop',
  restoring: 'updates.queue.state.restoring', uninstalling: 'updates.queue.state.uninstalling',
  complete: 'mod.installed', error: 'updater.failed', cancelled: 'updates.queue.state.cancelled',
}

export type AvailableUpdate = {
  item: UpdateQueueItem
  command: string
  payload?: Record<string, unknown>
  blocked?: string
}

const completedVisibilityMs = 20_000
const dismissedCompletionsKey = 'sf-updater-dismissed-completions'

const completionKey = (item: UpdateQueueItem) =>
  JSON.stringify([item.runId || '', item.id, item.finishedAt || 0])

function readDismissedCompletions(): Set<string> {
  try {
    const stored = JSON.parse(localStorage.getItem(dismissedCompletionsKey) || '[]')
    return new Set(Array.isArray(stored) ? stored.filter((key): key is string => typeof key === 'string') : [])
  } catch {
    return new Set()
  }
}

export function UpdateQueuePanel({
  queue, available, tab, release, disabled = false, cancelDisabled = false, onCommand, maintenanceWindow, fileServer, serverTarget,
}: {
  queue: UpdateQueue
  available: AvailableUpdate[]
  tab: string
  release: Release
  disabled?: boolean
  cancelDisabled?: boolean
  onCommand: UpdaterCommand
  maintenanceWindow?: boolean
  fileServer?: boolean
  serverTarget?: boolean
}) {
  const { t } = useI18n()
  const [dismissedCompletions, setDismissedCompletions] = useState(readDismissedCompletions)
  const [, refreshExpiredCompletions] = useState(0)
  useEffect(() => {
    const onStorage = (event: StorageEvent) => {
      if (event.key === dismissedCompletionsKey) setDismissedCompletions(readDismissedCompletions())
    }
    window.addEventListener('storage', onStorage)
    return () => window.removeEventListener('storage', onStorage)
  }, [])
  const running = queue.run?.state === 'running'
  const activeIds = new Set(running ? queue.run?.itemIds : [])
  const history = tab === 'history'
  const matchesTab = (item: UpdateQueueItem) => tab === 'all' || history ||
    (tab === 'system' ? ['system', 'installer', 'maintenance'].includes(item.kind) : `${item.kind}s` === tab)
  const candidates = new Map(available.map((entry) => [entry.item.id, entry]))
  const now = Date.now()
  const recentlyCompleted = (item: UpdateQueueItem) => item.state === 'complete' &&
    Boolean(item.finishedAt) && item.finishedAt! * 1000 + completedVisibilityMs > now &&
    !dismissedCompletions.has(completionKey(item))
  const currentItems = queue.items.filter((item) => {
    if (item.state === 'complete') return recentlyCompleted(item)
    const latest = candidates.get(item.id)?.item.payload?.versionId
    return !latest || !['error', 'cancelled'].includes(item.state) || latest === item.payload?.versionId
  })
  const queuedIds = new Set(currentItems.map((item) => item.id))
  const wasCompleted = completedUpdateFilter(queue)
  const items = (history
    ? (queue.history || queue.items.filter((item) => item.finishedAt))
    : [...currentItems, ...available.filter(({ item }) => !queuedIds.has(item.id) && !wasCompleted(item)).map(({ item }) => item)])
    .filter(matchesTab)
    .sort((a, b) => history
      ? (b.finishedAt || 0) - (a.finishedAt || 0)
      : Number(b.selected || (activeIds.has(b.id) && !b.finishedAt)) - Number(a.selected || (activeIds.has(a.id) && !a.finishedAt)))
  const visibleCompleted = history ? [] : items.filter((item) => item.state === 'complete')
  const nextExpiry = Math.min(...visibleCompleted.map((item) => item.finishedAt! * 1000 + completedVisibilityMs))
  useEffect(() => {
    if (!Number.isFinite(nextExpiry)) return
    const timer = window.setTimeout(() => refreshExpiredCompletions((value) => value + 1),
      Math.max(0, nextExpiry - Date.now()) + 1)
    return () => window.clearTimeout(timer)
  }, [nextExpiry])
  const clearCompleted = () => {
    const next = new Set(dismissedCompletions)
    for (const item of visibleCompleted) next.add(completionKey(item))
    const bounded = new Set([...next].slice(-200))
    setDismissedCompletions(bounded)
    try { localStorage.setItem(dismissedCompletionsKey, JSON.stringify([...bounded])) }
    catch { /* The current view still hides completed items when storage is unavailable. */ }
  }
  const hasCompleted = queue.items.some((item) => item.state === 'complete') ||
    queue.history?.some((item) => item.state === 'complete')
  const emptyMessage: TranslationKey = history ? 'updates.history.empty.text'
    : release.state === 'checking' ? 'updates.checking'
    : hasCompleted ? 'updates.queue.nonePending'
    : release.state === 'idle' ? 'updates.none.notChecked' : 'updates.content.empty.text'
  const uninstallPending = queue.items.some((item) => item.kind === 'installer' && item.operation === 'uninstall' && !['complete', 'error', 'cancelled'].includes(item.state))
  const selectable = items.filter((item) => !history && !activeIds.has(item.id) && !item.required &&
    !['complete', 'awaitingDesktop'].includes(item.state) && !candidates.get(item.id)?.blocked &&
    (!uninstallPending || item.operation === 'uninstall'))
  const selected = items.filter((item) => item.selected && !activeIds.has(item.id) &&
    !['complete', 'awaitingDesktop'].includes(item.state) && !candidates.get(item.id)?.blocked &&
    (item.required || selectable.includes(item))).map((item) => item.id)
  const allSelected = selectable.length > 0 && selectable.every((item) => item.selected)
  const approve = maintenanceWindow && !queue.items.some(item => item.kind === 'installer' && selected.includes(item.id))
  const installLabel = fileServer ? 'connection.preview' : approve ? 'updates.queue.approve' : 'common.install'
  const select = (selection: UpdateQueueItem[], value: boolean) => {
    const existing = selection.filter((item) => queuedIds.has(item.id))
    if (existing.length) onCommand('select-update-queue-items', { ids: existing.map((item) => item.id), selected: value })
    if (value) for (const item of selection.filter((item) => !queuedIds.has(item.id))) {
      const candidate = candidates.get(item.id)
      if (candidate) onCommand(candidate.command, candidate.payload)
    }
  }

  return (
    <Card title={t(history ? 'updates.history' : 'updates.queue.title')}>
      <div className="update-queue-summary">
        {!history && <div className="update-queue-summary-actions">
          {selectable.length > 0 && <button className="button ghost" disabled={disabled}
            onClick={() => select(selectable, !allSelected)}>
            {t(allSelected ? 'updates.queue.selectNone' : 'updates.queue.selectAll')}
          </button>}
          <button className="button ghost" disabled={visibleCompleted.length === 0} onClick={clearCompleted}>
            {t('updates.queue.clearCompleted')}
          </button>
        </div>}
        <span>{t('updates.queue.count', { count: items.length })}</span>
      </div>
      {items.length === 0 ? <p className="hint">{t(emptyMessage)}</p> : (
        <div className="update-queue-list">
          {items.map((item, index) => {
            const candidate = history ? undefined : candidates.get(item.id)
            const waiting = item.state === 'waitingForGame'
            const failed = item.state === 'error' || Boolean(candidate?.blocked)
            const failureMessage = candidate?.blocked || item.message
            const completed = item.state === 'complete'
            const active = activeIds.has(item.id) && !['complete', 'error', 'cancelled', 'awaitingDesktop'].includes(item.state)
            const progress = item.progress || (active && queue.run?.activeItemId === item.id && ['system', 'installer'].includes(item.kind) ? release : undefined)
            const uninstallTitle = item.payload?.purgeData
              ? item.payload?.removeMods ? 'updater.uninstall.queuePurgeModsTitle' : 'updater.uninstall.queuePurgeTitle'
              : item.payload?.removeMods ? item.payload?.resetUserSettings ? 'updater.uninstall.queueAllTitle' : 'updater.uninstall.queueModsTitle'
              : item.payload?.resetUserSettings ? 'updater.uninstall.queueSettingsTitle' : 'updater.uninstall.queueTitle'
            const title = item.payload?.desktopOnly || item.operation === 'desktop-install' ? 'ShroudForge Desktop'
              : item.kind === 'system' ? 'ShroudForge' : item.kind === 'installer'
              ? t(item.operation === 'uninstall' ? uninstallTitle : item.operation === 'migrate-legacy'
                ? 'updater.installation.migrateTitle' : item.payload?.repairRequired
                  ? 'updater.installation.repair' : 'connection.installShroudForge') : item.title
            const version = candidate && (!item.payload?.versionId || candidate.item.payload?.versionId === item.payload.versionId)
              ? candidate.item.version || item.version : item.version
            const previousVersion = item.payload?.installedVersion && item.payload.installedBuild != null
              && (item.payload.installedVersion !== item.payload.baseVersion || item.payload.installedBuild !== item.payload.build)
              ? `${item.payload.installedVersion} · ${item.payload.installedBuild} → ` : ''
            return <div className="update-queue-row" key={`${item.id}:${item.runId || index}:${item.finishedAt || 0}`}>
              <div className="update-queue-item">
                {!history && <input type="checkbox" aria-label={title} checked={item.selected || active}
                  disabled={disabled || !selectable.includes(item)}
                  onChange={(event) => select([item], event.target.checked)} />}
                <span>
                  <span className="update-queue-heading">
                    <strong title={title}>{title}{item.prerelease && <em className="release-channel-chip">{t('updates.prerelease.badge')}</em>}</strong>
                    {version && <small className="update-queue-version">{previousVersion}{version}</small>}
                    {(['mod', 'modpack', 'blueprint'].includes(item.kind) || (item.kind === 'maintenance' && item.required)) && <span className="compatibility-status">
                      {t(item.kind === 'maintenance' ? 'updates.queue.migration' : item.kind === 'mod' ? 'discover.type.mod' : item.kind === 'modpack' ? 'discover.type.modpack' : 'discover.type.blueprint')}
                    </span>}
                    <span className={`compatibility-status ${waiting ? 'restart-required' : failed ? 'error' : completed ? 'ok' : item.state === 'available' ? 'available' : 'waiting'}`} role="status">
                      <Icon name={waiting ? 'refresh' : failed ? 'warning' : completed ? 'check' : active ? 'download' : 'updates'} />
                      {t(failed ? 'updater.failed' : completed && ['installer', 'maintenance'].includes(item.kind) && item.operation !== 'install-latest'
                        ? 'updates.queue.state.complete' : waiting && serverTarget
                        ? 'updater.step.waitingForServer' : waiting && item.operation === 'uninstall'
                        ? 'updater.step.waitingForGame' : updateStateLabels[item.state] || 'updates.queue.state.queued')}
                    </span>
                  </span>
                  <UpdatePackage downloadUrl={item.payload?.downloadUrl || candidate?.item.payload?.downloadUrl} />
                  {failed && failureMessage && <small>{failureMessage.startsWith('discover.status.alreadyInstalled.')
                    ? t(failureMessage as TranslationKey) : failureMessage}</small>}
                  {item.operation === 'uninstall' && item.payload?.restoreGamefiles && <small>{t('updater.uninstall.queueRestoreLabel')}</small>}
                  {history && item.finishedAt && <small>{new Date(item.finishedAt * 1000).toLocaleString()}</small>}
                </span>
              </div>
              {!history && item.state !== 'awaitingDesktop' && !activeIds.has(item.id) && queuedIds.has(item.id) && !item.required && <button className="button ghost"
                disabled={disabled} onClick={() => onCommand('remove-update-queue-item', { key: item.id })}>
                <Icon name="trash" />{t('updates.queue.remove')}
              </button>}
              {!history && active && !waiting && item.state !== 'queued' && <UpdateProgress compact release={{
                currentVersion: '', updateAvailable: false, staged: false, ...progress,
                state: completed ? 'installed' : item.state,
              }} />}
            </div>
          })}
        </div>
      )}
      {!history && <div className="inline-actions update-queue-actions">
        <div className="update-queue-action-buttons">
          <button className="button" disabled={disabled || !selected.length}
            onClick={() => onCommand('start-update-queue', { ids: selected, waitForGame: false, showWindow: false })}>
            <Icon name="download" />{t(installLabel)}
          </button>
          {running && <button className="button ghost" disabled={cancelDisabled || queue.run?.cancelRequested || (queue.run?.installing && !queue.run.cancelable)}
            onClick={() => onCommand('cancel-update')}>{t('updater.cancel')}</button>}
        </div>
        <span className="hint">{queue.serverApproval?.length ? t('updates.queue.approved') : t('updates.queue.selected', { count: selected.length })}</span>
      </div>}
    </Card>
  )
}

import { useI18n, type TranslationKey } from '../../ui-resources/i18n'
import type { Release, UpdateQueue, UpdateQueueItem, UpdaterCommand } from './update-types'
import { Card } from '../../ui-resources/show-card'
import { Icon } from '../../ui-resources/show-icon'
import { UpdateProgress } from './show-update-progress'

export const updateStateLabels: Record<string, TranslationKey> = {
  available: 'updates.mods.available', queued: 'updates.queue.state.queued',
  downloading: 'updates.queue.state.downloading', verifying: 'updater.verifying',
  extracting: 'updater.extracting', staged: 'updater.staged',
  waitingForGame: 'updates.queue.afterExit', installing: 'updater.installing',
  restoring: 'updates.queue.state.restoring', uninstalling: 'updates.queue.state.uninstalling',
  complete: 'mod.installed', error: 'updater.failed', cancelled: 'updates.queue.state.cancelled',
}

export type AvailableUpdate = {
  item: UpdateQueueItem
  command: string
  payload?: Record<string, unknown>
  blocked?: string
}

export function UpdateQueuePanel({
  queue, available, tab, release, disabled = false, cancelDisabled = false, onCommand,
}: {
  queue: UpdateQueue
  available: AvailableUpdate[]
  tab: string
  release: Release
  disabled?: boolean
  cancelDisabled?: boolean
  onCommand: UpdaterCommand
}) {
  const { t } = useI18n()
  const running = queue.run?.state === 'running'
  const activeIds = new Set(running ? queue.run?.itemIds : [])
  const history = tab === 'history'
  const matchesTab = (item: UpdateQueueItem) => tab === 'all' || history ||
    (tab === 'system' ? ['system', 'installer', 'maintenance'].includes(item.kind) : `${item.kind}s` === tab)
  const candidates = new Map(available.map((entry) => [entry.item.id, entry]))
  const currentItems = queue.items.filter((item) => {
    const latest = candidates.get(item.id)?.item.payload?.versionId
    return !latest || !['complete', 'error', 'cancelled'].includes(item.state) || latest === item.payload?.versionId
  })
  const queuedIds = new Set(currentItems.map((item) => item.id))
  const completedVersions = new Set((queue.history || []).filter((item) => item.state === 'complete').map((item) => `${item.id}:${item.payload?.versionId || item.version}`))
  const items = (history
    ? (queue.history || queue.items.filter((item) => item.finishedAt))
    : [...currentItems, ...available.filter(({ item }) => !queuedIds.has(item.id) && !completedVersions.has(`${item.id}:${item.payload?.versionId || item.version}`)).map(({ item }) => item)])
    .filter(matchesTab)
    .sort((a, b) => history
      ? (b.finishedAt || 0) - (a.finishedAt || 0)
      : Number(b.selected || (activeIds.has(b.id) && !b.finishedAt)) - Number(a.selected || (activeIds.has(a.id) && !a.finishedAt)))
  const uninstallPending = queue.items.some((item) => item.kind === 'installer' && item.operation === 'uninstall' && !['complete', 'error', 'cancelled'].includes(item.state))
  const selectable = items.filter((item) => !history && !activeIds.has(item.id) && !item.required &&
    item.state !== 'complete' && !candidates.get(item.id)?.blocked &&
    (!uninstallPending || item.operation === 'uninstall'))
  const selected = items.filter((item) => item.selected && !activeIds.has(item.id) &&
    item.state !== 'complete' && !candidates.get(item.id)?.blocked &&
    (item.required || selectable.includes(item))).map((item) => item.id)
  const allSelected = selectable.length > 0 && selectable.every((item) => item.selected)
  const select = (selection: UpdateQueueItem[], value: boolean) => {
    const existing = selection.filter((item) => queuedIds.has(item.id))
    if (existing.length) onCommand('select-update-queue-items', { ids: existing.map((item) => item.id), selected: value })
    if (value) for (const item of selection.filter((item) => !queuedIds.has(item.id))) {
      const candidate = candidates.get(item.id)
      if (candidate) onCommand(candidate.command, candidate.payload)
    }
  }

  const queueError = queue.error || (queue.run?.error && !items.some((item) => item.state === 'error') ? queue.run.error : undefined)
  return (
    <Card title={t(history ? 'updates.history' : 'updates.queue.title')}>
      {queueError && <div className="notice error" role="alert">
        <span className="notice-icon"><Icon name="warning" /></span>
        <div><p>{queueError}</p></div>
      </div>}
      <div className="update-queue-summary">
        {selectable.length > 0 && <button className="button ghost" disabled={disabled}
          onClick={() => select(selectable, !allSelected)}>
          {t(allSelected ? 'updates.queue.selectNone' : 'updates.queue.selectAll')}
        </button>}
        <span>{t('updates.queue.count', { count: items.length })}</span>
      </div>
      {items.length === 0 ? <p className="hint">{t(history ? 'updates.history.empty.text' : release.state === 'idle' ? 'updates.none.notChecked' : release.state === 'checking' ? 'updates.checking' : 'updates.content.empty.text')}</p> : (
        <div className="update-queue-list">
          {items.map((item, index) => {
            const candidate = history ? undefined : candidates.get(item.id)
            const waiting = item.state === 'waitingForGame'
            const failed = item.state === 'error' || Boolean(candidate?.blocked)
            const completed = item.state === 'complete'
            const active = activeIds.has(item.id) && !['complete', 'error', 'cancelled'].includes(item.state)
            const progress = item.progress || (active && queue.run?.activeItemId === item.id && ['system', 'installer'].includes(item.kind) ? release : undefined)
            const uninstallTitle = item.payload?.purgeData
              ? item.payload?.removeMods ? 'updater.uninstall.queuePurgeModsTitle' : 'updater.uninstall.queuePurgeTitle'
              : item.payload?.removeMods ? item.payload?.resetUserSettings ? 'updater.uninstall.queueAllTitle' : 'updater.uninstall.queueModsTitle'
              : item.payload?.resetUserSettings ? 'updater.uninstall.queueSettingsTitle' : 'updater.uninstall.queueTitle'
            const title = item.kind === 'system' ? 'ShroudForge' : item.kind === 'installer'
              ? t(item.operation === 'uninstall' ? uninstallTitle : 'updater.installation.queueTitle') : item.title
            const version = candidate && (!item.payload?.versionId || candidate.item.payload?.versionId === item.payload.versionId)
              ? candidate.item.version || item.version : item.version
            return <div className="update-queue-row" key={`${item.id}:${item.runId || index}:${item.finishedAt || 0}`}>
              <div className="update-queue-item">
                {!history && <input type="checkbox" aria-label={title} checked={item.selected || active}
                  disabled={disabled || !selectable.includes(item)}
                  onChange={(event) => select([item], event.target.checked)} />}
                <span>
                  <span className="update-queue-heading">
                    <strong title={title}>{title}{item.prerelease && <em className="release-channel-chip">{t('updates.prerelease.badge')}</em>}</strong>
                    {version && <small className="update-queue-version">{version}</small>}
                    {(['mod', 'modpack', 'schematic'].includes(item.kind) || (item.kind === 'maintenance' && item.required)) && <span className="compatibility-status">
                      {t(item.kind === 'maintenance' ? 'updates.queue.migration' : item.kind === 'mod' ? 'discover.type.mod' : item.kind === 'modpack' ? 'discover.type.modpack' : 'discover.type.schematic')}
                    </span>}
                    <span className={`compatibility-status ${waiting ? 'restart-required' : failed ? 'error' : completed ? 'ok' : 'waiting'}`} role="status">
                      <Icon name={waiting ? 'refresh' : failed ? 'warning' : completed ? 'check' : active ? 'download' : 'updates'} />
                      {t(failed ? 'updater.failed' : completed && ['installer', 'maintenance'].includes(item.kind) && item.operation !== 'install-latest'
                        ? 'updates.queue.state.complete' : waiting && item.operation === 'uninstall'
                        ? 'updater.step.waitingForGame' : updateStateLabels[item.state] || 'updates.queue.state.queued')}
                    </span>
                  </span>
                  {failed && (candidate?.blocked || item.message) && <small>{candidate?.blocked || item.message}</small>}
                  {item.operation === 'uninstall' && item.payload?.restoreGamefiles && <small>{t('updater.uninstall.queueRestoreLabel')}</small>}
                  {history && item.finishedAt && <small>{new Date(item.finishedAt * 1000).toLocaleString()}</small>}
                </span>
              </div>
              {!history && !activeIds.has(item.id) && queuedIds.has(item.id) && !item.required && <button className="button ghost"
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
            <Icon name="download" />{t('common.install')}
          </button>
          {running && <button className="button ghost" disabled={cancelDisabled || queue.run?.cancelRequested || (queue.run?.installing && !queue.run.cancelable)}
            onClick={() => onCommand('cancel-update')}>{t('updater.cancel')}</button>}
        </div>
        <span className="hint">{t('updates.queue.selected', { count: selected.length })}</span>
      </div>}
    </Card>
  )
}

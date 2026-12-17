import { useEffect, useRef } from 'react'
import { useI18n, type TranslationKey } from '../../ui-resources/i18n'
import type { CommandResult } from '../../notifications/ui/notification-types'
import type { UpdateQueue, UpdateQueueItem } from './update-types'

// Both windows observe the worker's persisted queue. No Modloader callback is
// required for completion, including installations finished while this view was closed.
export function useUpdateQueueToasts(queue: UpdateQueue | undefined, notify: (result: CommandResult) => void) {
  const { t, locale } = useI18n()
  const notifyRef = useRef(notify)
  notifyRef.current = notify
  const seen = useRef<Set<string> | null>(null)
  useEffect(() => {
    if (!queue?.run?.runId) return
    if (!seen.current) {
      try { seen.current = new Set(JSON.parse(localStorage.getItem('sf-updater-results') || '[]')) }
      catch { seen.current = new Set() }
    }
    const recorded = [...(queue.history || []), ...queue.items].filter((item) =>
      item.runId && (item.kind !== 'maintenance' || item.state === 'error') &&
      ['complete', 'error', 'cancelled', 'waitingForGame'].includes(item.state))
    const latestUserRun = queue.items.some((item) => item.kind !== 'maintenance' && item.runId === queue.run?.runId)
      ? queue.run.runId
      : [...recorded].sort((a, b) => (b.finishedAt || 0) - (a.finishedAt || 0))[0]?.runId
    const eventKey = (item: UpdateQueueItem) =>
      `${item.runId}:${item.id}:${item.state}${item.state === 'error' ? `:${item.message || ''}` : ''}`
    const events = [...new Map(recorded.filter((item) => item.runId === latestUserRun)
      .map((item) => [eventKey(item), item])).values()]
    const fresh = events.filter((item) => !seen.current!.has(eventKey(item)))
    const runErrorKey = queue.run.error ? `${queue.run.runId}:error:${queue.run.error}` : ''
    const runError = runErrorKey && !seen.current.has(runErrorKey) && !events.some((item) => item.state === 'error')
      ? queue.run.error : undefined
    const restartError = queue.run.restartError?.trim()
    const restartErrorKey = restartError ? `${queue.run.runId}:restart-error:${restartError}` : ''
    const freshRestartError = restartError && !seen.current.has(restartErrorKey) ? restartError : undefined
    if (!fresh.length && !runError && !freshRestartError) return
    if (runErrorKey) seen.current.add(runErrorKey)
    if (restartErrorKey) seen.current.add(restartErrorKey)
    for (const item of fresh) seen.current.add(eventKey(item))
    const keys = [...seen.current].slice(-200)
    seen.current = new Set(keys)
    try { localStorage.setItem('sf-updater-results', JSON.stringify(keys)) } catch { /* In-memory deduplication still applies. */ }
    const failures = fresh.filter((item) => item.state === 'error')
    const cancelled = fresh.filter((item) => item.state === 'cancelled')
    const completed = fresh.filter((item) => item.state === 'complete')
    const waiting = fresh.filter((item) => item.state === 'waitingForGame')
    const describe = (items: UpdateQueueItem[], key: TranslationKey) => {
      const installations = items.filter((item) => item.operation !== 'uninstall'
        && !(item.state === 'complete' && item.payload?.desktopInstaller))
      const titles = installations.map((item) => ['system', 'installer'].includes(item.kind) ? 'ShroudForge' : item.title)
      const parts = titles.length ? [t(key, { title: new Intl.ListFormat(locale, { style: 'long', type: 'conjunction' }).format(titles) })] : []
      for (const item of items.filter((item) => item.state === 'complete' && item.payload?.desktopInstaller)) {
        const action = item.operation === 'desktop-download' ? 'updates.desktop.downloaded' : 'updates.desktop.started'
        parts.push('ShroudForge Desktop · ' + t(action))
      }
      for (const item of items.filter((item) => item.operation === 'uninstall')) {
        const state: TranslationKey = item.state === 'complete' ? 'updates.queue.state.complete'
          : item.state === 'waitingForGame' ? 'updater.step.waitingForGame'
          : item.state === 'cancelled' ? 'updates.queue.state.cancelled' : 'updater.failed'
        parts.push(`${t('updater.uninstall.queueTitle')}: ${t(state)}.`)
      }
      return parts.join(' ')
    }
    const describeFailures = (items: UpdateQueueItem[]) => items.map((item) => {
      const title = item.operation === 'uninstall'
        ? t('updater.uninstall.queueTitle')
        : ['system', 'installer'].includes(item.kind) ? 'ShroudForge' : item.title
      const detail = item.message?.trim()
      const version = item.version?.trim()
      return detail
        ? `${title}${version ? ` ${version}` : ''}: ${detail}`
        : t('updates.toast.failed', { title })
    }).join(' ')
    for (const [items, key, level] of [
      [failures, 'updates.toast.failed', 'error'],
      [completed, 'updates.toast.completed', 'info'],
      [waiting, 'updates.toast.waiting', 'info'],
      [cancelled, 'updates.toast.cancelled', 'warn'],
    ] as const) {
      if (!items.length) continue
      notifyRef.current({ requestId: queue.run.runId, success: level !== 'error',
        level, message: level === 'error' ? describeFailures(items) : describe(items, key), ecosystem: 'SF' })
    }
    if (runError && !failures.length) notifyRef.current({ requestId: queue.run.runId,
      success: false, level: 'error', message: runError, ecosystem: 'SF' })
    if (freshRestartError) notifyRef.current({ requestId: queue.run.runId,
      success: false, level: 'error', message: freshRestartError, ecosystem: 'SF' })
  }, [queue, t, locale])
}

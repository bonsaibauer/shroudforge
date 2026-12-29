import { useEffect, useRef, useState } from 'react'
import { TranslationKey, useI18n } from '../../ui-resources/i18n'
import { EcosystemBadge } from '../../ui-resources/show-ecosystem-badge'
import { Icon } from '../../ui-resources/show-icon'
import { writeClipboardText } from '../../ui-resources/copy-to-clipboard'
import type { CommandResult } from './notification-types'

const ERROR_TOAST_DURATION_MS = 30_000
const DEFAULT_TOAST_DURATION_MS = 4_500
const COPY_FEEDBACK_DURATION_MS = 2_000

type ToastMessage = {
  id: number
  message: string
  level: CommandResult['level']
  count: number
  ecosystem?: 'EML' | 'SF'
  batchKey?: string
}

export function useCommandToasts() {
  const { t } = useI18n()
  const [messages, setMessages] = useState<ToastMessage[]>([])
  const nextId = useRef(0)
  const tRef = useRef(t)
  tRef.current = t
  const toastTimers = useRef(new Map<number, number>())
  const errorToastIds = useRef(new Map<string, number>())
  const settingsBatchTimer = useRef<number | undefined>(undefined)
  const settingsBatchCount = useRef(0)
  useEffect(() => () => {
    for (const timer of toastTimers.current.values()) window.clearTimeout(timer)
    toastTimers.current.clear()
    errorToastIds.current.clear()
    window.clearTimeout(settingsBatchTimer.current)
  }, [])
  const dismissCommandToast = (id: number) => {
    window.clearTimeout(toastTimers.current.get(id))
    toastTimers.current.delete(id)
    for (const [key, errorId] of errorToastIds.current) {
      if (errorId === id) errorToastIds.current.delete(key)
    }
    setMessages((current) => current.filter((entry) => entry.id !== id))
  }
  const scheduleDismiss = (id: number, duration: number) => {
    window.clearTimeout(toastTimers.current.get(id))
    toastTimers.current.set(id, window.setTimeout(() => dismissCommandToast(id), duration))
  }
  const notifyCommandResult = (result: CommandResult) => {
    if (!result.message?.trim() && !(result.success && result.batchKey === 'settings')) return
    let message = result.message
    if (result.success && result.batchKey === 'settings') {
      settingsBatchCount.current += 1
      message =
        settingsBatchCount.current === 1
          ? tRef.current('settings.settingSaved')
          : tRef.current('settings.settingsSaved', {
              count: settingsBatchCount.current,
            })
      if (settingsBatchTimer.current !== undefined)
        window.clearTimeout(settingsBatchTimer.current)
      settingsBatchTimer.current = window.setTimeout(() => {
        settingsBatchCount.current = 0
        settingsBatchTimer.current = undefined
      }, 900)
    } else {
      settingsBatchCount.current = 0
      if (settingsBatchTimer.current !== undefined) {
        window.clearTimeout(settingsBatchTimer.current)
        settingsBatchTimer.current = undefined
      }
      if (result.success)
        message = tRef.current(result.message as TranslationKey)
      else if (result.message.startsWith('discover.status.alreadyInstalled.'))
        message = tRef.current(result.message as TranslationKey)
      else if (result.level === 'warn' && result.message === 'settings.moduleUnavailable')
        message = tRef.current('settings.moduleUnavailable')
    }
    if (!message?.trim()) return
    const toast: ToastMessage = {
      id: ++nextId.current,
      message,
      level: result.level,
      count: 1,
      ecosystem: result.ecosystem || undefined,
      batchKey: result.batchKey,
    }
    if (result.level === 'error') {
      const key = JSON.stringify([toast.message, toast.ecosystem])
      const existingId = errorToastIds.current.get(key)
      if (existingId !== undefined) {
        setMessages((current) => current.map((entry) => entry.id === existingId
          ? { ...entry, count: entry.count + 1 } : entry))
        scheduleDismiss(existingId, ERROR_TOAST_DURATION_MS)
        return
      }
      errorToastIds.current.set(key, toast.id)
      setMessages((current) => [toast, ...current])
      scheduleDismiss(toast.id, ERROR_TOAST_DURATION_MS)
      return
    }
    setMessages((current) => [toast, ...current.filter((entry) =>
      !toast.batchKey || entry.batchKey !== toast.batchKey || entry.level === 'error')])
    scheduleDismiss(toast.id, DEFAULT_TOAST_DURATION_MS)
  }
  return { messages, notifyCommandResult, dismissCommandToast }
}

export function Toasts({
  errors,
  messages,
  onDismissMessage,
}: {
  errors?: string[]
  messages: ToastMessage[]
  onDismissMessage(id: number): void
}) {
  const { t } = useI18n()
  const errorsKey = JSON.stringify(errors ?? [])
  const [dismissedErrorsKey, setDismissedErrorsKey] = useState<string | null>(null)
  const [copyState, setCopyState] = useState<{ id: number | 'configuration'; failed: boolean } | null>(null)
  const copyTimer = useRef<number | undefined>(undefined)
  useEffect(() => {
    setDismissedErrorsKey(null)
    if (errorsKey === '[]') return
    const timer = window.setTimeout(() => setDismissedErrorsKey(errorsKey), ERROR_TOAST_DURATION_MS)
    return () => window.clearTimeout(timer)
  }, [errorsKey])
  useEffect(() => () => window.clearTimeout(copyTimer.current), [])
  const copyText = async (id: number | 'configuration', value: string) => {
    let failed = false
    try { await writeClipboardText(value) }
    catch { failed = true }
    setCopyState({ id, failed })
    window.clearTimeout(copyTimer.current)
    copyTimer.current = window.setTimeout(() => setCopyState(null), COPY_FEEDBACK_DURATION_MS)
  }
  const copyLabel = (id: number | 'configuration') => copyState?.id === id
    ? t(copyState.failed ? 'activity.copyFailed' : 'activity.copied')
    : t('common.copyMessage')
  const showErrors = Boolean(errors?.length) && dismissedErrorsKey !== errorsKey
  return showErrors || messages.length > 0 ? (
    <div className="toast-stack" aria-live="polite">
      {messages.map((message) => (
        <div
          key={message.id}
          role={message.level === 'error' ? 'alert' : 'status'}
          className={`settings-save-message ${message.level === 'error' ? 'persistent error' : message.level === 'warn' ? 'warning' : 'success'}`}
        >
          <div className="toast-message-label">
            <EcosystemBadge ecosystem={message.ecosystem} />
            <span className="state-pill neutral">{message.level.toUpperCase()}</span>
            {message.count > 1 && <span className="toast-count">x{message.count}</span>}
          </div>
          <div className="toast-message-content">
            <div className="toast-message-text">{message.message}</div>
          </div>
          <div className="toast-actions">
            <button type="button" className="window-control" onClick={() => void copyText(message.id, message.message)}
              aria-label={copyLabel(message.id)} title={copyLabel(message.id)}>
              <Icon name={copyState?.id === message.id && !copyState.failed ? 'check' : 'copy'} />
            </button>
            <button type="button" className="window-control window-close toast-close"
              onClick={() => onDismissMessage(message.id)} aria-label={t('common.dismiss')}
              title={t('common.dismiss')}>×</button>
          </div>
        </div>
      ))}
      {showErrors && (
        <div role="alert" className="settings-save-message persistent error">
          <div className="toast-message-label">
            <span className="state-pill neutral">ERROR</span>
          </div>
          <div className="toast-message-content">
            <strong>{t('settings.configuration.title')}</strong>
            {errors?.map((error, index) => (
              <p key={error || index}>{error}</p>
            ))}
          </div>
          <div className="toast-actions">
            <button type="button" className="window-control" onClick={() => void copyText('configuration',
              [t('settings.configuration.title'), ...(errors ?? [])].join('\n'))}
              aria-label={copyLabel('configuration')} title={copyLabel('configuration')}>
              <Icon name={copyState?.id === 'configuration' && !copyState.failed ? 'check' : 'copy'} />
            </button>
            <button type="button" className="window-control window-close toast-close"
              onClick={() => setDismissedErrorsKey(errorsKey)} aria-label={t('common.dismiss')}
              title={t('common.dismiss')}>×</button>
          </div>
        </div>
      )}
    </div>
  ) : null
}

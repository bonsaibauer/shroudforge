import { useEffect, useRef, useState } from 'react'
import { TranslationKey, useI18n } from '../../ui-resources/i18n'
import { EcosystemBadge } from '../../ui-resources/show-ecosystem-badge'
import type { CommandResult } from './notification-types'

type ToastMessage = {
  id: number
  message: string
  level: CommandResult['level']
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
  const settingsBatchTimer = useRef<number | undefined>(undefined)
  const settingsBatchCount = useRef(0)
  useEffect(() => () => {
    for (const timer of toastTimers.current.values()) window.clearTimeout(timer)
    toastTimers.current.clear()
    window.clearTimeout(settingsBatchTimer.current)
  }, [])
  const notifyCommandResult = (result: CommandResult) => {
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
      else if (result.level === 'warn' && result.message === 'settings.moduleUnavailable')
        message = tRef.current('settings.moduleUnavailable')
    }
    const toast: ToastMessage = {
      id: ++nextId.current,
      message,
      level: result.level,
      ecosystem: result.ecosystem || undefined,
      batchKey: result.batchKey,
    }
    if (result.level === 'error') {
      setMessages((current) => current.some((entry) =>
        entry.level === 'error' && entry.message === toast.message && entry.ecosystem === toast.ecosystem)
        ? current : [toast, ...current])
      return
    }
    setMessages((current) => [toast, ...current.filter((entry) =>
      !toast.batchKey || entry.batchKey !== toast.batchKey || entry.level === 'error')])
    toastTimers.current.set(toast.id, window.setTimeout(
      () => {
        setMessages((current) => current.filter((entry) => entry.id !== toast.id))
        toastTimers.current.delete(toast.id)
      },
      4500,
    ))
  }
  const dismissCommandToast = (id: number) => {
    window.clearTimeout(toastTimers.current.get(id))
    toastTimers.current.delete(id)
    setMessages((current) => current.filter((entry) => entry.id !== id))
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
  useEffect(() => {
    setDismissedErrorsKey(null)
  }, [errorsKey])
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
          </div>
          <div className="toast-message-content">
            <div className="toast-message-text">{message.message}</div>
          </div>
          <button
            className="window-control window-close toast-close"
            onClick={() => onDismissMessage(message.id)}
            aria-label={t('common.dismiss')}
            title={t('common.dismiss')}
          >
            ×
          </button>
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
          <button
            className="window-control window-close toast-close"
            onClick={() => setDismissedErrorsKey(errorsKey)}
            aria-label={t('common.dismiss')}
            title={t('common.dismiss')}
          >
            ×
          </button>
        </div>
      )}
    </div>
  ) : null
}

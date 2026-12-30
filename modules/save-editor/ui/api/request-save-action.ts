import { postRequest } from '../../../transport/ui/send-host-command'
import type { CommandResult } from '../../../notifications/ui/notification-types'

export function requestSaveAction<T>(action: string, value: Record<string, unknown> = {}, signal?: AbortSignal): Promise<T> {
  if (signal?.aborted) return Promise.reject(new DOMException('Artwork request canceled', 'AbortError'))
  return new Promise((resolve, reject) => {
    let requestId = ''
    const cleanup = () => {
      clearTimeout(timer)
      window.removeEventListener('shroudforge-command-result', done)
      signal?.removeEventListener('abort', abort)
    }
    const done = (event: Event) => {
      const result = (event as CustomEvent<CommandResult>).detail
      if (result.requestId !== requestId) return
      cleanup()
      if (result.success) resolve(result.value as T)
      else reject(Object.assign(new Error(result.message), { hostReported: true }))
    }
    const abort = () => { cleanup(); reject(new DOMException('Artwork request canceled', 'AbortError')) }
    const timer = setTimeout(() => { cleanup(); reject(new Error('Save operation timed out')) }, 120_000)
    window.addEventListener('shroudforge-command-result', done)
    signal?.addEventListener('abort', abort, { once: true })
    requestId = postRequest('manage-saves', { action, value })
  })
}

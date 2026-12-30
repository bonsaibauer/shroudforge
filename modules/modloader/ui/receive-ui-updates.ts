import { readUiStorage, writeUiStorage } from './store-ui-preferences'
import type { Settings } from '../../loader-config/ui/loader-settings'
import { post, postRequest } from '../../transport/ui/send-host-command'
import { useEffect, useRef, useState } from 'react'
import { useI18n } from '../../ui-resources/i18n'
import type { Dispatch, SetStateAction } from 'react'
import { Snapshot, PageId, startPageOptions } from './ui-snapshot'
import type { CommandResult } from '../../notifications/ui/notification-types'
import { themeForTarget, type ThemeTarget } from './themes/theme-types'

type SetValue<T> = Dispatch<SetStateAction<T>>
type UiUpdateActions = {
  data: Snapshot
  themeTarget: ThemeTarget
  openingPage?: PageId
  setData: SetValue<Snapshot>
  setSettings: SetValue<Settings>
  setRead: SetValue<Record<'client' | 'server', string[]>>
  setLocale(locale: string, selection?: string): void
  setPage: SetValue<PageId>
  setSelectedMod: SetValue<string | null>
  notifyCommandResult(result: CommandResult): void
}

export function useUiUpdates({
  data,
  themeTarget,
  openingPage,
  setData,
  setSettings,
  setRead,
  setLocale,
  setPage,
  setSelectedMod,
  notifyCommandResult,
}: UiUpdateActions) {
  const { t } = useI18n()
  const [renderedOpening, setRenderedOpening] = useState<number | undefined>()
  const previousStartPage = useRef<string | undefined>(undefined)
  const pendingStartPage = useRef<string | undefined>(undefined)
  const previousWindowVisible = useRef<boolean | undefined>(undefined)
  const handledSettingsRequest = useRef<number>(
    Number(readUiStorage('shroudforge-world-editor-settings-request', '0')),
  )
  const localeHydrated = useRef(false)
  const dataRef = useRef(data)
  useEffect(() => {
    dataRef.current = data
  }, [data])

  useEffect(() => {
    const themes = data.settings.modulePreferences?.themes
    const reduce = renderedOpening === undefined
      ? window.__shroudforgeStartup?.reducedMotion ?? data.settings.reducedMotion
      : data.settings.reducedMotion
    window.__shroudforgeStartScreen?.configure(reduce, {
      'hide': t('common.close'),
      'minimize-window': t('common.minimize'),
      'toggle-maximize-window': t('common.maximize'),
    }, themes && themeForTarget(themes, themeTarget))
  }, [data.settings.modulePreferences?.themes, data.settings.reducedMotion, renderedOpening, themeTarget, t])

  useEffect(() => {
    if (renderedOpening === undefined) return
    // Effects run after the snapshot commit. Allow the chosen page and settings
    // effects to paint before releasing the independent document overlay.
    let frame = requestAnimationFrame(() => {
      frame = requestAnimationFrame(() => window.__shroudforgeStartScreen?.rendered(renderedOpening))
    })
    return () => cancelAnimationFrame(frame)
  }, [data, renderedOpening])

  useEffect(() => {
    window.__shroudforgeUpdate = (next, opening) => {
      const snapshot = next as Snapshot
      const start = snapshot.settings.modulePreferences?.modloaderUi?.startPage
      const validStart = start === 'themes' || start === 'server-management' || startPageOptions.includes(start)
      const visible = Boolean(snapshot.windows?.modloaderUi?.visible)
      if (!localeHydrated.current && snapshot.locale) {
        localeHydrated.current = true
        setLocale(snapshot.locale, snapshot.localeSetting)
        setPage(openingPage ?? (validStart ? start : 'play'))
      } else if (
        start &&
        previousStartPage.current &&
        start !== previousStartPage.current &&
        visible
      ) {
        pendingStartPage.current = start
      }
      if (previousWindowVisible.current === false && visible) {
        const nextPage = pendingStartPage.current || start
        setPage(nextPage === 'themes' || nextPage === 'server-management' || startPageOptions.includes(nextPage) ? nextPage : 'play')
        pendingStartPage.current = undefined
      }
      if (start) previousStartPage.current = start
      previousWindowVisible.current = visible
      setData(snapshot)
      setRenderedOpening(opening)
      setSettings((current) =>
        JSON.stringify(current) === JSON.stringify(dataRef.current.settings)
          ? snapshot.settings
          : current,
      )
      setRead({
        client: snapshot.readNoticeIds || [],
        server: snapshot.readNoticeIdsServer || [],
      })
    }
    window.__shroudforgeWindowState = (state) => {
      const windows = state as Snapshot['windows']
      const moduleWindow = windows?.modloaderUi
      const requestId = moduleWindow?.focusRequestId || 0
      if (
        moduleWindow?.focusTarget === 'worldEditorSettings' &&
        requestId > handledSettingsRequest.current
      ) {
        handledSettingsRequest.current = requestId
        writeUiStorage(
          'shroudforge-world-editor-settings-request',
          String(requestId),
        )
        if (!moduleWindow.visible) pendingStartPage.current = 'settings'
        setSelectedMod(null)
        setPage('settings')
        window.setTimeout(
          () =>
            document
              .getElementById('settings-module-worldEditor')
              ?.scrollIntoView({ behavior: 'smooth', block: 'center' }),
          120,
        )
      }
      setData((current) => ({ ...current, windows }))
    }
    window.__shroudforgeCommandResult = (result) => {
      if (!result.success && result.restoreSettings)
        setSettings(dataRef.current.settings)
      window.dispatchEvent(new CustomEvent<CommandResult>('shroudforge-command-result', { detail: result }))
      notifyCommandResult(result)
    }
    // The host must not publish the first snapshot before these handlers exist.
    post('ui-ready')
    post('refresh')
    const drag = (event: MouseEvent) => {
      const target = event.target as HTMLElement
      if (
        !target.closest('button,input,select,a') &&
        target.closest('[data-drag-region]')
      )
        postRequest('drag')
    }
    document.addEventListener('mousedown', drag)
    // Wine drops the cursor the WebView2 browser process sets (cursor handles
    // are per process there), so the page reports its CSS cursor and the host
    // sets the same shape. The host ignores this message outside Wine.
    let lastCursor = ''
    let lastPointer: { x: number; y: number } | undefined
    let cursorRefreshFrame = 0
    const refreshCursor = () => {
      cursorRefreshFrame = 0
      if (!lastPointer) return
      const target = document.elementFromPoint(lastPointer.x, lastPointer.y)
      if (!(target instanceof Element)) return
      let cursor = getComputedStyle(target).cursor
      if (cursor === 'auto')
        cursor = target.closest(
          'input:not([type=checkbox]):not([type=radio]):not([type=range]):not([type=button]):not([type=submit]),textarea,[contenteditable]:not([contenteditable=false])',
        )
          ? 'text'
          : 'default'
      if (cursor !== lastCursor) {
        lastCursor = cursor
        post('cursor', { id: cursor })
      }
    }
    const scheduleCursorRefresh = () => {
      if (!cursorRefreshFrame)
        cursorRefreshFrame = window.requestAnimationFrame(refreshCursor)
    }
    const mirrorCursor = (event: PointerEvent) => {
      lastPointer = { x: event.clientX, y: event.clientY }
      scheduleCursorRefresh()
    }
    const cursorObserver = new MutationObserver(() => scheduleCursorRefresh())
    cursorObserver.observe(document.documentElement, {
      attributes: true,
      attributeFilter: ['class', 'style', 'disabled', 'aria-disabled'],
      childList: true,
      subtree: true,
    })
    document.addEventListener('pointermove', mirrorCursor)
    document.addEventListener('pointerover', mirrorCursor)
    document.addEventListener('pointerdown', mirrorCursor)
    const escape = (event: KeyboardEvent) => {
      if (event.key === 'Escape') postRequest('hide')
    }
    document.addEventListener('keydown', escape)
    return () => {
      document.removeEventListener('mousedown', drag)
      document.removeEventListener('pointermove', mirrorCursor)
      document.removeEventListener('pointerover', mirrorCursor)
      document.removeEventListener('pointerdown', mirrorCursor)
      cursorObserver.disconnect()
      if (cursorRefreshFrame) window.cancelAnimationFrame(cursorRefreshFrame)
      document.removeEventListener('keydown', escape)
    }
  }, [])
}

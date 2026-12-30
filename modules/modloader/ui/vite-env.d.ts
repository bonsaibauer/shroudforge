/// <reference types="vite/client" />

interface Window {
  __shroudforgeDesktopPost?: (input: Record<string, unknown>) => Promise<void>
  ipc?: { postMessage(message: string): void }
  __shroudforgeUpdate(snapshot: unknown, opening?: number): void
  __shroudforgeStartup?: { visible: boolean; reducedMotion: boolean; theme?: string }
  __shroudforgeStartScreen?: {
    begin(opening: number): void
    rendered(opening: number): void
    cover(): void
    configure(reducedMotion: boolean, labels?: Record<string, string>, theme?: import('./themes/theme-types').ThemeId): void
    fail(): void
  }
  __shroudforgeWindowState(state: unknown): void
  __shroudforgeCommandResult(
    result: import('../../notifications/ui/notification-types').CommandResult,
  ): void
  __shroudforgeLogCopyResult?(result: {
    requestId: string
    success: boolean
    text?: string
    error?: string
  }): void
}

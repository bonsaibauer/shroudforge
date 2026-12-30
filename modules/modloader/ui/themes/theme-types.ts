// Register new themes here, then add their locale strings, CSS preset and config validation.
export const themeIds = ['embervale'] as const
export type ThemeId = (typeof themeIds)[number]
export type ThemeTarget = 'client' | 'server'

export function isThemeId(value: unknown): value is ThemeId {
  return typeof value === 'string' && (themeIds as readonly string[]).includes(value)
}

export function themeForTarget(
  preferences: Record<string, unknown> | undefined,
  target: ThemeTarget,
): ThemeId {
  const value = preferences?.[target === 'client' ? 'clientTheme' : 'serverTheme']
  return isThemeId(value) ? value : themeIds[0]
}

export type ThemeId = 'standard' | 'flameborn' | 'frostwing'
export type AnimatedThemeId = Exclude<ThemeId, 'standard'>
export type ThemeTarget = 'client' | 'server'

export function themeForTarget(
  preferences: Record<string, unknown> | undefined,
  target: ThemeTarget,
): ThemeId {
  const value = preferences?.[target === 'client' ? 'clientTheme' : 'serverTheme']
  if (target === 'client')
    return value === 'standard' || value === 'flameborn' ? value : 'flameborn'
  return value === 'standard' || value === 'frostwing' ? value : 'frostwing'
}

export function isAnimatedTheme(value: unknown): value is AnimatedThemeId {
  return value === 'flameborn' || value === 'frostwing'
}

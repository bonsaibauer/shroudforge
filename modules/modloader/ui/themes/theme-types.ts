export type ThemeId = 'standard' | 'flameborn' | 'frostwing' | 'embervale'
export type AnimatedThemeId = Extract<ThemeId, 'flameborn' | 'frostwing'>
export type ThemeTarget = 'client' | 'server'

export function themeForTarget(
  preferences: Record<string, unknown> | undefined,
  target: ThemeTarget,
): ThemeId {
  const value = preferences?.[target === 'client' ? 'clientTheme' : 'serverTheme']
  if (value === 'embervale') return value
  if (target === 'client')
    return value === 'standard' || value === 'flameborn' ? value : 'flameborn'
  return value === 'standard' || value === 'frostwing' ? value : 'frostwing'
}

export function isAnimatedTheme(value: unknown): value is AnimatedThemeId {
  return value === 'flameborn' || value === 'frostwing'
}

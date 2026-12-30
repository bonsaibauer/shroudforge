import type React from 'react'
import { isAnimatedTheme, type AnimatedThemeId, type ThemeId } from './theme-types'
import './styles.css'
import './effects-layer.css'

type ThemeBurst = { id: number; theme: AnimatedThemeId } | null

function particles(count: number) {
  return Array.from({ length: count }, (_, index) => index)
}

function styleFor(index: number, burst: boolean): React.CSSProperties {
  const x = (index * 37 + 13) % 100
  const delay = burst ? (index % 8) * 0.012 : -(index % 29) * 0.38
  const duration = burst ? 2.4 + (index % 6) * 0.4 : 7.5 + (index % 13) * 0.72
  const size = burst ? 16 + (index % 9) * 3 : 2 + (index % 3)
  return {
    '--particle-x': `${x}%`,
    '--particle-delay': `${delay}s`,
    '--particle-duration': `${duration}s`,
    '--particle-size': `${size}px`,
    '--particle-drift': `${((index * 23) % (burst ? 720 : 120)) - (burst ? 360 : 60)}px`,
    '--particle-opacity': `${0.38 + (index % 5) * 0.12}`,
  } as React.CSSProperties
}

function ParticleField({ theme, burst = false }: { theme: AnimatedThemeId; burst?: boolean }) {
  return (
    <div className={`theme-particle-field theme-particle-field-${theme}${burst ? ' theme-particle-field-burst' : ''}`} aria-hidden="true">
      {particles(burst ? 72 : theme === 'flameborn' ? 48 : 34).map((index) => (
        <span className="theme-particle" key={index} style={styleFor(index, burst)}>
          {theme === 'frostwing' && <span className="theme-snow-crystal">✦</span>}
        </span>
      ))}
    </div>
  )
}

export function ThemeEffects({
  theme,
  burst,
  reducedMotion,
}: {
  theme: ThemeId
  burst: ThemeBurst
  reducedMotion: boolean
}) {
  const animated = isAnimatedTheme(theme)
  if ((!animated && !burst) || reducedMotion) return null
  return (
    <div className="theme-effects" aria-hidden="true">
      {animated && <div className={`theme-ambient theme-ambient-${theme}`}>
        <div className={`theme-ambient-glow theme-ambient-glow-${theme}`} />
        <ParticleField theme={theme} />
      </div>}
      {burst && (
        <div className={`theme-burst theme-burst-${burst.theme}`}>
          <ParticleField key={`${burst.id}-${burst.theme}`} theme={burst.theme} burst />
        </div>
      )}
    </div>
  )
}

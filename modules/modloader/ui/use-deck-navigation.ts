import { useEffect, useRef } from 'react'

const controls = 'button:not(:disabled), a[href], input:not(:disabled), select:not(:disabled), [tabindex="0"]'
const directions = [[0, -1], [0, 1], [-1, 0], [1, 0]] as const

function moveFocus(dx: number, dy: number) {
  const dialogs = document.querySelectorAll<HTMLElement>('[aria-modal="true"]')
  const scope = dialogs.item(dialogs.length - 1) ?? document
  const candidates = Array.from(scope.querySelectorAll<HTMLElement>(controls))
    .filter(node => node.getClientRects().length > 0 && node.getAttribute('aria-hidden') !== 'true')
  const active = document.activeElement
  if (!(active instanceof HTMLElement) || !candidates.includes(active)) {
    candidates[0]?.focus()
    return
  }
  const origin = active.getBoundingClientRect()
  let closest: HTMLElement | undefined
  let score = Infinity
  for (const candidate of candidates) {
    if (candidate === active) continue
    const box = candidate.getBoundingClientRect()
    const x = box.x + box.width / 2 - origin.x - origin.width / 2
    const y = box.y + box.height / 2 - origin.y - origin.height / 2
    const forward = dx * x + dy * y
    if (forward < 3) continue
    const distance = forward + 3 * Math.abs(dy * x - dx * y)
    if (distance < score) { score = distance; closest = candidate }
  }
  closest?.focus()
  closest?.scrollIntoView({ block: 'nearest', inline: 'nearest' })
}

export function useDeckNavigation(enabled: boolean, back: () => void) {
  const goBack = useRef(back)
  goBack.current = back
  useEffect(() => {
    if (!enabled || !navigator.getGamepads) return
    let frame = 0
    let previous = -1
    let repeatAt = 0
    function tick(now: number) {
      frame = requestAnimationFrame(tick)
      if (document.hidden || !document.hasFocus()) return
      const pad = Array.from(navigator.getGamepads()).find(p => p?.mapping === 'standard')
      if (!pad) return
      const [x = 0, y = 0] = pad.axes
      const pressed = [pad.buttons[12]?.pressed || y < -.55, pad.buttons[13]?.pressed || y > .55,
        pad.buttons[14]?.pressed || x < -.55, pad.buttons[15]?.pressed || x > .55,
        pad.buttons[0]?.pressed, pad.buttons[1]?.pressed].findIndex(Boolean)
      if (pressed < 0) { previous = -1; return }
      if (pressed === previous && (pressed >= 4 || now < repeatAt)) return
      repeatAt = now + (pressed === previous ? 120 : 300)
      previous = pressed
      if (pressed < directions.length) {
        const [dx, dy] = directions[pressed]
        moveFocus(dx, dy)
      }
      else if (pressed === 4) {
        const active = document.activeElement
        if (active instanceof HTMLElement && active.matches(controls)) active.click()
        else moveFocus(0, 1)
      } else goBack.current()
    }
    frame = requestAnimationFrame(tick)
    return () => cancelAnimationFrame(frame)
  }, [enabled])
}

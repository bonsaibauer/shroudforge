// Inlined as a classic script by Vite, independently of React and its imports.
(() => {
  const screen = document.getElementById('start-screen')
  const root = document.getElementById('root')
  if (!screen || !root) return

  const minimumDuration = 1400
  const fadeDuration = 240
  let opening = 0
  let startedAt = 0
  let ready = false
  let active = false
  let failed = false
  let finishTimer = 0
  let removeTimer = 0
  let watchdog = 0
  let frame = 0
  const reducedMotion = window.matchMedia('(prefers-reduced-motion: reduce)')
  // Desktop has not selected an installation on the first frame. Remember the
  // last painted palette as a hint until the authoritative snapshot arrives.
  const desktopThemeHint = 'shroudforge-start-screen-theme'
  if (window.__shroudforgeStartup?.theme) {
    screen.dataset.theme = window.__shroudforgeStartup.theme
  } else if (window.__TAURI__) {
    screen.dataset.theme = 'embervale'
    try {
      const savedTheme = window.localStorage.getItem(desktopThemeHint)
      if (savedTheme === 'embervale') screen.dataset.theme = savedTheme
    } catch { /* The unthemed surface is available without storage. */ }
  }
  const post = (command, payload = {}) =>
    window.__TAURI__ ? window.__shroudforgeDesktopPost?.({ command, ...payload })
      : window.ipc?.postMessage(JSON.stringify({ command, ...payload }))
  const clearPending = () => {
    clearTimeout(finishTimer)
    clearTimeout(removeTimer)
    clearTimeout(watchdog)
    cancelAnimationFrame(frame)
  }
  const release = () => {
    active = false
    screen.hidden = true
    screen.classList.remove('start-screen-running', 'start-screen-leaving')
    root.inert = false
    root.removeAttribute('aria-busy')
  }
  const finish = () => {
    if (!ready || failed || screen.hidden) return
    clearTimeout(watchdog)
    screen.classList.add('start-screen-leaving')
    removeTimer = window.setTimeout(release,
      reducedMotion.matches || screen.classList.contains('start-screen-reduced') ? 0 : fadeDuration)
  }
  const fail = () => {
    if (failed) return
    failed = true
    clearPending()
    release()
    // Reveal the existing React error boundary, or provide a usable document
    // if the bundle failed before React could mount at all.
    if (!root.hasChildNodes()) {
      const message = document.createElement('main')
      message.className = 'start-screen-error'
      message.setAttribute('role', 'alert')
      message.textContent = 'ShroudForge could not display this view. Please restart the Modloader.'
      screen.hidden = false
      screen.replaceChildren(message, screen.querySelector('.start-screen-chrome'))
    }
  }
  const armWatchdog = () => {
    clearTimeout(watchdog)
    if (!active || ready || document.hidden) return
    watchdog = window.setTimeout(() => {
      post('ui-error', { message: 'Modloader opening timed out before its first rendered snapshot.' })
      fail()
    }, 15000)
  }

  window.__shroudforgeStartScreen = {
    begin(next) {
      if (failed || next <= opening) return
      clearPending()
      opening = next
      ready = false
      active = true
      startedAt = performance.now()
      screen.hidden = false
      screen.classList.remove('start-screen-running', 'start-screen-leaving')
      void screen.offsetWidth
      root.inert = true
      root.setAttribute('aria-busy', 'true')
      // Start the minimum duration on a visible frame, not during hidden preloading.
      frame = requestAnimationFrame(() => {
        startedAt = performance.now()
        screen.classList.add('start-screen-running')
        armWatchdog()
      })
    },
    rendered(next) {
      if (failed || !active || next !== opening || ready || screen.hidden) return
      ready = true
      clearTimeout(watchdog)
      finishTimer = window.setTimeout(finish, Math.max(0, minimumDuration - (performance.now() - startedAt)))
    },
    cover() {
      if (failed) return
      clearPending()
      ready = false
      active = false
      screen.hidden = false
      screen.classList.remove('start-screen-running', 'start-screen-leaving')
      root.inert = true
      root.setAttribute('aria-busy', 'true')
    },
    configure(reduce, labels, theme) {
      if (theme && theme !== screen.dataset.theme) {
        screen.dataset.theme = theme
        if (window.__TAURI__) {
          try { window.localStorage.setItem(desktopThemeHint, theme) } catch { /* Display hint only. */ }
        }
      }
      screen.classList.toggle('start-screen-reduced', reduce)
      for (const button of screen.querySelectorAll('[data-start-command]')) {
        const label = labels?.[button.dataset.startCommand]
        if (label) button.setAttribute('aria-label', label)
      }
    },
    fail,
  }
  screen.addEventListener('click', event => {
    const button = event.target.closest('[data-start-command]')
    if (button) post(button.dataset.startCommand)
  })
  screen.querySelector('.start-screen-drag').addEventListener('mousedown', event => {
    if (event.button === 0) post('drag')
  })
  document.addEventListener('keydown', event => {
    if (event.key === 'Escape' && !screen.hidden) {
      event.stopImmediatePropagation()
      post('hide')
    }
  }, true)
  window.addEventListener('error', event => {
    if (!screen.hidden && (event.error || event.target instanceof HTMLScriptElement)) fail()
  }, true)
  window.addEventListener('unhandledrejection', () => {
    if (!screen.hidden) fail()
  })
  document.addEventListener('visibilitychange', armWatchdog)
  window.__shroudforgeStartScreen.configure(Boolean(window.__shroudforgeStartup?.reducedMotion))
  if (window.__shroudforgeStartup?.visible !== false) window.__shroudforgeStartScreen.begin(1)

  const application = document.querySelector('script[data-start-screen-app]')
  if (application) {
    const mount = () => {
      const script = document.createElement('script')
      script.type = 'module'
      script.textContent = application.textContent
      application.replaceWith(script)
    }
    // A preloaded, invisible WebView may suspend animation frames. It can load
    // React immediately, while visible windows paint the hammer first.
    if (window.__shroudforgeStartup?.visible === false || document.hidden) mount()
    else requestAnimationFrame(() => requestAnimationFrame(mount))
  }
})()

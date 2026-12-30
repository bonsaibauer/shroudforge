import { lazy, Suspense, useEffect, useMemo, useState } from 'react'
import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import type { Snapshot } from '../../modloader/ui/ui-snapshot'
import { PageHeader } from '../../ui-resources/show-page-header'
import { useI18n } from '../../ui-resources/i18n'
import { SaveContext, useGameSel } from './api/hooks'
import { usePendingEdits } from './editor/kiln/pending'
import './save-tools.css'

const Editor = lazy(() => import('./editor/KilnEditor'))
const Saves = lazy(() => import('./pages/SavesPage'))
let previousScope = ''

export function SaveTools({ page, snapshot }: { page: 'editor' | 'saves'; snapshot: Snapshot }) {
  const { t } = useI18n()
  const scope = `${snapshot.installationId ?? 'local'}:${snapshot.clientProfiles?.active ?? 'default'}`
  const [readyScope, setReadyScope] = useState(previousScope === scope ? scope : '')
  const query = useMemo(() => new QueryClient({ defaultOptions: { queries: { retry: false } } }), [scope])
  useEffect(() => {
    let active = true
    useGameSel.setState({ gameId: snapshot.installationId ?? 'local' })
    const reset = async () => {
      if (previousScope && previousScope !== scope) {
        const { resetSession } = await import('./editor/kiln/session.js')
        if (!active) return
        resetSession()
        usePendingEdits.setState({ dirty: false, busy: false, name: null })
      }
      if (active) { previousScope = scope; setReadyScope(scope) }
    }
    void reset()
    return () => { active = false; query.clear() }
  }, [scope, query])
  return <SaveContext.Provider value={snapshot}><QueryClientProvider client={query}>
    <section className="sf-save-tools">
      {page === 'editor' && <PageHeader eyebrow="ShroudForge" title={t('nav.editor')} subtitle={t('saveEditor.profiles.description')} />}
      <Suspense fallback={<p role="status">{t('saveEditor.editor.page.opening')}</p>}>
        {readyScope === scope && (page === 'editor' ? <Editor /> : <Saves />)}
      </Suspense>
    </section>
  </QueryClientProvider></SaveContext.Provider>
}

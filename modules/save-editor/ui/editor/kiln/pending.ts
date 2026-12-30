// Whether the save editor holds changes that are not written yet, and for which character: a tiny store with no editor
// data behind it, so the shells (the Deck's Quit dialog) can ask without loading the editor's chunk. session.js keeps it.
import { create } from "zustand";
import { translateUi } from '../../../../ui-resources/i18n';

export const usePendingEdits = create<{ dirty: boolean; busy: boolean; name: string | null }>(() => ({ dirty: false, busy: false, name: null }));

export function canLeaveSaveEditor(): boolean {
  const { dirty, busy, name } = usePendingEdits.getState();
  if (busy) return false;
  return !dirty || window.confirm(translateUi('saveEditor.editor.page.discardBody', { nome: name ?? '' }));
}

// The session survives page/tab navigation, so the reload warning must survive it too. Browsers show their own
// localized warning; native window-close interception belongs to the launcher shell, not this store.
if (typeof window !== "undefined") {
  window.addEventListener("beforeunload", (event) => {
    const { dirty, busy } = usePendingEdits.getState();
    if (!dirty && !busy) return;
    event.preventDefault();
    event.returnValue = "";
  });
}

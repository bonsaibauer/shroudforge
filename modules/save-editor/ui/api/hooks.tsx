import { createContext, useContext } from 'react'
import { create } from 'zustand'
import type { QueryClient } from '@tanstack/react-query'
import type { Snapshot } from '../../../modloader/ui/ui-snapshot'

export const SaveContext = createContext<Snapshot | null>(null)
export const useGameSel = create<{ gameId: string | null }>(() => ({ gameId: null }))
export function useGame() {
  const snapshot = useContext(SaveContext)
  return { game: snapshot ? { id: snapshot.installationId ?? 'local', buildId: snapshot.gameVersion } : null }
}
export function useGameStatus(_id?: string | null) {
  const snapshot = useContext(SaveContext)
  return { data: snapshot ? { running: snapshot.gameRunning === true, buildId: snapshot.gameVersion, runtime: null } : undefined }
}
export const usePoll = (interval: number) => interval
export const useLibrary = (_kind: unknown) => ({ data: [] })
export const qk = Object.fromEntries(['saves', 'backups', 'saveSlots', 'saveArchives', 'profileSaves', 'saveOldCopies',
  'voxelEnvelope', 'saveTransferSummary', 'saveArchiveSlots'].map(key => [key, (id: string, ...parts: string[]) => ['save-tools', id, key, ...parts]])) as
  Record<string, (id: string, ...parts: string[]) => string[]>
export function invalidateGame(client: QueryClient, id: string) {
  void client.invalidateQueries({ queryKey: ['save-tools', id] })
}

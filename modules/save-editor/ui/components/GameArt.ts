import { useQuery } from '@tanstack/react-query'
import { requestSaveAction } from '../api/request-save-action'
import { useGameSel } from '../api/hooks'
export type ArtKind = 'editor' | 'character'
type ArtStatus = { present: boolean; current?: boolean; canExtract: boolean; preparing?: boolean; progress?: number; error?: string; extracted?: string }
export type AssetsStatus = Record<ArtKind, ArtStatus>
export const artworkKey = (gameId: string | null) => ['save-tools', gameId, 'artwork'] as const
export function useAssetsStatus() {
  const gameId = useGameSel(state => state.gameId)
  return useQuery<AssetsStatus>({ queryKey: artworkKey(gameId), queryFn: () => requestSaveAction('editor_art_status'), enabled: !!gameId,
    staleTime: 1000, refetchInterval: query => query.state.data?.editor.preparing || query.state.data?.character.preparing ? 1000 : 15000 })
}
export function useExtractTask(status?: AssetsStatus, kind: ArtKind = 'editor') { return status?.[kind].preparing ? { progress: status[kind].progress } : null }
export const startArt = (kind: ArtKind) => requestSaveAction('editor_prepare_art', { kind })
export const cancelArt = (kind: ArtKind) => requestSaveAction('editor_cancel_art', { kind })

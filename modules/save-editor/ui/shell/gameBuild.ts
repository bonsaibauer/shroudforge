export const currentBuild = (game: { buildId?: string }, status?: { buildId?: string }) => ({ build: status?.buildId || game.buildId || null })

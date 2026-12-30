import { requestSaveAction } from '../api/request-save-action'
export const saveDialog = (options: Record<string, unknown>) => requestSaveAction<string | null>('save-dialog', options)

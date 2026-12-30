import { requestSaveAction } from './request-save-action'
const originals = new Map<string, number[]>()
const binary = new Set(['editor_read_file','editor_zstd_decompress','editor_zstd_compress'])
async function call<T>(action: string, value: Record<string, unknown> = {}): Promise<T> {
  const result = await requestSaveAction<unknown>(action, value)
  if (binary.has(action)) return Uint8Array.from(atob(result as string), c => c.charCodeAt(0)).buffer as T
  return result as T
}
export const isTauri = () => true
export const appOpenPath = (path: string) => call<null>('open-folder', { path })
type ProfileId = string
type GameId = string
type Platform = string
export type Profile = { id: string; name: string; isolatedSaves: boolean }
export interface SaveSlot {
  kind: "world" | "character" | "other";
  file: string;
  path: string;
  modified: string;
  size: number;
  steamId: string | null;
}
export interface SaveBackup {
  id: string;
  created: string;
  reason: "launch" | "modpack" | "manual" | "restore" | "profile-swap";
  profileId: ProfileId | null;
  fingerprint: string | null;
  note: string | null;
  files: number;
  bytes: number;
  /** (0.2.0-dev.32.8) Reason launch: the start it was made before runs without Kiln's mods (vanilla, no-mods, an unverified
   *  build with policy verified-only), or may ("ask": an unverified build, policy ask, no Continue from the launcher).
   *  (0.2.0-dev.32.9) "safe-idle": a dedicated server's Kiln without its symbol definitions (server backups only). */
  withoutMods?: "vanilla" | "no-mods" | "unverified" | "ask" | "safe-idle" | null;
  /** (0.2.0-dev.32.14) Made by Kiln's core in the game folder (kiln/backups/new-build) before the first start of a game build
   *  it has no verified record of, whoever started it (the launcher or Steam's Play button): that exe's SHA-256. */
  newBuild?: string | null;
  /** (0.2.0-dev.33.23) Made by Kiln's core, in that folder too, because a world was about to lose things from mods it was saved
   *  with: their "mod:name"s (empty: not known). */
  missingContent?: { missing: string[] } | null;
}
export type ArchiveKind = "world" | "character";
export type SlotFormat = "ksd" | "legacy-hex" | "legacy-characters";
export interface LogicalSaveSlot {
  id: string;
  kind: ArchiveKind;
  format: SlotFormat;
  slotKey: string;
  slotIndex?: number | null;
  primaryFile: string;
  primaryPath: string;
  files: string[];
  fileCount: number;
  size: number;
  modified: string;
  dirLabel: string;
  subdir: string;
  steamId?: string | null;
  steamCloud: boolean;
  entityGuid?: string | null;
  displayName?: string | null;
  hasKilnData: boolean;
  kilnDataFiles: number;
}
export interface SaveArchive {
  id: string;
  gameId: GameId;
  name: string;
  kind: ArchiveKind;
  slotFormat: SlotFormat;
  originalSlot: string;
  originalSlotIndex?: number | null;
  sourceDirLabel: string;
  sourceSubdir?: string;
  steamId?: string | null;
  entityGuid?: string | null;
  created: string;
  note?: string | null;
  freedSlot: boolean;
  hasKilnData: boolean;
  files: number;
  bytes: number;
  manifestSha256: string;
  /** (0.2.0-dev.33.33) The files came out of a `migrated` folder (old copies the game doesn't load): they go back
   *  there and into no save slot. */
  fromOldCopies?: boolean;
}
/** (0.2.0-dev.33.33) A `migrated` folder with saves of the old format, and how many worlds and characters it holds. */
export interface OldSaveCopies {
  folder: string;
  count: number;
}
export interface ArchiveSlotResult {
  archive: SaveArchive;
  freedFiles: string[];
  steamCloudWarning: boolean;
}
export interface SlotOccupancy {
  slotKey: string;
  slotIndex?: number | null;
  file: string;
  occupied: boolean;
  existingFile?: string | null;
  isOriginal: boolean;
  recommended: boolean;
  targetDirLabel: string;
  steamCloud: boolean;
}
export interface RestoreArchiveResult {
  archiveId: string;
  restoredSlot: string;
  restoredFiles: string[];
  backupId?: string | null;
  steamCloudWarning: boolean;
}
export type SaveOwner = { kind: "shared" } | { kind: "profile"; profileId: ProfileId };
export interface StashedProfileInfo {
  profileId: ProfileId;
  profileName: string;
  files: number;
  bytes: number;
  updated: string;
}
export interface ProfileSavesStatus {
  gameId: GameId;
  activeProfileId?: ProfileId | null;
  activeProfileName?: string | null;
  isolated: boolean;
  liveOwner: SaveOwner;
  steamCloud: boolean;
  recoveryNote?: string | null;
  pendingRecovery: boolean;
  stashedProfiles: StashedProfileInfo[];
}
export type TransferScope = "kiln-only" | "full";
export interface TransferProfileMeta {
  id: ProfileId;
  name: string;
  isolatedSaves: boolean;
  dataDir: "shared" | "profile";
}
export interface TransferSummary {
  characterDataFiles: number;
  characterDataBytes: number;
  worldDataFiles: number;
  worldDataBytes: number;
  vanillaSaveFiles: number;
  vanillaSaveBytes: number;
  steamCloud: boolean;
  profile?: TransferProfileMeta | null;
}
export interface TransferExportResult {
  path: string;
  scope: TransferScope;
  files: number;
  bytes: number;
  archiveBytes: number;
  characterDataFiles: number;
  worldDataFiles: number;
  vanillaSaveFiles: number;
}
export interface TransferInspectResult {
  format: number;
  scope: TransferScope;
  created: string;
  sourceOs: string;
  sourcePlatform: Platform;
  sourceGameId: string;
  kilnVersion?: string | null;
  profile?: TransferProfileMeta | null;
  totalFiles: number;
  totalBytes: number;
  characterDataFiles: number;
  worldDataFiles: number;
  vanillaSaveFiles: number;
  overwriteCount: number;
  overwriteFiles: string[];
  steamCloudWarning: boolean;
  crossPlatform: boolean;
}
export interface TransferImportResult {
  scope: TransferScope;
  importedFiles: number;
  importedBytes: number;
  characterDataFiles: number;
  worldDataFiles: number;
  vanillaSaveFiles: number;
  overwrittenFiles: number;
  backupId?: string | null;
  steamCloudWarning: boolean;
}
export interface EditorSaveFile {
  path: string;
  file: string;
  modified: number;
}
export interface EditorFileInfo {
  modified: number;
}
export interface EditorBackup {
  kind: string;
  label: string;
  path: string;
  modified: number;
}


export const savesList = (gameId: GameId) => call<SaveSlot[]>("saves_list", { gameId });
export const savesBackups = (gameId: GameId) => call<SaveBackup[]>("saves_backups", { gameId });
export const savesBackup = (gameId: GameId, note: string | null = null, expectedWorlds?: string[]) =>
  call<SaveBackup>("saves_backup", { gameId, note, expectedWorlds });
export const savesRestore = (gameId: GameId, backupId: string) => call<null>("saves_restore", { gameId, backupId });
export const savesDelete = (gameId: GameId, backupId: string) => call<null>("saves_delete", { gameId, backupId });
export const savesSlots = (gameId: GameId) => call<LogicalSaveSlot[]>("saves_slots", { gameId });
export const savesOldCopies = (gameId: GameId) => call<OldSaveCopies[]>("saves_old_copies", { gameId });
export const savesArchives = (gameId: GameId) => call<SaveArchive[]>("saves_archives", { gameId });
export const savesArchive = (gameId: GameId, path: string, name: string, note: string | null, freeSlot: boolean) =>
  call<ArchiveSlotResult>("saves_archive", { gameId, path, name, note, freeSlot });
export const savesArchiveSlots = (gameId: GameId, archiveId: string) =>
  call<SlotOccupancy[]>("saves_archive_slots", { gameId, archiveId });
export const savesArchiveRestore = (gameId: GameId, archiveId: string, targetSlot: string | null, allowOverwrite: boolean) =>
  call<RestoreArchiveResult>("saves_archive_restore", { gameId, archiveId, targetSlot, allowOverwrite });
export const savesArchiveDelete = (gameId: GameId, archiveId: string) =>
  call<null>("saves_archive_delete", { gameId, archiveId });
export const savesProfileStatus = (gameId: GameId) => call<ProfileSavesStatus>("saves_profile_status", { gameId });
export const savesTransferSummary = (gameId: GameId) =>
  call<TransferSummary>("saves_transfer_summary", { gameId });
export const savesExportTransfer = (gameId: GameId, path: string, scope: TransferScope) =>
  call<TransferExportResult>("saves_export_transfer", { gameId, path, scope });
export const savesInspectTransfer = (gameId: GameId, path: string) =>
  call<TransferInspectResult>("saves_inspect_transfer", { gameId, path });
export const savesImportTransfer = (gameId: GameId, path: string, allowOverwrite: boolean) =>
  call<TransferImportResult>("saves_import_transfer", { gameId, path, allowOverwrite });

export interface WorldVoxelEnvelope {
  displayName?: string | null;
  file: string;
  path: string;
  steamId?: string | null;
  baseCount: number;
  uniqueL6Chunks: number;
  estimatedL6Mib: number;
  exceedsVanilla: boolean;
}
export interface VoxelEnvelopeReport {
  incomplete?: boolean;
  uncheckedWorlds?: string[];
  worlds: WorldVoxelEnvelope[];
  chunkThreshold: number;
  mibThreshold: number;
  minSafeKilnVersion: string;
}
export const savesVoxelEnvelope = (gameId: GameId) =>
  call<VoxelEnvelopeReport>("saves_voxel_envelope", { gameId });


const bytes = (data: Uint8Array | number[]) => (data instanceof Uint8Array ? Array.from(data) : data);
export const editorListSaves = () => call<EditorSaveFile[]>("editor_list_saves");
export const editorFileInfo = (path: string) => call<EditorFileInfo>("editor_file_info", { path });
export const editorReadFile = async (path: string) => {
  const result = await call<ArrayBuffer>("editor_read_file", { path });
  originals.set(path, Array.from(new Uint8Array(result)));
  return result;
};
export const editorZstdDecompress = (data: Uint8Array | number[]) => call<ArrayBuffer>("editor_zstd_decompress", { data: bytes(data) });
export const editorZstdCompress = (data: Uint8Array | number[]) => call<ArrayBuffer>("editor_zstd_compress", { data: bytes(data) });
export const editorGameRunning = () => call<boolean>("editor_game_running");
export const editorBackupFile = (path: string) => call<string>("editor_backup_file", { path });
export const editorWriteSave = (path: string, data: Uint8Array | number[]) => call<null>("editor_write_save", { path, data: bytes(data), expectedSave: originals.get(path) });
export const editorListBackups = (target: string) => call<EditorBackup[]>("editor_list_backups", { target });
export const editorRestoreBackup = (src: string, target: string) => call<null>("editor_restore_backup", { src, target });
export const editorOpenBackups = () => call<null>("editor_open_backups");
export interface EditorStorageSnapshot { character: string; gameId: string; text: string | null; local: boolean }
/** `storage` is the planned `mods["kiln-items"].storage` value only; the backend writes it into the exact sidecar bytes. */
export interface EditorStorageReturn { path: string; gameId: string; expectedSave: number[]; expectedSidecar: string; data: number[]; storage: string; oldWitness: string; newWitness: string }
export const editorStorageRead = (path: string, gameId: string | null = null) => call<EditorStorageSnapshot | null>("editor_storage_read", { path, gameId });
export const editorReturnStorage = (request: EditorStorageReturn) => call<{ backup: string }>("editor_return_storage", { request });
/** The Appearance tab's write: the edited save and Kiln's look layer together. `look` is the layer's new
 *  `mods["kiln-looks"].look` value (null takes it out); the backend splices it into the sidecar's exact bytes (adding the
 *  members it needs; `expectedSidecar` null: the character has no Kiln data yet, a new file is made) and raises its
 *  revision. Refused when the save's look is one the game cannot draw, a new body size is out of range or a new part names
 *  a slot Kiln has no part for. */
export interface EditorLookWrite { path: string; gameId: string; expectedSave: number[]; expectedSidecar: string | null; data: number[]; look: string | null }
export const editorLookWrite = (request: EditorLookWrite) => call<{ backup: string }>("editor_look_write", { request });

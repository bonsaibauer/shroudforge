// Portable export & import of Kiln character/world mod data (and optional full saves) across machines.
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Download, FolderOpen } from "lucide-react";
import { useEffect, useState } from "react";
import * as api from "../api/commands";
import type { TransferScope, TransferSummary } from "../api/commands";
import { invalidateGame, qk } from "../api/hooks";
import { rich, useT } from "../i18n";
import {
  Badge,
  Banner,
  Button,
  Card,
  DropZone,
  EmptyState,
  Field,
  KeyValue,
  Modal,
  Segmented,
  Skeleton,
  TextInput,
  Toggle,
  errorText,
  fmtAgo,
  fmtBytes,
  fmtTime,
  pickPaths,
  toast,
} from "../ui";
import { saveDialog } from "../ui/dialogFolder";

/** Suggested default zip name for portable save transfers (local calendar date). */
export function transferFileName(scope: TransferScope, d = new Date()): string {
  const p = (n: number) => String(n).padStart(2, "0");
  const stamp = `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())}`;
  return scope === "full" ? `kiln-full-saves-${stamp}.zip` : `kiln-mod-data-${stamp}.zip`;
}

function folderOf(filePath: string): string {
  const m = /^([A-Za-z]:)[\\/][^\\/]+$/.exec(filePath);
  if (m) return `${m[1]}\\`;
  return filePath.replace(/[\\/][^\\/]+$/, "");
}

/** Card on SavesPage offering one-click Export and Import for cross-machine transfers & wipe recovery. */
export function SaveTransferCard({
  gameId,
  running,
  onDone,
}: {
  gameId: string;
  running: boolean;
  onDone: () => void;
}) {
  const tr = useT();
  const qc = useQueryClient();
  const summary = useQuery({
    queryKey: qk.saveTransferSummary(gameId),
    queryFn: () => api.savesTransferSummary(gameId),
  });
  const [exportOpen, setExportOpen] = useState(false);
  const [pickingImport, setPickingImport] = useState(false);
  const [importState, setImportState] = useState<{ open: boolean; initialPath: string | null }>({
    open: false,
    initialPath: null,
  });

  const handleOpenImport = async () => {
    if (pickingImport) return;
    setPickingImport(true);
    try {
      if (api.isTauri()) {
        try {
          const picked = await pickPaths({
            multiple: false,
            filters: [{ name: "Zip", extensions: ["zip"] }],
            title: tr("saveTransfer.importDialogTitle"),
            kind: "saveImport",
          });
          if (!picked?.[0]) return;
          setImportState({ open: true, initialPath: picked[0] });
        } catch (e) {
          toast.error(e);
        }
        return;
      }
    } finally {
      setPickingImport(false);
    }
  };

  const refreshAfterTransfer = () => {
    invalidateGame(qc, gameId);
    onDone();
  };

  const d = summary.data;

  return (
    <Card
      title={tr("saveTransfer.title")}
      sub={tr("saveTransfer.sub")}
      data-testid="save-transfer-card"
      actions={
        <div className="k-row" style={{ gap: 6 }}>
          <Button
            size="s"
            icon={<Download />}
            disabled={running}
            title={running ? tr("saveArchives.closeGame") : undefined}
            onClick={() => setExportOpen(true)}
            data-testid="save-transfer-export-btn"
          >
            {tr("saveTransfer.exportAction")}
          </Button>
          <Button
            size="s"
            icon={<FolderOpen />}
            disabled={running || pickingImport}
            title={running ? tr("saveArchives.closeGame") : undefined}
            onClick={() => void handleOpenImport()}
            data-testid="save-transfer-import-btn"
          >
            {tr("saveTransfer.importAction")}
          </Button>
        </div>
      }
    >
      {summary.error ? (
        <EmptyState title={tr("saves.unavailable")} hint={errorText(summary.error)} />
      ) : summary.isLoading ? (
        <Skeleton lines={2} />
      ) : d ? (
        <div className="k-stack" style={{ gap: 6, minWidth: 0 }} data-testid="save-transfer-summary">
          <div className="k-row" style={{ gap: 8, flexWrap: "wrap", alignItems: "center", minWidth: 0 }}>
            <span>
              {tr("saveTransfer.summaryLine", {
                chars: d.characterDataFiles,
                worlds: d.worldDataFiles,
                saves: d.vanillaSaveFiles,
              })}
            </span>
            {d.profile && (
              <span
                className="k-badge k-tone-idle"
                title={tr("saveTransfer.activeProfileBadge", { name: d.profile.name })}
                style={{ maxWidth: "100%", minWidth: 0 }}
              >
                <span className="k-ellipsis">{tr("saveTransfer.activeProfileBadge", { name: d.profile.name })}</span>
              </span>
            )}
            {d.steamCloud && <Badge tone="idle">{tr("saves.steamCloudBadge")}</Badge>}
          </div>
          <p className="k-hint" style={{ margin: 0 }}>
            {tr("saveTransfer.cloudHint")}
          </p>
        </div>
      ) : null}

      <ExportTransferModal
        open={exportOpen}
        onClose={() => setExportOpen(false)}
        gameId={gameId}
        running={running}
        summary={d ?? null}
        onDone={refreshAfterTransfer}
      />
      <ImportTransferModal
        open={importState.open}
        onClose={() => setImportState({ open: false, initialPath: null })}
        gameId={gameId}
        initialPath={importState.initialPath}
        running={running}
        onDone={refreshAfterTransfer}
      />
    </Card>
  );
}

/** Modal to pick Kiln-data-only (default) vs Full-save bundle and export to a portable .zip. */
export function ExportTransferModal({
  open,
  onClose,
  gameId,
  running,
  summary,
  onDone,
}: {
  open: boolean;
  onClose: () => void;
  gameId: string;
  running: boolean;
  summary: TransferSummary | null;
  onDone: () => void;
}) {
  const tr = useT();
  const [scope, setScope] = useState<TransferScope>("kiln-only");

  useEffect(() => {
    if (open) setScope("kiln-only");
  }, [open]);

  const charFiles = summary?.characterDataFiles ?? 0;
  const charBytes = summary?.characterDataBytes ?? 0;
  const worldFiles = summary?.worldDataFiles ?? 0;
  const worldBytes = summary?.worldDataBytes ?? 0;
  const saveFiles = summary?.vanillaSaveFiles ?? 0;
  const saveBytes = summary?.vanillaSaveBytes ?? 0;

  const totalFiles = scope === "full" ? charFiles + worldFiles + saveFiles : charFiles + worldFiles;
  const totalBytes = scope === "full" ? charBytes + worldBytes + saveBytes : charBytes + worldBytes;

  const exportMut = useMutation({
    mutationFn: async () => {
      const fileName = transferFileName(scope);
      const chosen = api.isTauri()
        ? await saveDialog({
            kind: "saveExport",
            title: tr("saveTransfer.exportDialogTitle"),
            fileName,
            filters: [{ name: "Zip", extensions: ["zip"] }],
          })
        : fileName;
      if (!chosen) return null;
      return api.savesExportTransfer(gameId, chosen, scope);
    },
    onSuccess: (res) => {
      if (!res) return;
      const dir = folderOf(res.path);
      toast.ok(
        tr("saveTransfer.exportedToast", { count: res.files }),
        `${res.path} (${fmtBytes(res.archiveBytes)})`,
        dir && dir !== res.path
          ? {
              actions: [
                {
                  label: tr("crucible.save.openFolder"),
                  onClick: () => void api.appOpenPath(dir).catch((e) => toast.error(e)),
                },
              ],
            }
          : undefined,
      );
      onDone();
      onClose();
    },
    onError: (e) => toast.error(e),
  });

  return (
    <Modal
      open={open}
      onClose={onClose}
      locked={exportMut.isPending}
      title={tr("saveTransfer.exportTitle")}
      width={560}
      footer={
        <>
          <Button variant="ghost" disabled={exportMut.isPending} onClick={onClose}>
            {tr("common.cancel")}
          </Button>
          <Button
            variant="primary"
            data-autofocus={!running && !!summary && totalFiles > 0 ? "" : undefined}
            loading={exportMut.isPending}
            disabled={running || !summary || totalFiles === 0}
            title={running ? tr("saveArchives.closeGame") : undefined}
            onClick={() => exportMut.mutate()}
            data-testid="save-transfer-export-submit"
          >
            {tr("saveTransfer.exportSubmit")}
          </Button>
        </>
      }
    >
      <div className="k-stack" style={{ gap: 14 }}>
        {running && <Banner tone="warn">{tr("saves.runningSaves")}</Banner>}
        <Field
          label={tr("saveTransfer.scopeLabel")}
          hint={scope === "kiln-only" ? tr("saveTransfer.scopeKilnHint") : tr("saveTransfer.scopeFullHint")}
        >
          <Segmented
            aria-label={tr("saveTransfer.scopeLabel")}
            value={scope}
            onChange={setScope}
            options={[
              { id: "kiln-only", label: tr("saveTransfer.scopeKiln") },
              { id: "full", label: tr("saveTransfer.scopeFull") },
            ]}
          />
        </Field>
        {!summary ? (
          <Skeleton lines={3} />
        ) : (
          <>
            <KeyValue
              rows={[
                [
                  tr("saveTransfer.charDataLabel"),
                  `${tr("saves.fileCount", { count: charFiles })} (${fmtBytes(charBytes)})`,
                ],
                [
                  tr("saveTransfer.worldDataLabel"),
                  `${tr("saves.fileCount", { count: worldFiles })} (${fmtBytes(worldBytes)})`,
                ],
                scope === "full" && [
                  tr("saveTransfer.vanillaSavesLabel"),
                  `${tr("saves.fileCount", { count: saveFiles })} (${fmtBytes(saveBytes)})`,
                ],
                summary.profile && [
                  tr("saveTransfer.profileLabel"),
                  summary.profile.isolatedSaves
                    ? `${summary.profile.name} (${tr("profileSaves.modeIsolated")})`
                    : summary.profile.name,
                ],
                [
                  tr("saveTransfer.totalLabel"),
                  `${tr("saves.fileCount", { count: totalFiles })} (${fmtBytes(totalBytes)})`,
                ],
              ]}
            />
            {totalFiles === 0 && (
              <div data-testid="save-transfer-empty-warn">
                <Banner tone="info">{tr("saveTransfer.nothingToExport")}</Banner>
              </div>
            )}
          </>
        )}
      </div>
    </Modal>
  );
}

/** Modal that runs dry-run inspection on a selected .zip archive and requires confirmation before overwriting files. */
export function ImportTransferModal({
  open,
  onClose,
  gameId,
  initialPath,
  running,
  onDone,
}: {
  open: boolean;
  onClose: () => void;
  gameId: string;
  initialPath: string | null;
  running: boolean;
  onDone: () => void;
}) {
  const tr = useT();
  const [path, setPath] = useState(initialPath ?? "");
  const [draftPath, setDraftPath] = useState(initialPath ?? "");
  const [confirmOverwrite, setConfirmOverwrite] = useState(false);
  const [picking, setPicking] = useState(false);

  useEffect(() => {
    if (open) {
      const next = initialPath ?? "";
      setPath(next);
      setDraftPath(next);
      setConfirmOverwrite(false);
    }
  }, [open, initialPath]);

  const inspectQ = useQuery({
    queryKey: ["saves_inspect_transfer", gameId, path],
    queryFn: () => api.savesInspectTransfer(gameId, path),
    enabled: open && !!path.trim(),
    retry: false,
    staleTime: 0,
    gcTime: 0,
  });

  const selectPath = (next: string) => {
    const trimmed = next.trim();
    if (!trimmed) return;
    setDraftPath(trimmed);
    setConfirmOverwrite(false);
    if (trimmed === path) {
      void inspectQ.refetch();
    } else {
      setPath(trimmed);
    }
  };

  const chooseFile = async () => {
    if (picking) return;
    setPicking(true);
    try {
      if (api.isTauri()) {
        try {
          const picked = await pickPaths({
            multiple: false,
            filters: [{ name: "Zip", extensions: ["zip"] }],
            title: tr("saveTransfer.importDialogTitle"),
            kind: "saveImport",
          });
          if (picked?.[0]) selectPath(picked[0]);
        } catch (e) {
          toast.error(e);
        }
        return;
      }
    } finally {
      setPicking(false);
    }
  };

  const inspect = inspectQ.data;
  const needsOverwriteConfirm = !!inspect && inspect.overwriteCount > 0 && !confirmOverwrite;

  const importMut = useMutation({
    mutationFn: () =>
      api.savesImportTransfer(gameId, path, inspect && inspect.overwriteCount > 0 ? confirmOverwrite : false),
    onSuccess: (res) => {
      toast.ok(
        tr("saveTransfer.importedToast", { count: res.importedFiles }),
        res.backupId
          ? tr("saveTransfer.importedBackupDetail", { backupId: res.backupId })
          : res.steamCloudWarning
            ? tr("saveArchives.archivedCloudDetail")
            : undefined,
      );
      onDone();
      onClose();
    },
    onError: (e) => {
      toast.error(e);
      if (e && typeof e === "object" && "code" in e && e.code === "conflict") {
        setConfirmOverwrite(false);
        void inspectQ.refetch();
      }
    },
  });

  const blocked =
    running ||
    !path.trim() ||
    inspectQ.isFetching ||
    !!inspectQ.error ||
    !inspect ||
    needsOverwriteConfirm;

  return (
    <Modal
      open={open}
      onClose={onClose}
      locked={importMut.isPending}
      title={tr("saveTransfer.importTitle")}
      width={580}
      footer={
        <>
          <Button variant="ghost" disabled={importMut.isPending} onClick={onClose}>
            {tr("common.cancel")}
          </Button>
          <Button
            variant="primary"
            loading={importMut.isPending}
            disabled={blocked}
            title={running ? tr("saveArchives.closeGame") : undefined}
            onClick={() => importMut.mutate()}
            data-testid="save-transfer-import-submit"
          >
            {tr("saveTransfer.importSubmit")}
          </Button>
        </>
      }
    >
      <div className="k-stack" style={{ gap: 14 }}>
        {running && <Banner tone="warn">{tr("saves.runningSaves")}</Banner>}

        {path ? (
          <div className="k-row-between" style={{ gap: 8, flexWrap: "wrap" }}>
            <span className="k-mono k-ellipsis" title={path} style={{ flex: 1, minWidth: 0 }}>
              {path}
            </span>
            {api.isTauri() ? (
              <Button
                size="s"
                variant="ghost"
                disabled={importMut.isPending || picking}
                onClick={() => void chooseFile()}
                data-testid="save-transfer-pick-another"
              >
                {tr("saveTransfer.chooseAnother")}
              </Button>
            ) : (
              <Button
                size="s"
                variant="ghost"
                disabled={importMut.isPending}
                onClick={() => {
                  setPath("");
                  setConfirmOverwrite(false);
                }}
                data-testid="save-transfer-pick-another"
              >
                {tr("saveTransfer.chooseAnother")}
              </Button>
            )}
          </div>
        ) : (
          <div className="k-stack" style={{ gap: 10 }}>
            <DropZone
              variant="row"
              title={tr("saveTransfer.dropTitle")}
              hint={tr("saveTransfer.dropHint")}
              pick={{
                multiple: false,
                filters: [{ name: "Zip", extensions: ["zip"] }],
                title: tr("saveTransfer.importDialogTitle"),
                kind: "saveImport",
              }}
              onPaths={(paths) => {
                if (paths[0]) selectPath(paths[0]);
              }}
            />
            {!api.isTauri() && (
              <Field label={tr("saveTransfer.archivePathLabel")} htmlFor="save-transfer-path-input">
                <div className="k-input-group">
                  <TextInput
                    id="save-transfer-path-input"
                    data-autofocus
                    mono
                    value={draftPath}
                    onChange={(e) => setDraftPath(e.target.value)}
                    placeholder="kiln-mod-data.zip"
                    onKeyDown={(e) => {
                      if (e.key === "Enter" && draftPath.trim()) selectPath(draftPath);
                    }}
                  />
                  <Button
                    disabled={!draftPath.trim()}
                    onClick={() => selectPath(draftPath)}
                    data-testid="save-transfer-inspect-btn"
                  >
                    {tr("saveTransfer.inspectAction")}
                  </Button>
                </div>
              </Field>
            )}
          </div>
        )}

        {path && inspectQ.isFetching && (
          <div data-testid="save-transfer-inspecting">
            <Skeleton lines={4} />
          </div>
        )}

        {path && !inspectQ.isFetching && inspectQ.error && (
          <div data-testid="save-transfer-inspect-error">
            <Banner tone="err" title={tr("saveTransfer.inspectRefusedTitle")}>
              {errorText(inspectQ.error)}
            </Banner>
          </div>
        )}

        {inspect && !inspectQ.isFetching && (
          <div className="k-stack" style={{ gap: 12 }} data-testid="save-transfer-preview">
            {inspect.crossPlatform && (
              <Banner tone="info">
                {tr("saveTransfer.crossPlatformHint", { os: inspect.sourceOs })}
              </Banner>
            )}
            <KeyValue
              rows={[
                [
                  tr("saveTransfer.scopeLabel"),
                  <Badge tone={inspect.scope === "full" ? "ember" : "idle"}>
                    {inspect.scope === "full" ? tr("saveTransfer.scopeFull") : tr("saveTransfer.scopeKiln")}
                  </Badge>,
                ],
                [tr("saveTransfer.formatLabel"), `v${inspect.format}`],
                [tr("saveTransfer.sourceOsLabel"), `${inspect.sourceOs} (${inspect.sourcePlatform})`],
                [
                  tr("saveTransfer.exportedAtLabel"),
                  <span title={fmtTime(inspect.created)}>{fmtAgo(inspect.created)}</span>,
                ],
                inspect.profile && [
                  tr("saveTransfer.profileLabel"),
                  inspect.profile.isolatedSaves
                    ? `${inspect.profile.name} (${tr("profileSaves.modeIsolated")})`
                    : inspect.profile.name,
                ],
                [
                  tr("saveTransfer.contentsLabel"),
                  tr("saveTransfer.previewContents", {
                    chars: inspect.characterDataFiles,
                    worlds: inspect.worldDataFiles,
                    saves: inspect.vanillaSaveFiles,
                    total: inspect.totalFiles,
                    size: fmtBytes(inspect.totalBytes),
                  }),
                ],
              ]}
            />

            {inspect.overwriteCount > 0 ? (
              <div className="k-stack" style={{ gap: 8 }} data-testid="save-transfer-overwrite-section">
                <Banner tone="warn" title={tr("saveTransfer.overwriteTitle", { count: inspect.overwriteCount })}>
                  {tr("saveTransfer.overwriteHint")}
                </Banner>
                <div
                  className="k-stack"
                  style={{
                    gap: 2,
                    maxHeight: 132,
                    overflow: "auto",
                    padding: "8px 10px",
                    borderRadius: "var(--k-radius-s)",
                    background: "var(--k-bg-1)",
                  }}
                  data-testid="save-transfer-overwrite-list"
                >
                  {inspect.overwriteFiles.map((f) => (
                    <div key={f} className="k-mono" style={{ fontSize: 13 }}>
                      {f}
                    </div>
                  ))}
                </div>
                <Toggle
                  checked={confirmOverwrite}
                  onChange={setConfirmOverwrite}
                  label={tr("saveTransfer.overwriteConfirm")}
                />
              </div>
            ) : (
              <div data-testid="save-transfer-clean-banner">
                <Banner tone="ok">{tr("saveTransfer.cleanImportHint")}</Banner>
              </div>
            )}

            {inspect.steamCloudWarning && (
              <Banner tone="info">
                {rich("saveArchives.restoreSteamCloud", { local: <b>{tr("saveBackups.local")}</b> })}
              </Banner>
            )}
          </div>
        )}
      </div>
    </Modal>
  );
}

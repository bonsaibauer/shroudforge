// Per-profile worlds & characters status/modal + Save archiving, free-slot & slot-remapping restore UI.
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Archive, FolderSync, MoreHorizontal, RotateCcw, ShieldAlert, Trash2 } from "lucide-react";
import { useEffect, useState } from "react";
import * as api from "../api/commands";
import type {
  ArchiveKind,
  LogicalSaveSlot,
  SaveArchive,
  SlotFormat,
  SlotOccupancy,
} from "../api/commands";
import { invalidateGame, qk, useGameStatus } from "../api/hooks";
import { rich, t, useT } from "../i18n";
import {
  Badge,
  Banner,
  Button,
  Card,
  ConfirmDanger,
  EmptyState,
  Field,
  Menu,
  Modal,
  Segmented,
  Select,
  Table,
  TextInput,
  Toggle,
  errorText,
  fmtAgo,
  fmtBytes,
  fmtTime,
  toast,
  type Column,
} from "../ui";

/** Zero-height invisible mirror of a table row's action controls (small button + menu trigger) so `width: "max-content"`
 *  keeps `.k-table-head` and `.k-table-row` tracks identically sized across all 11 locales without overlapping Size. */
export function ActionColumnSpacer({ label }: { label: string }) {
  return (
    <span
      className="k-row"
      aria-hidden="true"
      style={{
        visibility: "hidden",
        height: 0,
        overflow: "hidden",
        pointerEvents: "none",
        justifyContent: "flex-end",
        gap: 4,
        flexWrap: "nowrap",
        whiteSpace: "nowrap",
        fontFamily: "var(--k-font-ui)",
        fontWeight: 400,
        letterSpacing: "normal",
      }}
    >
      <span className="k-btn k-btn-s" style={{ minHeight: 0, flex: "none" }}>{label}</span>
      <span className="k-btn k-btn-ghost k-btn-icon" style={{ minHeight: 0, flex: "none" }} />
    </span>
  );
}

/** Formats a slot identifier cleanly for UI display. */
export function formatSlotLabel(
  kind: ArchiveKind,
  format: SlotFormat,
  slotKey: string,
  slotIndex?: number | null,
): string {
  if (format === "ksd" && slotIndex !== null && slotIndex !== undefined) {
    return kind === "world"
      ? t("saveArchives.slotWorld", { n: slotIndex + 1 })
      : t("saveArchives.slotCharacter", { n: slotIndex + 1 });
  }
  if (format === "legacy-hex") {
    return slotIndex !== null && slotIndex !== undefined
      ? t("saveArchives.slotLegacyWorld", { n: slotIndex + 1, id: slotKey })
      : slotKey;
  }
  if (format === "legacy-characters") {
    return t("saveArchives.slotLegacyCharacters");
  }
  return slotKey;
}

/** Prominent warning shown before freeing a slot inside Steam Cloud (`userdata/<id>/1203620/remote`). */
export function SteamCloudFreeWarning() {
  const tr = useT();
  return (
    <div data-testid="steam-cloud-free-warning">
      <Banner tone="warn" title={tr("saveArchives.steamCloudFreeTitle")}>
        {tr("saveArchives.steamCloudFreeWarning")}
      </Banner>
    </div>
  );
}

/** Status summary of whether the active profile uses shared saves or its own isolated worlds & characters. */
/** Modal for archiving a world or character slot, with optional verified free-slot removal & Steam Cloud warning. */
export function ArchiveSlotModal({
  open,
  onClose,
  gameId,
  slot,
  defaultFreeSlot,
  running,
  onDone,
}: {
  open: boolean;
  onClose: () => void;
  gameId: string;
  slot: LogicalSaveSlot | null;
  defaultFreeSlot: boolean;
  running: boolean;
  onDone: () => void;
}) {
  const tr = useT();
  const [name, setName] = useState("");
  const [note, setNote] = useState("");
  const [freeSlot, setFreeSlot] = useState(defaultFreeSlot);

  useEffect(() => {
    if (open && slot) {
      const slotLbl = formatSlotLabel(slot.kind, slot.format, slot.slotKey, slot.slotIndex);
      setName(slot.displayName ? `${slot.displayName} (${slotLbl})` : slotLbl);
      setNote("");
      setFreeSlot(defaultFreeSlot);
    }
  }, [open, slot, defaultFreeSlot]);

  const m = useMutation({
    mutationFn: () => api.savesArchive(gameId, slot!.primaryPath, name.trim(), note.trim() || null, freeSlot),
    onSuccess: (res) => {
      toast.ok(
        res.freedFiles.length > 0
          ? tr("saveArchives.archivedFreedToast", { name: res.archive.name })
          : tr("saveArchives.archivedToast", { name: res.archive.name }),
        res.steamCloudWarning && res.freedFiles.length > 0 ? tr("saveArchives.archivedCloudDetail") : undefined,
      );
      onDone();
      onClose();
    },
    onError: (e) => toast.error(e),
  });

  if (!slot) return null;
  const slotLbl = formatSlotLabel(slot.kind, slot.format, slot.slotKey, slot.slotIndex);
  const blocked = !name.trim() || (freeSlot && running);

  return (
    <Modal
      open={open}
      onClose={onClose}
      locked={m.isPending}
      title={tr("saveArchives.archiveTitle", { slot: slotLbl })}
      width={540}
      footer={
        <>
          <Button variant="ghost" disabled={m.isPending} onClick={onClose}>
            {tr("common.cancel")}
          </Button>
          <Button
            variant="primary"
            loading={m.isPending}
            disabled={blocked}
            title={freeSlot && running ? tr("saveArchives.closeGame") : undefined}
            onClick={() => m.mutate()}
          >
            {freeSlot ? tr("saveArchives.freeSlotAction") : tr("saveArchives.archiveAction")}
          </Button>
        </>
      }
    >
      <div className="k-stack" style={{ gap: 14 }}>
        <Field label={tr("saveArchives.archiveName")} htmlFor="arch-name">
          <TextInput
            id="arch-name"
            data-autofocus
            value={name}
            onChange={(e) => setName(e.target.value)}
            placeholder={tr("saveArchives.archiveNamePlaceholder")}
          />
        </Field>
        <Field label={tr("saveArchives.archiveNote")} hint={tr("saveBackups.optional")} htmlFor="arch-note">
          <TextInput
            id="arch-note"
            value={note}
            onChange={(e) => setNote(e.target.value)}
            placeholder={tr("saveArchives.archiveNotePlaceholder")}
          />
        </Field>
        <Toggle
          checked={freeSlot}
          onChange={setFreeSlot}
          label={tr("saveArchives.freeSlotToggle")}
          hint={tr("saveArchives.freeSlotHint")}
        />
        {freeSlot && running && <Banner tone="warn">{tr("saves.runningSaves")}</Banner>}
        {freeSlot && slot.steamCloud && <SteamCloudFreeWarning />}
      </div>
    </Modal>
  );
}

/** Query options for `RestoreArchiveModal`: always refetch on mount and drop cache once closed. */
export function restoreArchiveSlotsOptions(gameId: string, archiveId: string, enabled: boolean) {
  return {
    queryKey: qk.saveArchiveSlots(gameId, archiveId),
    queryFn: () => api.savesArchiveSlots(gameId, archiveId),
    enabled,
    staleTime: 0,
    gcTime: 0,
    refetchOnMount: "always" as const,
  };
}

export interface RestoreSlotsSnapshot {
  data?: SlotOccupancy[];
  error: unknown;
  isSuccess: boolean;
  isFetching: boolean;
  isPlaceholderData: boolean;
}

function deriveRestoreSlots(slots: RestoreSlotsSnapshot, selected: string) {
  const freshSlots = !slots.error && slots.isSuccess && !slots.isFetching && !slots.isPlaceholderData;
  const options = freshSlots ? (slots.data ?? []) : [];
  const recommended = options.find((o) => o.recommended)?.slotKey ?? options[0]?.slotKey ?? "";
  const effectiveSelected = options.some((o) => o.slotKey === selected) ? selected : recommended;
  const currentOpt: SlotOccupancy | undefined = freshSlots ? options.find((o) => o.slotKey === effectiveSelected) : undefined;
  return { freshSlots, options, effectiveSelected, currentOpt };
}

/** Pure view of `RestoreArchiveModal` so unit tests can drive real QueryObserver state snapshots directly. */
export function RestoreArchiveModalView({
  open,
  onClose,
  archive,
  running,
  slots,
  selected,
  onSelect,
  confirmOverwrite,
  onConfirmOverwrite,
  pending,
  onRestore,
}: {
  open: boolean;
  onClose: () => void;
  archive: SaveArchive | null;
  running: boolean;
  slots: RestoreSlotsSnapshot;
  selected: string;
  onSelect: (slotKey: string) => void;
  confirmOverwrite: boolean;
  onConfirmOverwrite: (confirmed: boolean) => void;
  pending: boolean;
  onRestore: () => void;
}) {
  const tr = useT();
  if (!archive) return null;

  const { freshSlots, options, effectiveSelected, currentOpt } = deriveRestoreSlots(slots, selected);
  // an old copy has one place to go back to, its `migrated` folder: no slot to pick, and nothing there is replaced
  const oldCopy = !!archive.fromOldCopies;
  const allOccupied = !oldCopy && freshSlots && options.length > 0 && options.every((o) => o.occupied);
  const needsOverwriteConfirm = !!currentOpt?.occupied && (oldCopy || !confirmOverwrite);
  const blocked = running || !freshSlots || !effectiveSelected || needsOverwriteConfirm;

  return (
    <Modal
      open={open}
      onClose={onClose}
      locked={pending}
      title={tr("saveArchives.restoreTitle", { name: archive.name })}
      width={540}
      footer={
        <>
          <Button variant="ghost" disabled={pending} onClick={onClose}>
            {tr("common.cancel")}
          </Button>
          <Button
            variant="primary"
            loading={pending}
            disabled={blocked}
            title={running ? tr("saveArchives.closeGame") : undefined}
            onClick={onRestore}
          >
            {tr("saveArchives.restore")}
          </Button>
        </>
      }
    >
      <div className="k-stack" style={{ gap: 14 }}>
        {running && <Banner tone="warn">{tr("saves.runningSaves")}</Banner>}
        {slots.error ? (
          <EmptyState title={tr("saveArchives.unavailable")} hint={errorText(slots.error)} />
        ) : oldCopy ? (
          currentOpt?.occupied ? (
            <Banner tone="warn">
              {tr("saveArchives.oldCopyExists", { folder: archive.sourceSubdir ?? "", file: currentOpt.existingFile ?? currentOpt.file })}
            </Banner>
          ) : (
            <Banner tone="info">{tr("saveArchives.oldCopyRestoreNote", { folder: archive.sourceSubdir ?? "" })}</Banner>
          )
        ) : (
          <Field label={tr("saveArchives.restoreSlot")} htmlFor="restore-slot">
            <Select
              id="restore-slot"
              aria-label={tr("saveArchives.restoreSlot")}
              disabled={!freshSlots}
              value={effectiveSelected}
              onChange={(v) => {
                onSelect(v);
                onConfirmOverwrite(false);
              }}
              options={options.map((o) => {
                const slotLbl = formatSlotLabel(archive.kind, archive.slotFormat, o.slotKey, o.slotIndex);
                const label = o.occupied
                  ? tr("saveArchives.restoreSlotOccupied", { slot: slotLbl, file: o.existingFile ?? o.file })
                  : o.isOriginal
                    ? tr("saveArchives.restoreSlotOriginalFree", { slot: slotLbl })
                    : tr("saveArchives.restoreSlotFree", { slot: slotLbl });
                return { value: o.slotKey, label };
              })}
            />
          </Field>
        )}
        {allOccupied && <Banner tone="warn">{tr("saveArchives.restoreAllFull")}</Banner>}
        {!oldCopy && currentOpt?.occupied && (
          <div className="k-stack" style={{ gap: 10 }}>
            <Banner tone="warn">
              {tr("saveArchives.restoreOccupiedBanner", { file: currentOpt.existingFile ?? currentOpt.file })}
            </Banner>
            <Toggle
              checked={confirmOverwrite}
              disabled={!freshSlots}
              onChange={onConfirmOverwrite}
              label={tr("saveArchives.restoreOverwriteConfirm")}
            />
          </div>
        )}
        {(currentOpt?.steamCloud || archive.steamId) && (
          <Banner tone="info">
            {rich("saveArchives.restoreSteamCloud", { local: <b>{tr("saveBackups.local")}</b> })}
          </Banner>
        )}
      </div>
    </Modal>
  );
}

/** Modal to restore an archived world or character into an auto-picked free slot or a chosen slot. */
export function RestoreArchiveModal({
  open,
  onClose,
  gameId,
  archive,
  running,
  onDone,
}: {
  open: boolean;
  onClose: () => void;
  gameId: string;
  archive: SaveArchive | null;
  running: boolean;
  onDone: () => void;
}) {
  const tr = useT();
  const q = useQuery(restoreArchiveSlotsOptions(gameId, archive?.id ?? "", open && !!archive));

  const [selected, setSelected] = useState<string>("");
  const [confirmOverwrite, setConfirmOverwrite] = useState(false);

  const { freshSlots, options, effectiveSelected, currentOpt } = deriveRestoreSlots(q, selected);

  useEffect(() => {
    setSelected("");
    setConfirmOverwrite(false);
  }, [open, archive?.id]);

  useEffect(() => {
    if (!freshSlots) {
      setConfirmOverwrite(false);
      if (q.data === undefined) setSelected("");
      return;
    }
    if (effectiveSelected && selected !== effectiveSelected) {
      setSelected(effectiveSelected);
    }
  }, [freshSlots, q.data, effectiveSelected, selected]);

  const restore = useMutation({
    mutationFn: () =>
      api.savesArchiveRestore(
        gameId,
        archive!.id,
        effectiveSelected || null,
        currentOpt?.occupied ? confirmOverwrite : false,
      ),
    onSuccess: (res) => {
      const idx = options.find((o) => o.slotKey === res.restoredSlot)?.slotIndex ?? null;
      const lbl = formatSlotLabel(archive!.kind, archive!.slotFormat, res.restoredSlot, idx);
      toast.ok(
        tr("saveArchives.restoredToast", { name: archive!.name, slot: archive!.fromOldCopies ? archive!.sourceSubdir ?? lbl : lbl }),
        res.steamCloudWarning ? tr("saveArchives.archivedCloudDetail") : undefined,
      );
      onDone();
      onClose();
    },
    onError: (e) => toast.error(e),
  });

  return (
    <RestoreArchiveModalView
      open={open}
      onClose={onClose}
      archive={archive}
      running={running}
      slots={q}
      selected={selected}
      onSelect={setSelected}
      confirmOverwrite={confirmOverwrite}
      onConfirmOverwrite={setConfirmOverwrite}
      pending={restore.isPending}
      onRestore={() => restore.mutate()}
    />
  );
}

/** Card listing archived worlds & characters with Restore (slot-picker) and Delete actions. */
export function SaveArchivesCard({ gameId }: { gameId: string }) {
  const tr = useT();
  const qc = useQueryClient();
  const status = useGameStatus(gameId);
  const q = useQuery({
    queryKey: qk.saveArchives(gameId),
    queryFn: () => api.savesArchives(gameId),
  });
  const [restoring, setRestoring] = useState<SaveArchive | null>(null);
  const [deleting, setDeleting] = useState<SaveArchive | null>(null);
  const running = !!status.data?.running;

  const refresh = () => {
    qc.invalidateQueries({ queryKey: qk.saveArchives(gameId) });
    qc.invalidateQueries({ queryKey: qk.saveSlots(gameId) });
    qc.invalidateQueries({ queryKey: qk.saves(gameId) });
    qc.invalidateQueries({ queryKey: qk.saveTransferSummary(gameId) });
    qc.invalidateQueries({ queryKey: qk.voxelEnvelope(gameId) });
    qc.invalidateQueries({ queryKey: qk.backups(gameId) });
    void qc.resetQueries({ queryKey: qk.saveArchiveSlots(gameId) });
  };

  const cols: Column<SaveArchive>[] = [
    {
      key: "name",
      header: tr("saveArchives.col.name"),
      width: "minmax(0, 1.5fr)",
      render: (a) => (
        <span className="k-row" style={{ gap: 6, minWidth: 0 }}>
          <span className="k-ellipsis" style={{ fontWeight: 500 }}>{a.name}</span>
          {a.hasKilnData && <Badge tone="idle">{tr("saves.kilnDataBadge")}</Badge>}
          {a.note && <span className="k-muted k-ellipsis">{a.note}</span>}
        </span>
      ),
    },
    {
      key: "kind",
      header: tr("saveArchives.col.kind"),
      width: "110px",
      render: (a) => (
        <Badge tone={a.kind === "character" ? "ember" : "idle"}>
          {a.kind === "character" ? tr("saves.kind.character") : tr("saves.kind.world")}
        </Badge>
      ),
    },
    {
      key: "slot",
      header: tr("saveArchives.col.originalSlot"),
      width: "minmax(0, 1fr)",
      render: (a) => {
        const live = formatSlotLabel(a.kind, a.slotFormat, a.originalSlot, a.originalSlotIndex);
        const slotLbl = a.fromOldCopies ? tr("saveArchives.oldCopySlot", { slot: live }) : live;
        return (
          <span className="k-mono k-muted k-ellipsis" title={slotLbl}>
            {slotLbl}
          </span>
        );
      },
    },
    {
      key: "created",
      header: tr("saveArchives.col.archived"),
      width: "120px",
      sort: (a, b) => a.created.localeCompare(b.created),
      render: (a) => <span title={fmtTime(a.created)}>{fmtAgo(a.created)}</span>,
    },
    {
      key: "bytes",
      header: tr("saveArchives.col.size"),
      width: "90px",
      align: "right",
      render: (a) => (
        <span className="k-num" title={tr("saves.fileCount", { count: a.files })}>
          {fmtBytes(a.bytes)}
        </span>
      ),
    },
    {
      key: "act",
      header: <ActionColumnSpacer label={tr("saveArchives.restore")} />,
      width: "max-content",
      align: "right",
      render: (a) => (
        <span className="k-row" style={{ justifyContent: "flex-end", gap: 4, flexWrap: "nowrap", whiteSpace: "nowrap" }}>
          <Button
            size="s"
            icon={<RotateCcw />}
            disabled={running}
            title={running ? tr("saveArchives.closeGame") : undefined}
            onClick={() => setRestoring(a)}
          >
            {tr("saveArchives.restore")}
          </Button>
          <Menu
            label={tr("saveArchives.more", { name: a.name })}
            icon={<MoreHorizontal />}
            items={[
              {
                label: tr("common.delete"),
                icon: <Trash2 />,
                danger: true,
                onSelect: () => setDeleting(a),
              },
            ]}
          />
        </span>
      ),
    },
  ];

  return (
    <Card flush title={tr("saveArchives.title")} sub={tr("saveArchives.sub")}>
      {q.error ? (
        <EmptyState title={tr("saveArchives.unavailable")} hint={errorText(q.error)} />
      ) : (
        <Table
          aria-label={tr("saveArchives.label")}
          columns={cols}
          rows={q.data ?? []}
          rowKey={(a) => a.id}
          rowHeight={46}
          empty={<EmptyState framed icon={<Archive />} title={tr("saveArchives.none")} hint={tr("saveArchives.noneHint")} />}
        />
      )}
      <RestoreArchiveModal
        open={!!restoring}
        onClose={() => setRestoring(null)}
        gameId={gameId}
        archive={restoring}
        running={running}
        onDone={refresh}
      />
      <ConfirmDanger
        open={!!deleting}
        onClose={() => setDeleting(null)}
        title={tr("saveArchives.deleteAsk", { name: deleting?.name ?? "" })}
        message={tr("saveArchives.deleteMessage")}
        word={tr("common.confirmWord.delete")}
        action={tr("common.delete")}
        onConfirm={async () => {
          try {
            await api.savesArchiveDelete(gameId, deleting!.id);
            toast.ok(tr("saveArchives.deletedToast"));
            refresh();
          } catch (e) {
            toast.error(e);
            throw e;
          }
        }}
      />
    </Card>
  );
}

/** Small icon re-export convenience for SavesPage banners if needed. */
export { ShieldAlert };

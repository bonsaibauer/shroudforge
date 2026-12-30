// Save backups of a game: list, manual backup, restore (refused while the game runs), delete.
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Archive, MoreHorizontal, RotateCcw, Save, Trash2 } from "lucide-react";
import { useRef, useState } from "react";
import * as api from "../api/commands";
import type { SaveBackup } from "../api/commands";
import { qk, useGameStatus } from "../api/hooks";
import { rich, t, useT } from "../i18n";
import { Badge, Banner, Button, Card, ConfirmDanger, EmptyState, Field, Menu, Modal, Table, TextInput, fmtAgo, fmtBytes, fmtTime, errorText, toast, type Column } from "../ui";
import { ActionColumnSpacer } from "./SaveArchives";

/** Why a backup was made, in words: (0.2.0-dev.32.8) one before a start without Kiln's mods says so, and so does one
 *  before an unverified start whose question may start it without them; (0.2.0-dev.32.14) one Kiln made itself at a new
 *  game version's first start (in the game folder, whoever started the game) says that; (0.2.0-dev.33.23) so does one it
 *  made because a world was about to lose things from mods. */
export function backupReasonText(b: Pick<SaveBackup, "reason" | "withoutMods" | "newBuild" | "missingContent">): string {
  if (b.reason === "launch" && b.missingContent) return t("saveBackups.reason.missingContent");
  if (b.reason === "launch" && b.newBuild) return t("saveBackups.reason.newBuild");
  if (b.reason === "launch" && b.withoutMods) return t(b.withoutMods === "ask" ? "saveBackups.reason.unverified" : "saveBackups.reason.withoutMods");
  switch (b.reason) {
    case "launch": return t("saveBackups.reason.launch");
    case "modpack": return t("saveBackups.reason.modpack");
    case "manual": return t("saveBackups.reason.manual");
    case "restore": return t("saveBackups.reason.restore");
    case "profile-swap": return t("saveBackups.reason.profileSwap");
    default: return String(b.reason);
  }
}

export function SaveBackups({
  gameId,
  profileId,
  title,
  making: controlledMaking,
  onMakingChange,
}: {
  gameId: string;
  profileId?: string;
  title?: string;
  making?: boolean;
  onMakingChange?: (open: boolean) => void;
}) {
  const t = useT();
  const qc = useQueryClient();
  const status = useGameStatus(gameId);
  const q = useQuery({ queryKey: qk.backups(gameId), queryFn: () => api.savesBackups(gameId) });
  const [restore, setRestore] = useState<SaveBackup | null>(null);
  const [del, setDel] = useState<SaveBackup | null>(null);
  const [localMaking, setLocalMaking] = useState(false);
  const making = controlledMaking ?? localMaking;
  const setMaking = onMakingChange ?? setLocalMaking;
  const running = !!status.data?.running;
  const rows = (q.data ?? []).filter((b) => !profileId || b.profileId === profileId);
  const refresh = () => qc.invalidateQueries({ queryKey: qk.backups(gameId) });
  const refreshAfterRestore = () => {
    refresh();
    qc.invalidateQueries({ queryKey: qk.saves(gameId) });
    qc.invalidateQueries({ queryKey: qk.saveSlots(gameId) });
    qc.invalidateQueries({ queryKey: qk.saveTransferSummary(gameId) });
    qc.invalidateQueries({ queryKey: qk.voxelEnvelope(gameId) });
    void qc.resetQueries({ queryKey: qk.saveArchiveSlots(gameId) });
  };

  const cols: Column<SaveBackup>[] = [
    { key: "created", header: t("saveBackups.when"), width: "minmax(0, 1.2fr)", sort: (a, b) => a.created.localeCompare(b.created), render: (b) => <span title={fmtTime(b.created)}>{fmtAgo(b.created)}</span> },
    { key: "reason", header: t("saveBackups.why"), width: "minmax(0, 1fr)", render: (b) => <span className="k-row" style={{ gap: 6, minWidth: 0 }}><Badge tone={b.reason === "manual" ? "ember" : b.withoutMods || b.newBuild || b.missingContent ? "warn" : "idle"}>{backupReasonText(b)}</Badge>{b.note && <span className="k-muted k-ellipsis">{b.note}</span>}</span> },
    ...(profileId ? [] : [{ key: "profile", header: t("saveBackups.profile"), width: "minmax(0, 1fr)", render: (b: SaveBackup) => <span className="k-mono k-muted k-ellipsis" title={b.profileId ?? undefined}>{b.profileId ?? "-"}</span> }]),
    { key: "size", header: t("saveBackups.size"), width: "90px", align: "right", render: (b) => <span className="k-num">{fmtBytes(b.bytes)}</span> },
    { key: "act", header: <ActionColumnSpacer label={t("saveBackups.restore")} />, width: "max-content", align: "right", render: (b) => (
      <span className="k-row" style={{ justifyContent: "flex-end", gap: 4, flexWrap: "nowrap", whiteSpace: "nowrap" }}>
        <Button size="s" icon={<RotateCcw />} disabled={running} title={running ? t("saveBackups.closeGame") : undefined} onClick={() => setRestore(b)}>{t("saveBackups.restore")}</Button>
        <Menu label={t("saveBackups.more")} icon={<MoreHorizontal />} items={[{ label: t("common.delete"), icon: <Trash2 />, danger: true, onSelect: () => setDel(b) }]} />
      </span>
    ) },
  ];
  return (
    <Card flush title={title ?? t("saveBackups.title")} actions={<Button size="s" icon={<Save />} onClick={() => setMaking(true)}>{t("saveBackups.backUpNow")}</Button>}>
      {running && <div style={{ padding: "0 16px 12px" }}><Banner tone="warn">{t("saveBackups.running")}</Banner></div>}
      {q.error ? <EmptyState title={t("saveBackups.unavailable")} hint={errorText(q.error)} /> : (
        <Table aria-label={t("saveBackups.label")} columns={cols} rows={rows} rowKey={(b) => b.id} rowHeight={46}
          empty={<EmptyState framed icon={<Archive />} title={t("saveBackups.none")} hint={t("saveBackups.noneHint")} />} />
      )}
      <BackupNow open={making} onClose={() => setMaking(false)} gameId={gameId} onDone={refresh} />
      <ConfirmDanger open={!!restore} onClose={() => setRestore(null)} title={t("saveBackups.restoreAsk")} word={t("common.confirmWord.restore")} action={t("saveBackups.restore")}
        message={<>{restore?.missingContent && <>{t("saveBackups.missingContentFirst")} </>}{rich("saveBackups.restoreMessage", { local: <b>{t("saveBackups.local")}</b> })}</>}
        onConfirm={async () => {
          try { await api.savesRestore(gameId, restore!.id); toast.ok(t("saveBackups.restored")); refreshAfterRestore(); }
          catch (e) { toast.error(e); throw e; }
        }} />
      <ConfirmDanger open={!!del} onClose={() => setDel(null)} title={t("saveBackups.deleteAsk")} word={t("common.confirmWord.delete")} action={t("common.delete")}
        onConfirm={async () => { try { await api.savesDelete(gameId, del!.id); refresh(); } catch (e) { toast.error(e); throw e; } }} />
    </Card>
  );
}

function BackupNow({ open, onClose, gameId, onDone }: { open: boolean; onClose: () => void; gameId: string; onDone: () => void }) {
  const t = useT();
  const [note, setNote] = useState("");
  const submitting = useRef(false);
  const m = useMutation({
    mutationFn: () => api.savesBackup(gameId, note.trim() || null),
    onSuccess: () => { toast.ok(t("saveBackups.backedUp")); setNote(""); onDone(); onClose(); },
    onError: (e) => toast.error(e),
    onSettled: () => { submitting.current = false; },
  });
  const submit = () => {
    if (submitting.current || m.isPending) return;
    submitting.current = true;
    m.mutate();
  };
  return (
    <Modal open={open} onClose={onClose} locked={m.isPending} title={t("saveBackups.backUpTitle")}
      footer={<><Button variant="ghost" disabled={m.isPending} onClick={onClose}>{t("common.cancel")}</Button><Button variant="primary" loading={m.isPending} onClick={submit}>{t("saveBackups.backUp")}</Button></>}>
      <Field label={t("saveBackups.note")} hint={t("saveBackups.optional")} htmlFor="bk-note">
        <TextInput id="bk-note" data-autofocus value={note} onChange={(e) => setNote(e.target.value)} placeholder={t("saveBackups.notePlaceholder")} onKeyDown={(e) => { if (e.key === "Enter" && !e.nativeEvent.isComposing) { e.preventDefault(); submit(); } }} />
      </Field>
    </Modal>
  );
}

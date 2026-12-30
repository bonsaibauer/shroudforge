// /saves: per-profile save isolation status, logical world/character slots with archive-to-free-slot,
// managed save archives, raw save files, and save backups of the selected game.
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { Archive, MoreHorizontal, Save } from "lucide-react";
import { useRef, useState } from "react";
import * as api from "../api/commands";
import type { LogicalSaveSlot, SaveSlot } from "../api/commands";
import { qk, useGame, useGameStatus } from "../api/hooks";
import { ActionColumnSpacer, ArchiveSlotModal, SaveArchivesCard, formatSlotLabel } from "../components/SaveArchives";
import { SaveBackups } from "../components/SaveBackups";
import { SaveTransferCard } from "../components/SaveTransfer";
import { useT, type TFunction } from "../i18n";
import { formatOvergrownWorld, matchWorldEnvelope, MIN_SAFE_KILN_VERSION } from "../shell/voxelGuard";
import { Badge, Banner, Button, Card, EmptyState, Menu, Page, PageHeader, Table, Tabs, errorText, fmtAgo, fmtBytes, toast, type Column } from "../ui";
import { ProfileSaves } from '../show-profile-saves';

/** A slot's kind as a word (lower case: the Badge capitalizes it). */
function kindWord(t: TFunction, kind: SaveSlot["kind"]): string {
  switch (kind) {
    case "world": return t("saves.kind.world");
    case "character": return t("saves.kind.character");
    case "other": return t("saves.kind.otherKind");
    default: return kind;
  }
}

export default function SavesPage() {
  const [tab, setTab] = useState('profiles');
  const t = useT();
  const qc = useQueryClient();
  const { game } = useGame();
  const status = useGameStatus(game?.id);
  const rawFiles = useQuery({ queryKey: qk.saves(game?.id ?? ""), queryFn: () => api.savesList(game!.id), enabled: !!game });
  const logicalSlots = useQuery({ queryKey: qk.saveSlots(game?.id ?? ""), queryFn: () => api.savesSlots(game!.id), enabled: !!game });
  const oldCopies = useQuery({ queryKey: qk.saveOldCopies(game?.id ?? ""), queryFn: () => api.savesOldCopies(game!.id), enabled: !!game });
  const profileSaves = useQuery({ queryKey: qk.profileSaves(game?.id ?? ""), queryFn: () => api.savesProfileStatus(game!.id), enabled: !!game });
  const voxelEnvelope = useQuery({ queryKey: qk.voxelEnvelope(game?.id ?? ""), queryFn: () => api.savesVoxelEnvelope(game!.id), enabled: !!game });
  const backups = useQuery({ queryKey: qk.backups(game?.id ?? ""), queryFn: () => api.savesBackups(game!.id), enabled: !!game });
  const [archiving, setArchiving] = useState<{ slot: LogicalSaveSlot; freeSlot: boolean } | null>(null);
  const [makingBackup, setMakingBackup] = useState(false);
  const backupsRef = useRef<HTMLDivElement>(null);

  if (!game) return <Page><PageHeader title={t("saves.title")} sub={t("saves.noGame")} /></Page>;
  const running = !!status.data?.running;

  const refreshAll = () => {
    qc.invalidateQueries({ queryKey: qk.saveSlots(game.id) });
    qc.invalidateQueries({ queryKey: qk.saves(game.id) });
    qc.invalidateQueries({ queryKey: qk.saveArchives(game.id) });
    qc.invalidateQueries({ queryKey: qk.profileSaves(game.id) });
    qc.invalidateQueries({ queryKey: qk.saveTransferSummary(game.id) });
    qc.invalidateQueries({ queryKey: qk.voxelEnvelope(game.id) });
    qc.invalidateQueries({ queryKey: qk.backups(game.id) });
    void qc.resetQueries({ queryKey: qk.saveArchiveSlots(game.id) });
  };

  const slotRows = logicalSlots.data ?? [];
  // Extra Steam folders and partial archive listings can leave a warning without a row.
  const worlds = voxelEnvelope.data?.worlds ?? [];
  const unlisted = logicalSlots.isPending ? [] : worlds.filter(w => !slotRows.some(s => matchWorldEnvelope(s, [w])));
  const minVersion = voxelEnvelope.data?.minSafeKilnVersion ?? MIN_SAFE_KILN_VERSION;
  const worldCount = slotRows.filter((s) => s.kind === "world").length;
  const charCount = slotRows.filter((s) => s.kind === "character").length;
  const hasKsd = slotRows.some((s) => s.format === "ksd");
  const slotSub = slotRows.length === 0
    ? undefined
    : hasKsd
      ? t("saves.slotUsageKsd", { worlds: worldCount, characters: charCount })
      : t("saves.slotUsageSimple", { worlds: worldCount, characters: charCount });

  const logicalCols: Column<LogicalSaveSlot>[] = [
    {
      key: "name",
      header: t("saves.col.save"),
      width: "minmax(0, 1.5fr)",
      render: (s) => {
        const over = matchWorldEnvelope(s, voxelEnvelope.data?.worlds);
        const tip = over ? t("saves.needsKilnTip", { version: minVersion }) : undefined;
        const nameTitle = s.displayName ? `${s.displayName} (${s.primaryFile})` : s.primaryFile;
        return (
          <span className="k-stack" style={{ gap: 3, minWidth: 0 }}>
            <span className="k-row" style={{ gap: 6, minWidth: 0, flexWrap: "nowrap" }} title={nameTitle}>
              <span className={s.displayName ? "k-ellipsis" : "k-mono k-ellipsis"} style={{ fontWeight: 500 }}>
                {s.displayName ?? s.primaryFile}
              </span>
              {s.displayName && <span className="k-mono k-muted k-ellipsis">{s.primaryFile}</span>}
            </span>
            <span className="k-row" style={{ gap: 6, minWidth: 0, flexWrap: "nowrap" }}>
              {over && (
                <span data-testid="saves-needs-kiln-badge" title={tip} aria-label={tip} tabIndex={0} style={{ flexShrink: 0 }}>
                  <Badge tone="warn" title={tip}>{t("saves.needsKilnBadge")}</Badge>
                </span>
              )}
              {s.fileCount > 1 && <Badge tone="idle">{t("saves.fileCount", { count: s.fileCount })}</Badge>}
              {s.hasKilnData && <Badge tone="idle">{t("saves.kilnDataBadge")}</Badge>}
              {s.steamCloud && <Badge tone="idle">{t("saves.steamCloudBadge")}</Badge>}
            </span>
          </span>
        );
      },
    },
    {
      key: "kind",
      header: t("saves.col.kind"),
      width: "110px",
      render: (s) => <Badge tone={s.kind === "character" ? "ember" : "idle"}>{kindWord(t, s.kind)}</Badge>,
    },
    {
      key: "slot",
      header: t("saves.col.slot"),
      width: "minmax(0, 0.9fr)",
      render: (s) => {
        const slotLbl = formatSlotLabel(s.kind, s.format, s.slotKey, s.slotIndex);
        return <span className="k-mono k-muted k-ellipsis" title={slotLbl}>{slotLbl}</span>;
      },
    },
    {
      key: "modified",
      header: t("saves.col.changed"),
      width: "120px",
      sort: (a, b) => a.modified.localeCompare(b.modified),
      render: (s) => fmtAgo(s.modified),
    },
    {
      key: "size",
      header: t("saves.col.size"),
      width: "90px",
      align: "right",
      render: (s) => <span className="k-num">{fmtBytes(s.size)}</span>,
    },
    {
      key: "act",
      header: <ActionColumnSpacer label={t("saveArchives.freeSlot")} />,
      width: "max-content",
      align: "right",
      render: (s) => (
        <span className="k-row" style={{ justifyContent: "flex-end", gap: 4, flexWrap: "nowrap", whiteSpace: "nowrap" }}>
          <Button
            size="s"
            icon={<Archive />}
            disabled={running}
            title={running ? t("saveArchives.closeGame") : undefined}
            onClick={() => setArchiving({ slot: s, freeSlot: true })}
          >
            {t("saveArchives.freeSlot")}
          </Button>
          <Menu
            label={t("saveArchives.more", { name: s.displayName ?? s.primaryFile })}
            icon={<MoreHorizontal />}
            items={[
              {
                label: t("saveArchives.archiveSlot"),
                icon: <Archive />,
                onSelect: () => setArchiving({ slot: s, freeSlot: false }),
              },
            ]}
          />
        </span>
      ),
    },
  ];

  const fileCols: Column<SaveSlot>[] = [
    { key: "file", header: t("saves.col.file"), width: "minmax(0, 1.4fr)", render: (s) => <span className="k-mono">{s.file}</span> },
    { key: "kind", header: t("saves.col.kind"), width: "110px", render: (s) => <Badge tone={s.kind === "character" ? "ember" : "idle"}>{kindWord(t, s.kind)}</Badge> },
    { key: "modified", header: t("saves.col.changed"), width: "minmax(0, 1fr)", sort: (a, b) => a.modified.localeCompare(b.modified), render: (s) => fmtAgo(s.modified) },
    { key: "size", header: t("saves.col.size"), width: "90px", align: "right", render: (s) => <span className="k-num">{fmtBytes(s.size)}</span> },
  ];

  const firstPath = rawFiles.data?.[0]?.path ?? slotRows[0]?.primaryPath;
  const dir = firstPath?.replace(/[\\/][^\\/]+$/, "");
  const ps = profileSaves.data;
  const psProfileName = ps?.activeProfileName?.trim() || ps?.activeProfileId || "";
  const modePillLabel = ps
    ? ps.isolated
      ? t("profileSaves.pillIsolated", { name: psProfileName })
      : t("profileSaves.pillShared")
    : "";

  const scrollToBackups = () => {
    setTab('backups');
    const el = backupsRef.current;
    if (!el) return;
    const reduced = typeof window !== "undefined" && window.matchMedia?.("(prefers-reduced-motion: reduce)").matches;
    el.scrollIntoView({ behavior: reduced ? "auto" : "smooth", block: "start" });
    el.focus({ preventScroll: true });
  };

  return (
    <Page>
      <PageHeader
        title={t("saves.title")}
        sub={t("saves.sub", { count: rawFiles.data?.length ?? 0 })}
        meta={ps && (
          <span
            className={ps.isolated ? "k-pill k-tone-gold" : "k-pill k-tone-info"}
            data-testid="saves-profile-mode-pill"
            title={modePillLabel}
            style={{ maxWidth: "100%", minWidth: 0 }}
          >
            <span className="k-ellipsis">{modePillLabel}</span>
          </span>
        )}
        actions={
          <>
            <Button data-testid="saves-header-backups-jump" onClick={scrollToBackups}>
              {backups.data !== undefined
                ? t("saves.backupsCount", { count: backups.data.length })
                : t("saveBackups.title")}
            </Button>
            <Button
              variant="primary"
              icon={<Save />}
              data-testid="saves-header-backup-btn"
              onClick={() => setMakingBackup(true)}
            >
              {t("saveBackups.backUpNow")}
            </Button>
          </>
        }
      />
      <Tabs value={tab} onChange={setTab} items={[
        { id: 'profiles', label: t('tabs.profiles') },
        { id: 'slots', label: t('saves.worldsAndChars') },
        { id: 'archives', label: t('saveArchives.title') },
        { id: 'backups', label: t('saveBackups.title') },
        { id: 'transfer', label: t('saveTransfer.title') },
        { id: 'files', label: t('saves.files') },
      ]} />
      {tab === 'profiles' && <ProfileSaves />}
      {tab === 'transfer' && <SaveTransferCard gameId={game.id} running={running} onDone={refreshAll} />}
      {tab === 'slots' && <Card
        flush
        title={t("saves.worldsAndChars")}
        sub={slotSub}
        actions={dir && <Button size="s" onClick={() => api.appOpenPath(dir).catch((e) => toast.error(e))}>{t("saves.openFolder")}</Button>}
      >
        {(voxelEnvelope.error || voxelEnvelope.data?.incomplete) && <Banner tone="warn" title={t("voxelGuard.incompleteTitle")}>
          {t("voxelGuard.incomplete", { minVersion: MIN_SAFE_KILN_VERSION })}
        </Banner>}
        {unlisted.length > 0 && <Banner tone="warn" title={t("saves.needsKilnBadge")}>
          <div data-testid="voxel-guard-unlisted">
            {t("saves.needsKilnTip", { version: minVersion })}
            {unlisted.map(w => <div key={w.path}>{formatOvergrownWorld(w, t)}</div>)}
          </div>
        </Banner>}
        {running && <div style={{ padding: "0 16px 12px" }}><Banner tone="warn">{t("saves.runningSaves")}</Banner></div>}
        {logicalSlots.error ? (
          <EmptyState title={t("saves.unavailable")} hint={errorText(logicalSlots.error)} />
        ) : (
          <Table
            aria-label={t("saves.worldsAndChars")}
            columns={logicalCols}
            rows={slotRows}
            rowKey={(s) => s.primaryPath}
            rowHeight={56}
            empty={<EmptyState title={t("saves.noneSlots")} />}
          />
        )}
        {oldCopies.data?.map((c) => (
          <div key={c.folder} data-testid="saves-old-copies" className="k-row k-muted" style={{ gap: 8, flexWrap: "wrap", padding: "10px 8px" }}>
            <span>{t("saves.oldCopies", { count: c.count })}</span>
            <span className="k-row" style={{ gap: 8, minWidth: 0 }}>
              <span className="k-mono" style={{ overflowWrap: "anywhere", minWidth: 0 }}>{c.folder}</span>
              <Button size="s" onClick={() => api.appOpenPath(c.folder).catch((e) => toast.error(e))}>{t("saves.oldCopiesOpen")}</Button>
            </span>
          </div>
        ))}
      </Card>}
      {tab === 'archives' && <SaveArchivesCard gameId={game.id} />}
      <div hidden={tab !== 'backups'} ref={backupsRef} data-testid="saves-backups-section" tabIndex={-1}>
        <SaveBackups gameId={game.id} making={makingBackup} onMakingChange={setMakingBackup} />
      </div>
      {tab === 'files' && <Card
        flush
        title={t("saves.files")}
        sub={rawFiles.data?.[0]?.steamId ? t("saves.steamUser", { id: rawFiles.data[0].steamId }) : undefined}
        actions={dir && <Button size="s" onClick={() => api.appOpenPath(dir).catch((e) => toast.error(e))}>{t("saves.openFolder")}</Button>}
      >
        {rawFiles.error ? <EmptyState title={t("saves.unavailable")} hint={errorText(rawFiles.error)} /> : (
          <Table aria-label={t("saves.files")} columns={fileCols} rows={rawFiles.data ?? []} rowKey={(s) => s.path} rowHeight={42} empty={<EmptyState title={t("saves.none")} />} />
        )}
      </Card>}
      <ArchiveSlotModal
        open={!!archiving}
        onClose={() => setArchiving(null)}
        gameId={game.id}
        slot={archiving?.slot ?? null}
        defaultFreeSlot={archiving?.freeSlot ?? true}
        running={running}
        onDone={refreshAll}
      />
    </Page>
  );
}

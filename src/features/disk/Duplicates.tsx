import { useMemo, useState } from "react";
import { Ban, Copy, FolderOpen, Search } from "lucide-react";
import { Button } from "@/components/ui/Button";
import { Checkbox } from "@/components/ui/Checkbox";
import { Spinner } from "@/components/ui/Spinner";
import { cn } from "@/lib/cn";
import { abbreviatePath, formatBytes, formatRelative, plural } from "@/lib/format";
import { backend } from "@/lib/tauri";
import { offeredIds, useDuplicates } from "@/stores/duplicates";
import { useScan } from "@/stores/scan";
import { useSystem } from "@/stores/system";
import type { DuplicateCopy, DuplicateGroup } from "@/types/models";

/** Groups rendered before asking for more: a home folder can hold thousands. */
const PAGE = 100;

function fileName(path: string): string {
  return path.split(/[\\/]/).filter(Boolean).at(-1) ?? path;
}

export function Duplicates({ root }: { root: string }) {
  const report = useDuplicates((s) => s.report);
  const searching = useDuplicates((s) => s.searching);
  const cancelling = useDuplicates((s) => s.cancelling);
  const progress = useDuplicates((s) => s.progress);
  const find = useDuplicates((s) => s.find);
  const cancel = useDuplicates((s) => s.cancel);
  const selected = useDuplicates((s) => s.selected);
  const selectAllOffered = useDuplicates((s) => s.selectAllOffered);
  const clearSelection = useDuplicates((s) => s.clearSelection);
  const scanId = useDuplicates((s) => s.scanId);
  const home = useSystem((s) => s.info?.homeDir);
  const deleteMode = useScan((s) => s.deleteMode);
  const previewing = useScan((s) => s.previewing);
  const preview = useScan((s) => s.preview);
  const [shown, setShown] = useState(PAGE);

  const sizes = useMemo(() => {
    const map = new Map<string, number>();
    for (const g of report?.groups ?? [])
      for (const c of g.copies) map.set(c.targetId, c.reclaimableBytes);
    return map;
  }, [report]);
  const selectedBytes = [...selected].reduce((a, id) => a + (sizes.get(id) ?? 0), 0);
  const offeredCount = offeredIds(report).length;
  const stale = report !== null && report.root !== root;

  if (searching) {
    const comparing = progress?.stage === "comparing";
    return (
      <div className="rounded-lg border border-line bg-surface px-4 py-3">
        <div className="flex items-center gap-2 text-[12.5px]">
          <Spinner size={13} className="text-accent" />
          <span className="font-medium">
            {cancelling
              ? "Stopping…"
              : comparing
                ? "Comparing contents…"
                : "Listing files by size…"}
          </span>
          <span className="ml-auto text-fg-muted tnum">
            {plural(progress?.files ?? 0, "file")}
            {comparing ? ` · ${formatBytes(progress?.bytesRead ?? 0)} read` : ""}
          </span>
          <Button variant="secondary" size="sm" disabled={cancelling} onClick={() => void cancel()}>
            <Ban size={13} /> Cancel
          </Button>
        </div>
        <div className="mt-1.5 truncate font-mono text-[11px] text-fg-faint">
          {progress?.currentPath ?? " "}
        </div>
      </div>
    );
  }

  if (!report || stale) {
    return (
      <div className="flex flex-col items-start gap-3 rounded-lg border border-line bg-surface px-5 py-5">
        <div className="flex items-center gap-2 text-[13px] font-medium">
          <Copy size={14} className="text-fg-faint" />
          Find identical copies in {abbreviatePath(root, home)}
        </div>
        <p className="max-w-[560px] text-[12px] leading-relaxed text-fg-muted">
          Prune reads every file of 1 MB or more and compares contents, not names. One copy of each
          file always stays. Copies inside apps, Git repositories, installed dependencies and
          application data are shown but never offered, because removing one would break what it
          belongs to. Nothing changes until you review and confirm.
        </p>
        <Button variant="primary" size="sm" onClick={() => void find(root)}>
          <Search size={13} /> Find duplicates
        </Button>
      </div>
    );
  }

  const review = async () => {
    if (!scanId || selected.size === 0) return;
    await preview([...selected], scanId);
  };

  return (
    <div className="flex flex-col gap-3">
      <div className="flex flex-wrap items-center gap-2">
        <div className="text-[12.5px] tnum">
          <span className="font-medium text-fg">{formatBytes(report.reclaimableBytes)}</span>
          <span className="text-fg-muted">
            {" "}
            can be freed in {plural(report.groups.length, "group")}
          </span>
          {report.status === "cancelled" && (
            <span className="ml-2 text-warn">stopped early, nothing compared</span>
          )}
          {report.issues.length > 0 && (
            <span className="ml-2 text-warn">{report.issues.length} could not be read</span>
          )}
        </div>
        <div className="ml-auto flex items-center gap-2 text-[12px] text-fg-muted tnum">
          {selected.size > 0 ? (
            <>
              <span className="text-fg">{selected.size}</span> selected ·{" "}
              <span className="text-fg">{formatBytes(selectedBytes)}</span>
              <button
                type="button"
                onClick={clearSelection}
                className="text-fg-faint hover:text-fg"
              >
                clear
              </button>
            </>
          ) : (
            offeredCount > 0 && (
              <button
                type="button"
                onClick={selectAllOffered}
                className="text-fg-muted underline-offset-2 hover:text-fg hover:underline"
              >
                Select every extra copy
              </button>
            )
          )}
          <button
            type="button"
            onClick={() => void find(root)}
            className="text-fg-faint hover:text-fg"
          >
            Search again
          </button>
        </div>
        <Button
          variant={deleteMode === "permanent" ? "danger" : "primary"}
          size="sm"
          disabled={selected.size === 0}
          loading={previewing}
          onClick={() => void review()}
        >
          Review {selectedBytes > 0 ? formatBytes(selectedBytes) : ""}
        </Button>
      </div>

      {report.groups.length === 0 ? (
        <div className="rounded-lg border border-line bg-surface px-3 py-8 text-center text-[12.5px] text-fg-faint">
          {report.status === "cancelled"
            ? "The search was stopped before anything was compared."
            : `No duplicate files of ${formatBytes(report.minBytes)} or more.`}
        </div>
      ) : (
        <div className="flex flex-col gap-2">
          {report.groups.slice(0, shown).map((group) => (
            <Group key={group.key} group={group} home={home} />
          ))}
          {report.groups.length > shown && (
            <button
              type="button"
              onClick={() => setShown((n) => n + PAGE)}
              className="self-center rounded-md px-3 py-1.5 text-[12px] text-fg-muted hover:bg-surface-2 hover:text-fg"
            >
              Show {Math.min(PAGE, report.groups.length - shown)} more of{" "}
              {report.groups.length - shown}
            </button>
          )}
        </div>
      )}
      <p className="text-[11.5px] text-fg-faint">
        Each copy is removed only if the copy that stays is still there and unchanged when it is
        removed. On APFS, a copy that shares its storage with another frees nothing and shows
        0&nbsp;B.
        {report.truncated && " Only the groups that free the most are listed."}
      </p>
    </div>
  );
}

function Group({ group, home }: { group: DuplicateGroup; home?: string }) {
  const anchor = group.copies.find((c) => c.keep) ?? group.copies.find((c) => c.staysBecause);
  return (
    <section className="overflow-hidden rounded-lg border border-line bg-surface">
      <header className="flex items-baseline gap-2 border-b border-line/60 bg-surface-2/40 px-3 py-[7px]">
        <span className="truncate text-[12.5px] font-medium">
          {fileName(anchor?.path ?? group.copies[0]?.path ?? "")}
        </span>
        <span className="shrink-0 text-[11px] text-fg-faint tnum">
          {group.copies.length} copies · {formatBytes(group.sizeBytes)} each
        </span>
        <span className="ml-auto shrink-0 text-[12px] font-medium tnum">
          {formatBytes(group.reclaimableBytes)}
          <span className="ml-1 font-normal text-fg-faint">to free</span>
        </span>
      </header>
      {group.copies.map((copy) => (
        <CopyRow key={copy.targetId} copy={copy} home={home} />
      ))}
    </section>
  );
}

function CopyRow({ copy, home }: { copy: DuplicateCopy; home?: string }) {
  const selected = useDuplicates((s) => s.selected.has(copy.targetId));
  const toggle = useDuplicates((s) => s.toggle);
  const keep = useDuplicates((s) => s.keep);
  const keeping = useDuplicates((s) => s.keeping);
  const offered = !copy.keep && !copy.staysBecause;
  return (
    <div
      onClick={() => offered && toggle(copy.targetId)}
      className={cn(
        "group flex items-center gap-2.5 border-t border-line/60 px-3 py-[6px] first-of-type:border-t-0",
        offered ? "hover:bg-surface-2/60" : "",
        selected && "bg-accent-soft/40",
      )}
    >
      {offered ? (
        <Checkbox
          checked={selected}
          onChange={() => toggle(copy.targetId)}
          label={fileName(copy.path)}
        />
      ) : (
        <span className="w-[16px]" aria-hidden />
      )}
      <div className="min-w-0 flex-1">
        <div
          className={cn("truncate font-mono text-[11.5px]", offered ? "text-fg" : "text-fg-muted")}
          title={copy.path}
        >
          {abbreviatePath(copy.path, home)}
        </div>
        {copy.staysBecause && (
          <div className="truncate text-[11px] text-fg-faint">Stays: {copy.staysBecause}</div>
        )}
      </div>
      <button
        type="button"
        onClick={(e) => {
          e.stopPropagation();
          void backend.fsReveal(copy.path);
        }}
        className="invisible rounded p-1 text-fg-faint hover:bg-surface-2 hover:text-fg group-hover:visible"
        title="Reveal"
        aria-label={`Reveal ${fileName(copy.path)}`}
      >
        <FolderOpen size={13} />
      </button>
      {copy.keep ? (
        <span className="w-[72px] shrink-0 text-center text-[11px] font-medium text-ok">Stays</span>
      ) : offered ? (
        <button
          type="button"
          disabled={keeping !== null}
          onClick={(e) => {
            e.stopPropagation();
            void keep(copy.targetId);
          }}
          className="w-[72px] shrink-0 rounded px-1.5 py-0.5 text-[11px] text-fg-faint hover:bg-surface-2 hover:text-fg disabled:opacity-40"
        >
          {keeping === copy.targetId ? "Keeping…" : "Keep this"}
        </button>
      ) : (
        <span className="w-[72px] shrink-0" aria-hidden />
      )}
      <div className="w-[64px] shrink-0 text-right text-[11px] text-fg-faint tnum">
        {copy.modifiedAt ? formatRelative(copy.modifiedAt) : ""}
      </div>
      <div
        className={cn(
          "w-[76px] shrink-0 text-right text-[12px] tnum",
          offered ? "font-medium" : "text-fg-faint",
        )}
        title={
          offered && copy.reclaimableBytes === 0
            ? "Shares its storage with another copy; removing it frees nothing"
            : undefined
        }
      >
        {offered ? formatBytes(copy.reclaimableBytes) : ""}
      </div>
    </div>
  );
}

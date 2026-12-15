import { create } from "zustand";
import { backend, errorMessage } from "@/lib/tauri";
import type { DuplicateProgress, DuplicateReport, DuplicatesFinished } from "@/types/models";

interface DuplicatesState {
  /** The search whose results are shown, or that is running. */
  scanId: string | null;
  searching: boolean;
  cancelling: boolean;
  progress: DuplicateProgress | null;
  report: DuplicateReport | null;
  /** Copy ids chosen for removal. Never pre-filled: every copy is someone's file. */
  selected: Set<string>;
  /** The copy being made the one that stays, while that is under way. */
  keeping: string | null;
  error: string | null;

  find: (root?: string) => Promise<void>;
  cancel: () => Promise<void>;
  onProgress: (p: DuplicateProgress) => void;
  onCompleted: (f: DuplicatesFinished) => Promise<void>;
  keep: (targetId: string) => Promise<void>;
  toggle: (targetId: string) => void;
  /** Selects every copy that is offered, leaving the one that stays in each group. */
  selectAllOffered: () => void;
  clearSelection: () => void;
  forgetRemoved: (ids: string[]) => Promise<void>;
  clearError: () => void;
}

/** Ids of the copies a report offers: not kept, not staying for another reason. */
export function offeredIds(report: DuplicateReport | null): string[] {
  return (report?.groups ?? []).flatMap((g) =>
    g.copies.filter((c) => !c.keep && !c.staysBecause).map((c) => c.targetId),
  );
}

export const useDuplicates = create<DuplicatesState>((set, get) => {
  let request = 0;
  // Which "Keep this" is in flight; a later search or keep makes an earlier reply obsolete.
  let keepRequest = 0;
  // Bumped by every keep: a report fetched before it no longer shows which copy stays.
  let keeps = 0;
  // A completion can arrive before `find` has stored the id it belongs to.
  const early = new Map<string, DuplicatesFinished>();

  const load = async (scanId: string, current: () => boolean) => {
    try {
      const report = await backend.diskGetDuplicates(scanId);
      if (!current()) return;
      const offered = new Set(offeredIds(report));
      set((s) => ({
        report,
        searching: false,
        cancelling: false,
        progress: null,
        selected: new Set([...s.selected].filter((id) => offered.has(id))),
      }));
    } catch (e) {
      if (current()) set({ searching: false, cancelling: false, error: errorMessage(e) });
    }
  };

  return {
    scanId: null,
    searching: false,
    cancelling: false,
    progress: null,
    report: null,
    selected: new Set(),
    keeping: null,
    error: null,

    find: async (root) => {
      if (get().searching) return;
      const mine = ++request;
      ++keepRequest;
      set({
        keeping: null,
        searching: true,
        cancelling: false,
        progress: null,
        report: null,
        selected: new Set(),
        error: null,
        scanId: null,
      });
      try {
        const scanId = await backend.diskFindDuplicates(root);
        if (mine !== request) return;
        set({ scanId });
        // Cancel was pressed before the search had an id to cancel.
        if (get().cancelling) void get().cancel();
        const finished = early.get(scanId);
        early.delete(scanId);
        if (finished) await get().onCompleted(finished);
      } catch (e) {
        if (mine === request) set({ searching: false, error: errorMessage(e) });
      }
    },

    cancel: async () => {
      const { scanId, searching } = get();
      if (!searching) return;
      set({ cancelling: true });
      // No id yet: `find` sends the cancellation as soon as it has one.
      if (!scanId) return;
      try {
        await backend.diskCancelDuplicates(scanId);
      } catch (e) {
        if (scanId === get().scanId) set({ cancelling: false, error: errorMessage(e) });
      }
    },

    onProgress: (p) => {
      if (p.scanId === get().scanId && get().searching) set({ progress: p });
    },

    onCompleted: async (finished) => {
      const { scanId } = get();
      if (!scanId) {
        if (get().searching) early.set(finished.scanId, finished);
        return;
      }
      if (finished.scanId !== scanId) return;
      const mine = request;
      await load(scanId, () => mine === request && get().scanId === scanId);
    },

    keep: async (targetId) => {
      const { scanId, keeping } = get();
      if (!scanId || keeping) return;
      const mine = ++keepRequest;
      ++keeps;
      set({ keeping: targetId, error: null });
      const current = () => mine === keepRequest && get().scanId === scanId;
      try {
        const report = await backend.diskKeepDuplicate(scanId, targetId);
        if (!current()) return;
        const offered = new Set(offeredIds(report));
        set((s) => ({
          report,
          keeping: null,
          selected: new Set([...s.selected].filter((id) => offered.has(id))),
        }));
      } catch (e) {
        if (current()) set({ keeping: null, error: errorMessage(e) });
      }
    },

    toggle: (targetId) => {
      if (!offeredIds(get().report).includes(targetId)) return;
      set((s) => {
        const selected = new Set(s.selected);
        if (selected.has(targetId)) selected.delete(targetId);
        else selected.add(targetId);
        return { selected };
      });
    },

    selectAllOffered: () => set((s) => ({ selected: new Set(offeredIds(s.report)) })),

    clearSelection: () => set({ selected: new Set() }),

    forgetRemoved: async (ids) => {
      const { scanId } = get();
      set((s) => ({ selected: new Set([...s.selected].filter((id) => !ids.includes(id))) }));
      if (!scanId) return;
      const mine = request;
      const seen = keeps;
      await load(scanId, () => mine === request && seen === keeps && get().scanId === scanId);
    },

    clearError: () => set({ error: null }),
  };
});

/** Subscribes the store to duplicate-search events. Call once at app start. */
export async function bindDuplicateEvents(): Promise<() => void> {
  const s = useDuplicates.getState();
  const unlisteners = await Promise.all([
    backend.on("prune://duplicates-progress", s.onProgress),
    backend.on("prune://duplicates-completed", (f) => void s.onCompleted(f)),
  ]);
  return () => unlisteners.forEach((u) => u());
}

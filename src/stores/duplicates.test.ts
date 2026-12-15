import { beforeEach, describe, expect, it, vi } from "vitest";
import { offeredIds, useDuplicates } from "./duplicates";
import type { Backend } from "@/lib/tauri";
import { resetStores } from "@/test/reset";
import type { DuplicateReport } from "@/types/models";

vi.mock("@/lib/tauri", async () => {
  const actual = await vi.importActual<typeof import("@/lib/tauri")>("@/lib/tauri");
  return {
    ...actual,
    backend: {
      diskFindDuplicates: vi.fn(),
      diskCancelDuplicates: vi.fn(),
      diskGetDuplicates: vi.fn(),
      diskKeepDuplicate: vi.fn(),
    },
  };
});

const { backend } = await import("@/lib/tauri");
type MockedBackend = { [K in keyof Backend]: ReturnType<typeof vi.fn> };
const mocked = backend as unknown as MockedBackend;

function report(overrides: Partial<DuplicateReport> = {}): DuplicateReport {
  return {
    scanId: "dup1",
    root: "/home/u",
    status: "completed",
    startedAt: new Date().toISOString(),
    durationMs: 10,
    minBytes: 1_000_000,
    filesExamined: 10,
    bytesRead: 100,
    groups: [
      {
        key: "a",
        sizeBytes: 500,
        reclaimableBytes: 1000,
        copies: [
          { targetId: "a", path: "/home/u/a", reclaimableBytes: 500, keep: true },
          { targetId: "b", path: "/home/u/b", reclaimableBytes: 500, keep: false },
          { targetId: "c", path: "/home/u/c", reclaimableBytes: 500, keep: false },
          {
            targetId: "d",
            path: "/home/u/X.app/d",
            reclaimableBytes: 500,
            keep: false,
            staysBecause: "inside an app",
          },
        ],
      },
    ],
    reclaimableBytes: 1000,
    truncated: false,
    issues: [],
    ...overrides,
  };
}

beforeEach(() => {
  resetStores();
  vi.clearAllMocks();
});

describe("duplicates store", () => {
  it("offers only copies that neither stay nor are kept", () => {
    expect(offeredIds(report())).toEqual(["b", "c"]);
    expect(offeredIds(null)).toEqual([]);
  });

  it("loads the report when its search completes, even before the id is known", async () => {
    let resolveId!: (id: string) => void;
    mocked.diskFindDuplicates.mockReturnValueOnce(new Promise((r) => (resolveId = r)));
    mocked.diskGetDuplicates.mockResolvedValueOnce(report());
    const finding = useDuplicates.getState().find("/home/u");
    // The completion overtakes the reply carrying the id.
    await useDuplicates.getState().onCompleted({ scanId: "dup1", status: "completed" });
    resolveId("dup1");
    await finding;
    await vi.waitFor(() => expect(useDuplicates.getState().report?.scanId).toBe("dup1"));
    expect(useDuplicates.getState().searching).toBe(false);
  });

  it("never selects a copy that stays, and select-all leaves one copy per group", async () => {
    useDuplicates.setState({ scanId: "dup1", report: report() });
    useDuplicates.getState().toggle("a");
    useDuplicates.getState().toggle("d");
    expect(useDuplicates.getState().selected.size).toBe(0);
    useDuplicates.getState().selectAllOffered();
    expect([...useDuplicates.getState().selected].sort()).toEqual(["b", "c"]);
  });

  it("drops a selection that becomes the copy that stays", async () => {
    useDuplicates.setState({ scanId: "dup1", report: report(), selected: new Set(["b", "c"]) });
    const next = report();
    next.groups[0]!.copies[0]!.keep = false;
    next.groups[0]!.copies[1]!.keep = true;
    mocked.diskKeepDuplicate.mockResolvedValueOnce(next);
    await useDuplicates.getState().keep("b");
    expect(mocked.diskKeepDuplicate).toHaveBeenCalledWith("dup1", "b");
    expect([...useDuplicates.getState().selected]).toEqual(["c"]);
    expect(useDuplicates.getState().keeping).toBeNull();
  });

  it("refreshes from the backend after copies are removed", async () => {
    useDuplicates.setState({ scanId: "dup1", report: report(), selected: new Set(["b"]) });
    mocked.diskGetDuplicates.mockResolvedValueOnce(report({ groups: [], reclaimableBytes: 0 }));
    await useDuplicates.getState().forgetRemoved(["b"]);
    expect(useDuplicates.getState().report?.groups).toEqual([]);
    expect(useDuplicates.getState().selected.size).toBe(0);
  });

  it("ignores progress from another search", () => {
    useDuplicates.setState({ scanId: "dup1", searching: true });
    useDuplicates
      .getState()
      .onProgress({ scanId: "other", stage: "listing", files: 5, bytesRead: 0 });
    expect(useDuplicates.getState().progress).toBeNull();
  });

  it("a new search frees the Keep buttons even if an older keep never answers", async () => {
    useDuplicates.setState({ scanId: "dup1", report: report() });
    mocked.diskKeepDuplicate.mockReturnValueOnce(new Promise(() => {}));
    void useDuplicates.getState().keep("b");
    expect(useDuplicates.getState().keeping).toBe("b");
    mocked.diskFindDuplicates.mockResolvedValueOnce("dup2");
    await useDuplicates.getState().find("/home/u");
    expect(useDuplicates.getState().keeping).toBeNull();
  });

  it("an obsolete keep that fails leaves the new search alone", async () => {
    useDuplicates.setState({ scanId: "dup1", report: report() });
    let fail!: (e: unknown) => void;
    mocked.diskKeepDuplicate.mockReturnValueOnce(new Promise((_, rej) => (fail = rej)));
    const keeping = useDuplicates.getState().keep("b");
    mocked.diskFindDuplicates.mockResolvedValueOnce("dup2");
    await useDuplicates.getState().find("/home/u");
    fail(new Error("gone"));
    await keeping;
    expect(useDuplicates.getState().error).toBeNull();
    expect(useDuplicates.getState().keeping).toBeNull();
  });

  it("a Cancel pressed before the search has an id is sent once it does", async () => {
    let resolve!: (id: string) => void;
    mocked.diskFindDuplicates.mockReturnValueOnce(new Promise((r) => (resolve = r)));
    mocked.diskCancelDuplicates.mockResolvedValue(undefined);
    const finding = useDuplicates.getState().find("/home/u");
    await useDuplicates.getState().cancel();
    expect(mocked.diskCancelDuplicates).not.toHaveBeenCalled();
    expect(useDuplicates.getState().cancelling).toBe(true);
    resolve("dup9");
    await finding;
    expect(mocked.diskCancelDuplicates).toHaveBeenCalledWith("dup9");
  });

  it("a refresh started before Keep this cannot undo it", async () => {
    useDuplicates.setState({ scanId: "dup1", report: report() });
    let answer!: (r: DuplicateReport) => void;
    mocked.diskGetDuplicates.mockReturnValueOnce(new Promise((r) => (answer = r)));
    const refreshing = useDuplicates.getState().forgetRemoved([]);
    const base = report();
    const kept: DuplicateReport = {
      ...base,
      groups: base.groups.map((g) => ({
        ...g,
        copies: g.copies.map((c) => ({ ...c, keep: c.targetId === "b" })),
      })),
    };
    mocked.diskKeepDuplicate.mockResolvedValueOnce(kept);
    await useDuplicates.getState().keep("b");
    answer(report());
    await refreshing;
    const stays = useDuplicates
      .getState()
      .report?.groups.flatMap((g) => g.copies)
      .find((c) => c.keep);
    expect(stays?.targetId).toBe("b");
  });
});

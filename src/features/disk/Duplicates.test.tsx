import { fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
import { resetStores } from "@/test/reset";
import { useDuplicates } from "@/stores/duplicates";
import { useScan } from "@/stores/scan";
import type { DuplicateReport } from "@/types/models";
import { Duplicates } from "./Duplicates";

vi.mock("@/lib/tauri", async () => {
  const actual = await vi.importActual<typeof import("@/lib/tauri")>("@/lib/tauri");
  return {
    ...actual,
    backend: {
      ...actual.backend,
      diskFindDuplicates: vi.fn(async () => "dup1"),
      diskKeepDuplicate: vi.fn(),
      cleanerPreview: vi.fn(),
    },
  };
});
const { backend } = await import("@/lib/tauri");

const report: DuplicateReport = {
  scanId: "dup1",
  root: "/Users/u",
  status: "completed",
  startedAt: new Date().toISOString(),
  durationMs: 10,
  minBytes: 1_000_000,
  filesExamined: 10,
  bytesRead: 100,
  groups: [
    {
      key: "g",
      sizeBytes: 8_000_000_000,
      reclaimableBytes: 8_000_000_000,
      copies: [
        { targetId: "keep", path: "/Users/u/Downloads/win.iso", reclaimableBytes: 8e9, keep: true },
        { targetId: "extra", path: "/Users/u/VMs/win.iso", reclaimableBytes: 8e9, keep: false },
        {
          targetId: "app",
          path: "/Users/u/Tool.app/Contents/win.iso",
          reclaimableBytes: 8e9,
          keep: false,
          staysBecause: "inside an app or package; removing one file would break it",
        },
      ],
    },
  ],
  reclaimableBytes: 8_000_000_000,
  truncated: false,
  issues: [],
};

beforeEach(() => {
  resetStores();
  vi.clearAllMocks();
});

it("explains what it does before searching, and searches the folder on screen", () => {
  render(<Duplicates root="/Users/u" />);
  expect(screen.getByText(/One copy of each file always stays/)).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: /Find duplicates/ }));
  expect(backend.diskFindDuplicates).toHaveBeenCalledWith("/Users/u");
});

it("offers only the extra copy and reviews it through the cleanup preview", () => {
  useDuplicates.setState({ scanId: "dup1", report });
  render(<Duplicates root="/Users/u" />);
  // One checkbox: the copy that stays and the copy inside an app are not selectable.
  const boxes = screen.getAllByRole("checkbox");
  expect(boxes).toHaveLength(1);
  expect(screen.getByText("Stays")).toBeTruthy();
  expect(screen.getByText(/Stays: inside an app/)).toBeTruthy();
  fireEvent.click(boxes[0]!);
  fireEvent.click(screen.getByRole("button", { name: /Review/ }));
  expect(backend.cleanerPreview).toHaveBeenCalledWith(
    "dup1",
    ["extra"],
    useScan.getState().deleteMode,
  );
});

it("lets another copy become the one that stays", () => {
  useDuplicates.setState({ scanId: "dup1", report });
  vi.mocked(backend.diskKeepDuplicate).mockResolvedValueOnce(report);
  render(<Duplicates root="/Users/u" />);
  fireEvent.click(screen.getByRole("button", { name: "Keep this" }));
  expect(backend.diskKeepDuplicate).toHaveBeenCalledWith("dup1", "extra");
});

it("asks to search again when the report is for another folder", () => {
  useDuplicates.setState({ scanId: "dup1", report });
  render(<Duplicates root="/Users/u/Documents" />);
  expect(screen.getByRole("button", { name: /Find duplicates/ })).toBeTruthy();
});

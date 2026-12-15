/**
 * Browser-only mock backend. Produces plausible data and simulates a scan with progress events
 * so the UI can be exercised without Tauri. Never used inside the desktop app.
 */
import type { UnlistenFn } from "@tauri-apps/api/event";
import type {
  AppDetail,
  ApplicationInfo,
  CleanupPlan,
  CleanupResult,
  CleanupTarget,
  DiskNode,
  DiskNodeView,
  DiskSummary,
  DuplicateReport,
  LargeFile,
  OperationRecord,
  ProviderInfo,
  ScanResult,
  ScanSession,
  StartupItem,
  SavedAnalysis,
} from "@/types/models";
import type { Backend, EventMap } from "./tauri";

type Listener = (payload: unknown) => void;
const listeners = new Map<string, Set<Listener>>();

function emit<K extends keyof EventMap>(event: K, payload: EventMap[K]) {
  listeners.get(event)?.forEach((cb) => cb(payload));
}

const HOME = "/Users/developer";

const PROVIDERS: ProviderInfo[] = [
  {
    id: "user_cache",
    name: "Application Caches",
    category: "application_cache",
    description: "Per-application cache folders. Apps rebuild them on next launch.",
    defaultRisk: "safe",
    available: true,
    custom: false,
  },
  {
    id: "user_logs",
    name: "Logs",
    category: "logs",
    description: "Diagnostic logs written by applications.",
    defaultRisk: "safe",
    available: true,
    custom: false,
  },
  {
    id: "temp_files",
    name: "Temporary Files",
    category: "temporary_files",
    description: "Temporary files older than a day.",
    defaultRisk: "low",
    available: true,
    custom: false,
  },
  {
    id: "trash",
    name: "Trash",
    category: "trash",
    description: "Items already in the Trash.",
    defaultRisk: "safe",
    available: true,
    custom: false,
  },
  {
    id: "old_installers",
    name: "Old Installers",
    category: "old_installers",
    description: "Installer images in Downloads older than a week.",
    defaultRisk: "low",
    available: true,
    custom: false,
  },
  {
    id: "chromium_cache",
    name: "Chromium Browsers",
    category: "browser_cache",
    description: "HTTP and code caches of Chrome, Brave, Edge, Arc.",
    defaultRisk: "safe",
    available: true,
    custom: false,
  },
  {
    id: "firefox_cache",
    name: "Firefox",
    category: "browser_cache",
    description: "Firefox HTTP cache per profile.",
    defaultRisk: "safe",
    available: false,
    custom: false,
  },
  {
    id: "npm_cache",
    name: "npm cache",
    category: "developer_files",
    description: "Downloaded package tarballs.",
    defaultRisk: "safe",
    available: true,
    custom: false,
  },
  {
    id: "pnpm_store",
    name: "pnpm store",
    category: "developer_files",
    description: "Content-addressable pnpm store.",
    defaultRisk: "low",
    available: true,
    custom: false,
  },
  {
    id: "gradle_cache",
    name: "Gradle caches",
    category: "developer_files",
    description: "Dependency and build caches in ~/.gradle.",
    defaultRisk: "low",
    available: true,
    custom: false,
  },
  {
    id: "cargo_cache",
    name: "Cargo registry",
    category: "developer_files",
    description: "Downloaded crates and git checkouts.",
    defaultRisk: "low",
    available: true,
    custom: false,
  },
  {
    id: "xcode_derived_data",
    name: "Xcode DerivedData",
    category: "developer_files",
    description: "Intermediate build products, per project.",
    defaultRisk: "safe",
    available: true,
    custom: false,
  },
  {
    id: "xcode_archives",
    name: "Xcode Archives",
    category: "developer_files",
    description: "App archives. Needed to symbolicate crash logs.",
    defaultRisk: "medium",
    available: true,
    custom: false,
  },
  {
    id: "project_artifacts",
    name: "Project Artifacts",
    category: "developer_files",
    description: "node_modules, target/, build/, dist/ inside your projects.",
    defaultRisk: "low",
    available: true,
    custom: false,
  },
  {
    id: "ai_hugging_face",
    name: "Hugging Face models",
    category: "ai_data",
    description: "Models and datasets downloaded from Hugging Face. Downloaded again when needed.",
    defaultRisk: "medium",
    available: true,
    custom: false,
  },
  {
    id: "ai_dot_cache",
    name: "Other folders in ~/.cache",
    category: "ai_data",
    description: "Folders command-line and AI tools keep in ~/.cache. Look before removing.",
    defaultRisk: "high",
    available: true,
    custom: false,
  },
  {
    id: "ai_ollama",
    name: "Ollama models",
    category: "ai_data",
    description:
      "Models Ollama has pulled, each with the space only it uses. Shown for their size only: remove one with `ollama rm <name>`.",
    defaultRisk: "protected",
    available: true,
    custom: false,
  },
  {
    id: "ai_codex_history",
    name: "Codex history and work",
    category: "ai_data",
    description: "Conversations, generated images and git worktrees kept by Codex.",
    defaultRisk: "protected",
    available: true,
    custom: false,
  },
];

const daysAgo = (days: number) => new Date(Date.now() - days * 86400e3).toISOString();

let idCounter = 0;
function target(
  providerId: string,
  path: string,
  sizeBytes: number,
  risk: CleanupTarget["risk"],
  extra?: Partial<CleanupTarget>,
): CleanupTarget {
  idCounter += 1;
  return {
    id: `t${idCounter}`,
    providerId,
    path,
    kind: "directory",
    sizeBytes,
    fileCount: Math.max(1, Math.round(sizeBytes / 48_000)),
    risk,
    label: path.split("/").slice(-1)[0] ?? path,
    permanentOnly: providerId === "trash",
    modifiedAt: new Date(Date.now() - Math.random() * 30 * 86400e3).toISOString(),
    ...extra,
  };
}

/**
 * A scan the size of a real machine, for checking the interface holds up.
 *
 * The measured one had 797 project artifacts across 112 projects and 99 application caches.
 * Turn it on with `?scale=real` — the ordinary mock stays small so the UI is quick to read.
 */
function atRealScale(): ScanResult[] {
  const gb = 1_000_000_000;
  const projects = Array.from({ length: 112 }, (_, p) => `project-${String(p).padStart(3, "0")}`);
  const kinds = [
    "node_modules",
    "Rust target",
    "build",
    "dist",
    "Expo cache",
    "Gradle project cache",
  ];
  const artifacts: CleanupTarget[] = [];
  for (const [p, project] of projects.entries()) {
    const count = 1 + (p % 8);
    for (let i = 0; i < count; i++) {
      artifacts.push(
        target(
          "project_artifacts",
          `${HOME}/code/${project}/${kinds[i % kinds.length]}`,
          ((p % 17) + 1) * 0.4 * gb,
          "low",
          {
            label: `${project}/${kinds[i % kinds.length]}`,
            description: kinds[i % kinds.length],
            group: {
              key: `${HOME}/code/${project}`,
              label: project,
              lastActiveAt: daysAgo((p * 7) % 400),
            },
          },
        ),
      );
    }
  }
  const caches: CleanupTarget[] = Array.from({ length: 99 }, (_, i) =>
    target(
      "user_cache",
      `${HOME}/Library/Caches/com.vendor.app${i}`,
      ((i % 23) + 1) * 90e6,
      i % 17 === 0 ? "protected" : "safe",
    ),
  );
  const build = (
    providerId: string,
    category: ScanResult["category"],
    targets: CleanupTarget[],
  ): ScanResult => ({
    providerId,
    providerName: providerId,
    category,
    targets,
    totalBytes: targets.reduce((a, t) => a + t.sizeBytes, 0),
    totalFiles: targets.reduce((a, t) => a + t.fileCount, 0),
    durationMs: 100,
    issues: [],
  });
  return [
    build("user_cache", "application_cache", caches),
    build("project_artifacts", "developer_files", artifacts),
  ];
}

function fakeResults(providerIds?: string[]): ScanResult[] {
  if (new URLSearchParams(location.search).get("scale") === "real") {
    return atRealScale();
  }
  const gb = 1_000_000_000;
  const all: Record<string, CleanupTarget[]> = {
    user_cache: [
      target("user_cache", `${HOME}/Library/Caches/com.apple.dt.Xcode`, 3.2 * gb, "safe"),
      target("user_cache", `${HOME}/Library/Caches/com.spotify.client`, 1.1 * gb, "safe"),
      target("user_cache", `${HOME}/Library/Caches/com.microsoft.VSCode`, 640e6, "safe"),
      target("user_cache", `${HOME}/Library/Caches/com.apple.bird`, 120e6, "protected"),
    ],
    user_logs: [
      target("user_logs", `${HOME}/Library/Logs/DiagnosticReports`, 210e6, "safe", {
        kind: "directory",
      }),
    ],
    temp_files: [
      target("temp_files", `/var/folders/ab/T/TemporaryItems`, 88e6, "low"),
      target("temp_files", `/var/folders/ab/T/com.google.Chrome.zB9vtG`, 2.1e6, "protected", {
        description: "In use by a running program (Google Chrome)",
      }),
    ],
    trash: [
      target("trash", `${HOME}/.Trash/old-project.zip`, 2.4 * gb, "safe", {
        kind: "file",
        fileCount: 1,
      }),
    ],
    old_installers: [
      target("old_installers", `${HOME}/Downloads/Docker.dmg`, 610e6, "low", {
        kind: "file",
        fileCount: 1,
      }),
    ],
    chromium_cache: [
      target(
        "chromium_cache",
        `${HOME}/Library/Caches/Google/Chrome/Default/Cache`,
        1.9 * gb,
        "safe",
        { label: "Google Chrome · Default · Cache" },
      ),
      target(
        "chromium_cache",
        `${HOME}/Library/Application Support/Arc/User Data/Default/Code Cache`,
        320e6,
        "safe",
        { label: "Arc · Default · Code Cache" },
      ),
    ],
    npm_cache: [target("npm_cache", `${HOME}/.npm/_cacache`, 2.1 * gb, "safe")],
    pnpm_store: [target("pnpm_store", `${HOME}/Library/pnpm/store`, 4.6 * gb, "low")],
    gradle_cache: [
      target("gradle_cache", `${HOME}/.gradle/caches`, 3.8 * gb, "low", { label: "Gradle caches" }),
    ],
    cargo_cache: [
      target("cargo_cache", `${HOME}/.cargo/registry/cache`, 1.4 * gb, "low", {
        label: "Crate archives",
      }),
      target("cargo_cache", `${HOME}/.cargo/registry/src`, 2.2 * gb, "low", {
        label: "Extracted crate sources",
      }),
    ],
    xcode_derived_data: [
      target(
        "xcode_derived_data",
        `${HOME}/Library/Developer/Xcode/DerivedData/Prune-abcdef`,
        5.1 * gb,
        "safe",
      ),
      target(
        "xcode_derived_data",
        `${HOME}/Library/Developer/Xcode/DerivedData/ModuleCache.noindex`,
        1.3 * gb,
        "safe",
      ),
    ],
    xcode_archives: [
      target(
        "xcode_archives",
        `${HOME}/Library/Developer/Xcode/Archives/2026-08-12`,
        900e6,
        "medium",
      ),
    ],
    project_artifacts: [
      target("project_artifacts", `${HOME}/Projects/web/node_modules`, 1.7 * gb, "low", {
        label: "web/node_modules",
        description: "node_modules",
        group: { key: `${HOME}/Projects/web`, label: "web", lastActiveAt: daysAgo(3) },
      }),
      target("project_artifacts", `${HOME}/Projects/web/dist`, 220e6, "low", {
        label: "web/dist",
        description: "dist",
        group: { key: `${HOME}/Projects/web`, label: "web", lastActiveAt: daysAgo(3) },
      }),
      target("project_artifacts", `${HOME}/Projects/prune/target`, 6.2 * gb, "low", {
        label: "prune/target",
        description: "Rust target",
        group: { key: `${HOME}/Projects/prune`, label: "prune", lastActiveAt: daysAgo(1) },
      }),
      target("project_artifacts", `${HOME}/Projects/old-prototype/node_modules`, 3.4 * gb, "low", {
        label: "old-prototype/node_modules",
        description: "node_modules",
        group: {
          key: `${HOME}/Projects/old-prototype`,
          label: "old-prototype",
          lastActiveAt: daysAgo(287),
        },
      }),
      target("project_artifacts", `${HOME}/Projects/api/.venv`, 480e6, "medium", {
        group: { key: `${HOME}/Projects/api`, label: "api", lastActiveAt: daysAgo(64) },
        label: "api/.venv",
        description: "Python virtualenv",
      }),
    ],
    ai_hugging_face: [
      target(
        "ai_hugging_face",
        `${HOME}/.cache/huggingface/hub/models--black-forest-labs--FLUX.1-dev`,
        23.8 * gb,
        "medium",
      ),
      target(
        "ai_hugging_face",
        `${HOME}/.cache/huggingface/hub/models--openai--whisper-large-v3`,
        3.1 * gb,
        "medium",
      ),
    ],
    ai_dot_cache: [target("ai_dot_cache", `${HOME}/.cache/node-gyp`, 210e6, "high")],
    ai_ollama: [
      target(
        "ai_ollama",
        `${HOME}/.ollama/models/manifests/registry.ollama.ai/library/llama3.1/8b`,
        4.9 * gb,
        "protected",
        {
          kind: "file",
          label: "llama3.1:8b",
          description: "Remove it with `ollama rm llama3.1:8b`.",
        },
      ),
      target(
        "ai_ollama",
        `${HOME}/.ollama/models/manifests/registry.ollama.ai/library/qwen2.5-coder/14b`,
        0.2 * gb,
        "protected",
        {
          kind: "file",
          label: "qwen2.5-coder:14b",
          description:
            "Remove it with `ollama rm qwen2.5-coder:14b`. It also uses 9.0 GB it shares with other models, freed only when the last of them is removed.",
        },
      ),
      target(
        "ai_ollama",
        `${HOME}/.ollama/models/blobs/sha256-ac3d1ba8aa77`,
        9.0 * gb,
        "protected",
        {
          kind: "file",
          label: "Shared by qwen2.5-coder:14b and qwen2.5-coder:14b-instruct",
          description:
            "Model files these models have in common. They are freed only when every one of them has been removed with `ollama rm`.",
        },
      ),
      target(
        "ai_ollama",
        `${HOME}/.ollama/models/blobs/sha256-5f1e0c2b9d44`,
        1.3 * gb,
        "protected",
        {
          kind: "file",
          label: "37 files no model uses",
          description:
            "No model Ollama lists names these files. An interrupted or replaced download usually leaves them. Prune does not remove them, because during a pull Ollama writes files before the model that names them exists.",
        },
      ),
    ],
    ai_codex_history: [
      target("ai_codex_history", `${HOME}/.codex/sessions`, 1.2 * gb, "protected", {
        label: "Conversations",
      }),
      target("ai_codex_history", `${HOME}/.codex/worktrees/4f1a`, 2.6 * gb, "protected"),
    ],
  };
  return PROVIDERS.filter((p) => p.available)
    .filter((p) => !providerIds || providerIds.includes(p.id))
    .map((p) => {
      const targets = all[p.id] ?? [];
      return {
        providerId: p.id,
        providerName: p.name,
        category: p.category,
        targets,
        totalBytes: targets.reduce((a, t) => a + t.sizeBytes, 0),
        protectedBytes: targets
          .filter((t) => t.risk === "protected")
          .reduce((a, t) => a + t.sizeBytes, 0),
        totalFiles: targets.reduce((a, t) => a + t.fileCount, 0),
        durationMs: 120,
        issues:
          p.id === "user_cache"
            ? [
                {
                  path: `${HOME}/Library/Caches/com.apple.Safari`,
                  message: "Operation not permitted",
                },
              ]
            : [],
      };
    });
}

const sessions = new Map<string, ScanSession>();
const diskScans = new Map<string, { root: string; cancelled: boolean }>();
const duplicateReports = new Map<string, DuplicateReport>();

/** Sample duplicates under `root`, shaped like the engine's report. */
function mockDuplicates(scanId: string, root: string): DuplicateReport {
  const day = 86400e3;
  const ago = (days: number) => new Date(Date.now() - days * day).toISOString();
  let n = 0;
  const copy = (
    path: string,
    bytes: number,
    days: number,
    extra: { keep?: boolean; staysBecause?: string; reclaimableBytes?: number } = {},
  ) => ({
    targetId: `${scanId}-copy-${n++}`,
    path: `${root}/${path}`,
    modifiedAt: ago(days),
    reclaimableBytes: extra.reclaimableBytes ?? bytes,
    keep: extra.keep ?? false,
    ...(extra.staysBecause ? { staysBecause: extra.staysBecause } : {}),
  });
  const group = (sizeBytes: number, copies: ReturnType<typeof copy>[]) => ({
    key: copies[0]?.targetId ?? "",
    sizeBytes,
    copies,
    reclaimableBytes: copies
      .filter((c) => !c.keep && !c.staysBecause)
      .reduce((a, c) => a + c.reclaimableBytes, 0),
  });
  const iso = 8_482_547_712;
  const groups = [
    group(iso, [
      copy("Downloads/Win11_24H2_Korean_Arm64.iso", iso, 41, { keep: true }),
      copy("VMs/installers/Win11_24H2_Korean_Arm64.iso", iso, 12),
    ]),
    group(2_100_000_000, [
      copy("Movies/Family trip 2025.mov", 2_100_000_000, 400, { keep: true }),
      copy("Desktop/Family trip 2025.mov", 2_100_000_000, 90),
      copy("Documents/backup/Family trip 2025 copy.mov", 2_100_000_000, 30, {
        reclaimableBytes: 0,
      }),
    ]),
    group(1_380_000_000, [
      copy("Projects/game/reference/UnityDataAssetPack.apk", 1_380_000_000, 49),
      copy("Projects/old-game/artifacts/UnityDataAssetPack.apk", 1_380_000_000, 49, {
        keep: true,
      }),
    ]),
    group(416_000_000, [
      copy("Downloads/proposal-final.zip", 416_000_000, 113),
      copy("Documents/clients/proposal-final.zip", 416_000_000, 120, { keep: true }),
    ]),
    group(214_000_000, [
      copy("Downloads/libtorch_cpu.dylib", 214_000_000, 20),
      copy(
        "Projects/ml/.venv/lib/python3.12/site-packages/torch/lib/libtorch_cpu.dylib",
        214_000_000,
        60,
        {
          staysBecause: "part of a Python environment",
        },
      ),
    ]),
  ];
  return {
    scanId,
    root,
    status: "completed",
    startedAt: ago(0),
    durationMs: 18_400,
    minBytes: 1_000_000,
    filesExamined: 612_000,
    bytesRead: 31_400_000_000,
    groups,
    reclaimableBytes: groups.reduce((a, g) => a + g.reclaimableBytes, 0),
    truncated: false,
    issues: [],
  };
}

/** The copies as a session, offered ones at medium and the rest protected, as the engine does. */
function registerDuplicateSession(report: DuplicateReport) {
  const targets: CleanupTarget[] = report.groups.flatMap((g) => {
    const anchor = g.copies.find((c) => c.keep) ?? g.copies.find((c) => c.staysBecause);
    return g.copies.map((c): CleanupTarget => {
      const offered = !c.keep && !c.staysBecause;
      return {
        id: c.targetId,
        providerId: "duplicate_files",
        path: c.path,
        kind: "file",
        sizeBytes: c.reclaimableBytes,
        fileCount: 1,
        risk: offered ? "medium" : "protected",
        label: c.path.split("/").at(-1) ?? c.path,
        description: offered ? `Same content as ${anchor?.path}` : "The copy that stays",
        modifiedAt: c.modifiedAt,
        permanentOnly: false,
        group: { key: g.key, label: anchor?.path.split("/").at(-1) ?? "" },
        ...(offered && anchor
          ? { duplicateOf: { path: anchor.path, len: g.sizeBytes, ownLen: g.sizeBytes } }
          : {}),
      };
    });
  });
  sessions.set(report.scanId, {
    id: report.scanId,
    status: "completed",
    startedAt: report.startedAt,
    finishedAt: report.startedAt,
    results: [
      {
        providerId: "duplicate_files",
        providerName: "Duplicate Files",
        category: "duplicate_files",
        targets,
        totalBytes: targets.reduce((a, t) => a + t.sizeBytes, 0),
        totalFiles: targets.length,
        durationMs: report.durationMs,
        issues: [],
      },
    ],
    totalBytes: 0,
    totalFiles: 0,
  });
}

/** Drops removed copies and spent groups, as `DuplicateReport::forget_removed` does. */
function forgetMockDuplicates(scanId: string, removed: Set<string>) {
  const report = duplicateReports.get(scanId);
  if (!report) return;
  report.groups = report.groups
    .map((g) => {
      const copies = g.copies.filter(
        (c) => !(removed.has(c.targetId) && !c.keep && !c.staysBecause),
      );
      const reclaimableBytes = copies
        .filter((c) => !c.keep && !c.staysBecause)
        .reduce((a, c) => a + c.reclaimableBytes, 0);
      return { ...g, copies, reclaimableBytes };
    })
    .filter((g) => g.copies.length > 1 && g.reclaimableBytes > 0);
  report.reclaimableBytes = report.groups.reduce((a, g) => a + g.reclaimableBytes, 0);
}

/** Processes the mock refuses to stop, mirroring the engine's protection rules. */
const MOCK_REASON = "part of the operating system; stopping it would take the machine down";
const MOCK_PROTECTED = new Map<number, string>();
const mockStopped = new Set<number>();

const mockDockerPruned = new Set<string>();
function mockDockerUsage(scale: number) {
  const gb = 1e9;
  const entries = [
    {
      kind: "images" as const,
      label: "Images",
      note: "Unused images are re-pulled or rebuilt when needed.",
      totalCount: 24,
      activeCount: 3,
      sizeBytes: 12.4 * gb,
      reclaimableBytes: 9.1 * gb * scale,
      reclaimableByPrune: true,
    },
    {
      kind: "containers" as const,
      label: "Containers",
      note: "Stopped containers. Running ones are never touched.",
      totalCount: 7,
      activeCount: 2,
      sizeBytes: 4.2 * gb,
      reclaimableBytes: 3.8 * gb * scale,
      reclaimableByPrune: true,
    },
    {
      kind: "volumes" as const,
      label: "Volumes",
      note: "Volumes hold data such as databases. Prune never removes these.",
      totalCount: 11,
      activeCount: 4,
      sizeBytes: 8.4 * gb,
      reclaimableBytes: 2.1 * gb,
      reclaimableByPrune: false,
    },
    {
      kind: "build_cache" as const,
      label: "Build cache",
      note: "Layers from past builds. The next build is slower.",
      totalCount: 132,
      activeCount: 0,
      sizeBytes: 6.8 * gb,
      reclaimableBytes: 6.8 * gb * scale,
      reclaimableByPrune: true,
    },
  ];
  return {
    entries,
    totalBytes: entries.reduce((a, e) => a + e.sizeBytes, 0),
    reclaimableBytes: entries
      .filter((e) => e.reclaimableByPrune)
      .reduce((a, e) => a + e.reclaimableBytes, 0),
  };
}

let mockProjectRoots: string[] = [];
let mockProtectedPaths: string[] = [];
let mockMenuBar = { menuBarIcon: true, keepInMenuBar: false };

/** The backend's rule: a path is kept if it is, is inside, or contains a protected path. */
function mockProtection(path: string): string | null {
  for (const kept of mockProtectedPaths) {
    if (path === kept || path.startsWith(`${kept}/`)) return "you protected this";
    if (kept.startsWith(`${path}/`)) return "contains something you protected";
  }
  return null;
}

function withMockProtections(results: ScanResult[]): ScanResult[] {
  return results.map((r) => ({
    ...r,
    targets: r.targets.map((t) => {
      const reason = mockProtection(t.path);
      return reason ? { ...t, risk: "protected" as const, description: reason } : t;
    }),
  }));
}
function mockSettings() {
  return {
    settings: {
      projectRoots: mockProjectRoots,
      protectedPaths: mockProtectedPaths,
      ...mockMenuBar,
    },
    effectiveProjectRoots: mockProjectRoots.length
      ? mockProjectRoots
      : [`${HOME}/Projects`, `${HOME}/Desktop`],
    projectRootsConfigured: mockProjectRoots.length > 0,
    homeDir: HOME,
    problem: null,
  };
}

const MOCK_STARTUP: StartupItem[] = [
  {
    id: "su-docker",
    name: "Docker Desktop",
    label: "com.docker.helper",
    path: `${HOME}/Library/LaunchAgents/com.docker.helper.plist`,
    command:
      "/Applications/Docker.app/Contents/MacOS/Docker Desktop.app/Contents/MacOS/Docker Desktop",
    enabled: true,
    source: "launch_agent",
    scope: "user",
    trigger: "at_login",
    canToggle: true,
  },
  {
    id: "su-drive",
    name: "Google Drive",
    label: "com.google.drivefs",
    path: `${HOME}/Library/LaunchAgents/com.google.drivefs.plist`,
    command: "/Applications/Google Drive.app/Contents/MacOS/Google Drive",
    enabled: true,
    source: "launch_agent",
    scope: "user",
    trigger: "at_login",
    canToggle: true,
  },
  {
    id: "su-keystone",
    name: "Keystone Agent",
    label: "com.google.keystone.agent",
    path: `${HOME}/Library/LaunchAgents/com.google.keystone.agent.plist`,
    command: `${HOME}/Library/Google/GoogleSoftwareUpdate/GoogleSoftwareUpdate.bundle/Contents/MacOS/GoogleSoftwareUpdateAgent`,
    enabled: true,
    source: "launch_agent",
    scope: "user",
    trigger: "scheduled",
    canToggle: true,
  },
  {
    id: "su-spotify",
    name: "Spotify Web Helper",
    label: "com.spotify.webhelper",
    path: `${HOME}/Library/LaunchAgents/com.spotify.webhelper.plist`,
    command: "/Applications/Spotify.app/Contents/MacOS/Spotify --autostart",
    enabled: false,
    source: "launch_agent",
    scope: "user",
    trigger: "at_login",
    canToggle: true,
  },
  {
    id: "su-adobe",
    name: "Adobe Updater",
    label: "com.adobe.updater",
    path: `${HOME}/Library/LaunchAgents/com.adobe.updater.plist`,
    command: "/Library/Application Support/Adobe/Updater/Adobe Updater",
    enabled: true,
    source: "launch_agent",
    scope: "user",
    trigger: "keep_alive",
    canToggle: true,
  },
  {
    id: "su-vendor",
    name: "Vendor Daemon",
    label: "com.vendor.daemon",
    path: "/Library/LaunchDaemons/com.vendor.daemon.plist",
    command: "/usr/local/bin/vendord",
    enabled: true,
    source: "launch_daemon",
    scope: "system",
    trigger: "keep_alive",
    canToggle: false,
    reason: "Installed for all users; change it with administrator rights.",
  },
];

const MOCK_APPS: ApplicationInfo[] = [
  {
    id: "app-vscode",
    name: "Visual Studio Code",
    path: "/Applications/Visual Studio Code.app",
    version: "1.104.0",
    bundleId: "com.microsoft.VSCode",
    source: "applications",
    isSystem: false,
  },
  // Kept alongside the current one, which is ordinary and is exactly the case where the
  // leftovers belong to neither copy on its own.
  {
    id: "app-vscode-old",
    name: "Visual Studio Code-1.98-backup",
    path: "/Applications/Visual Studio Code-1.98-backup.app",
    version: "1.98.2",
    bundleId: "com.microsoft.VSCode",
    source: "applications",
    isSystem: false,
  },
  {
    id: "app-docker",
    name: "Docker",
    path: "/Applications/Docker.app",
    version: "4.44.1",
    bundleId: "com.docker.docker",
    source: "applications",
    isSystem: false,
  },
  {
    id: "app-xcode",
    name: "Xcode",
    path: "/Applications/Xcode.app",
    version: "26.0",
    bundleId: "com.apple.dt.Xcode",
    source: "applications",
    isSystem: true,
  },
  {
    id: "app-slack",
    name: "Slack",
    path: "/Applications/Slack.app",
    version: "4.45.64",
    bundleId: "com.tinyspeck.slackmacgap",
    source: "applications",
    isSystem: false,
  },
  {
    id: "app-spotify",
    name: "Spotify",
    path: "/Applications/Spotify.app",
    version: "1.2.70",
    bundleId: "com.spotify.client",
    source: "applications",
    isSystem: false,
  },
  {
    id: "app-figma",
    name: "Figma",
    path: `${HOME}/Applications/Figma.app`,
    version: "125.3",
    bundleId: "com.figma.Desktop",
    source: "user_applications",
    isSystem: false,
  },
  {
    id: "app-safari",
    name: "Safari",
    path: "/Applications/Safari.app",
    version: "26.0",
    bundleId: "com.apple.Safari",
    source: "applications",
    isSystem: true,
  },
];
const MOCK_APP_SIZES: Record<string, number> = {
  "app-vscode": 620e6,
  "app-vscode-old": 590e6,
  "app-docker": 1.9e9,
  "app-xcode": 31e9,
  "app-slack": 410e6,
  "app-spotify": 380e6,
  "app-figma": 290e6,
  "app-safari": 30e6,
};

function mockAppDetail(app: ApplicationInfo): AppDetail {
  const lib = `${HOME}/Library`;
  const bid = app.bundleId ?? app.name;
  const t = (
    kind: AppDetail["items"][number]["kind"],
    label: string,
    path: string,
    size: number,
    risk: CleanupTarget["risk"],
  ) => ({
    kind,
    kindLabel: label,
    target: {
      id: `${app.id}:${kind}`,
      providerId: "uninstaller",
      path,
      kind: "directory" as const,
      sizeBytes: size,
      fileCount: Math.max(1, Math.round(size / 60_000)),
      risk,
      label: path.split("/").pop() ?? path,
      description: label,
      permanentOnly: false,
      modifiedAt: new Date(Date.now() - 5 * 86400e3).toISOString(),
    },
  });
  const size = MOCK_APP_SIZES[app.id] ?? 200e6;
  const items = [
    t("application", "Application", app.path, size, app.isSystem ? "protected" : "medium"),
    t("caches", "Caches", `${lib}/Caches/${bid}`, size * 0.6, "safe"),
    t(
      "application_support",
      "Application Support",
      `${lib}/Application Support/${app.name === "Visual Studio Code" ? "Code" : bid}`,
      size * 0.9,
      "medium",
    ),
    t("preferences", "Preferences", `${lib}/Preferences/${bid}.plist`, 12e3, "low"),
    t(
      "saved_state",
      "Saved State",
      `${lib}/Saved Application State/${bid}.savedState`,
      240e3,
      "safe",
    ),
    t("web_kit", "WebKit Storage", `${lib}/WebKit/${bid}`, 8e6, "safe"),
    t("logs", "Logs", `${lib}/Logs/${app.name}`, 30e6, "safe"),
  ];
  // Other installed copies answering to the same identifier. Their shared data belongs to no
  // single copy, so it is reported as protected.
  const sharedWith = MOCK_APPS.filter(
    (other) => other.id !== app.id && other.bundleId && other.bundleId === app.bundleId,
  ).map((other) => other.path);
  if (sharedWith.length > 0) {
    for (const item of items) {
      if (item.kind !== "application") item.target.risk = "protected";
    }
  }
  const totalBytes = items.reduce((a, i) => a + i.target.sizeBytes, 0);
  return {
    app: { ...app, sizeBytes: size },
    items,
    totalBytes,
    leftoverBytes: totalBytes - size,
    sharedWith,
  };
}

function mockLargeFiles(root: string): LargeFile[] {
  const gb = 1e9;
  const mk = (
    rel: string,
    size: number,
    ext: string,
    risk: LargeFile["risk"] = "medium",
  ): LargeFile => ({
    targetId: `lf-${rel.replace(/[^a-z0-9]/gi, "_")}`,
    path: `${root}/${rel}`,
    name: rel.split("/").pop() ?? rel,
    sizeBytes: size,
    modifiedAt: new Date(Date.now() - 12 * 86400e3).toISOString(),
    extension: ext,
    risk,
  });
  return [
    mk("Virtual Machines/Windows 11.utm/Data/disk.qcow2", 12.4 * gb, "qcow2"),
    mk(
      "Library/Containers/com.docker.docker/Data/vms/0/data/Docker.raw",
      8.2 * gb,
      "raw",
      "protected",
    ),
    mk(
      "Library/Developer/Xcode/Archives/2026-08-27/Prune.xcarchive/dSYMs/all.dSYM",
      6.8 * gb,
      "dsym",
    ),
    mk("Movies/screen-recording-2026-07-01.mov", 4.2 * gb, "mov"),
    mk("Downloads/dataset-v3.zip", 3.8 * gb, "zip"),
    mk("Downloads/Xcode_26.xip", 3.1 * gb, "xip"),
    mk("Projects/ml/checkpoints/model-final.safetensors", 2.6 * gb, "safetensors"),
    mk("Downloads/ubuntu-24.04-live-server-arm64.iso", 1.9 * gb, "iso"),
    mk("Library/Caches/com.apple.dt.Xcode/Downloads/ios-simulator.dmg", 1.2 * gb, "dmg"),
    mk(
      "Pictures/Photos Library.photoslibrary/database/Photos.sqlite",
      620e6,
      "sqlite",
      "protected",
    ),
    mk("Documents/thesis/figures/render.blend", 340e6, "blend"),
  ];
}

function mockNode(root: string, path: string): DiskNodeView {
  const node = (
    name: string,
    p: string,
    size: number,
    files: number,
    dirs: number,
    childDirs = 4,
    own = 0,
  ): DiskNode => ({
    name,
    path: p,
    sizeBytes: size,
    fileCount: files,
    dirCount: dirs,
    childDirs,
    ownFileBytes: own,
  });
  const rel = path === root ? "" : path.slice(root.length + 1);
  const crumbs: DiskNode[] = [];
  let acc = root;
  if (rel) {
    crumbs.push(node(root.split("/").pop() ?? root, root, 382e9, 1_204_000, 88_000));
    const parts = rel.split("/");
    for (let i = 0; i < parts.length - 1; i++) {
      acc = `${acc}/${parts[i]}`;
      crumbs.push(node(parts[i] ?? "", acc, 184e9 / (i + 1), 500_000, 30_000));
    }
  }
  const depth = rel ? rel.split("/").length : 0;
  const scale = 1 / (depth + 1);
  const children =
    depth > 3
      ? []
      : [
          node("Projects", `${path}/Projects`, 184e9 * scale, 820_000, 40_000),
          node("Library", `${path}/Library`, 96e9 * scale, 300_000, 32_000),
          node("Downloads", `${path}/Downloads`, 42e9 * scale, 1_200, 40),
          node("Movies", `${path}/Movies`, 22e9 * scale, 140, 6),
          node("Documents", `${path}/Documents`, 22e9 * scale, 50_000, 4_000),
          node("Pictures", `${path}/Pictures`, 9e9 * scale, 30_000, 300),
          node(".cache", `${path}/.cache`, 4e9 * scale, 3_000, 200),
        ];
  const size = children.reduce((a, c) => a + c.sizeBytes, 0) + 3e9 * scale;
  return {
    node: node(
      path.split("/").pop() ?? path,
      path,
      size,
      1_204_000 * scale,
      88_000 * scale,
      children.length,
      3e9 * scale,
    ),
    children,
    breadcrumbs: crumbs,
  };
}
const plans = new Map<string, CleanupPlan>();
const ops: OperationRecord[] = [];
let cpu = 18;

/// The process list the mock serves, and the pid → name mapping derived from it.
///
/// Stopping checks the name, so both sides have to agree on which pid is which — the same
/// question the engine asks the real system.
const MOCK_PROCESS_NAMES = [
  "WindowServer",
  "Google Chrome Helper",
  "Xcode",
  "node",
  "cargo",
  "Docker",
  "Spotify",
  "Finder",
  "kernel_task",
  "Code Helper (Plugin)",
];

function mockProcessName(pid: number): string | undefined {
  if (pid < 100 || (pid - 100) % 7 !== 0) return undefined;
  return MOCK_PROCESS_NAMES[((pid - 100) / 7) % MOCK_PROCESS_NAMES.length];
}

/**
 * `?platform=windows` makes the browser mock report itself as Windows, so the wording and
 * layout that differ there can be looked at without a Windows machine. Anything else is macOS.
 */
function mockPlatform(): "macos" | "windows" {
  return new URLSearchParams(location.search).get("platform") === "windows" ? "windows" : "macos";
}

export const mockBackend: Backend = {
  async appGetMeta() {
    return {
      name: "Prune",
      version: "0.1.0-mock",
      coreVersion: "0.1.0",
      platform: mockPlatform(),
      arch: "aarch64",
      debug: true,
      operationLogPath: `${HOME}/Library/Application Support/app.bonjin.prune/operations.jsonl`,
    };
  },
  async appGetPermissions() {
    return {
      fullDiskAccess: "denied" as const,
      blocked: ["Trash", "Safari data"],
      howToGrant:
        "System Settings → Privacy & Security → Full Disk Access, then add Prune and restart it.",
    };
  },
  async providersCustomIssues() {
    return [{ id: "old_entry", message: "unknown location '{nowhere}' in \"{nowhere}/x\"" }];
  },
  async appOpenPrivacySettings() {
    console.info("[mock] open privacy settings");
  },
  async systemGetInfo() {
    const windows = mockPlatform() === "windows";
    return {
      platform: mockPlatform(),
      osName: windows ? "Windows" : "macOS",
      osVersion: windows ? "11" : "26.0",
      kernelVersion: "25.0.0",
      hostname: "dev-mac",
      arch: "aarch64",
      cpuBrand: "Apple M4 Pro",
      physicalCores: 12,
      logicalCores: 12,
      totalMemoryBytes: 32 * 1024 ** 3,
      homeDir: HOME,
    };
  },
  async systemGetSnapshot() {
    cpu = Math.min(95, Math.max(3, cpu + (Math.random() - 0.5) * 12));
    return {
      cpu: {
        usagePercent: cpu,
        perCorePercent: Array.from({ length: 12 }, () =>
          Math.max(0, cpu + (Math.random() - 0.5) * 40),
        ),
      },
      memory: {
        totalBytes: 32 * 1024 ** 3,
        usedBytes: 12.4 * 1024 ** 3,
        availableBytes: 19.6 * 1024 ** 3,
        swapTotalBytes: 2 * 1024 ** 3,
        swapUsedBytes: 0.3 * 1024 ** 3,
      },
      disks: [
        {
          name: "Macintosh HD",
          mountPoint: "/",
          fileSystem: "apfs",
          totalBytes: 1_000_000_000_000,
          availableBytes: 618_000_000_000,
          isRemovable: false,
          isPrimary: true,
        },
        {
          name: "Backup",
          mountPoint: "/Volumes/Backup",
          fileSystem: "apfs",
          totalBytes: 2_000_000_000_000,
          availableBytes: 900_000_000_000,
          isRemovable: true,
          isPrimary: false,
        },
      ],
      network: {
        downBytesPerSec: Math.round(400_000 + Math.random() * 3_000_000),
        upBytesPerSec: Math.round(50_000 + Math.random() * 400_000),
        totalReceivedBytes: 184_000_000_000,
        totalTransmittedBytes: 22_000_000_000,
      },
      uptimeSeconds: 3 * 86400 + 4 * 3600,
      processCount: 612,
      battery: {
        percent: 82,
        pluggedIn: false,
        charging: false,
        minutesRemaining: 312,
        cycleCount: 135,
        designCycleCount: 1000,
        capacityPercent: 92.4,
      },
      temperatures: { cpuCelsius: 52 + Math.random() * 6, batteryCelsius: 31, storageCelsius: 41 },
      accessories: [
        { name: "Magic Mouse", part: null, percent: 64 },
        { name: "AirPods Pro", part: "left", percent: 80 },
        { name: "AirPods Pro", part: "right", percent: 79 },
        { name: "AirPods Pro", part: "case", percent: 50 },
      ],
      gpus: [
        {
          name: "Apple M3 Pro",
          usagePercent: 8 + Math.random() * 20,
          memoryUsedBytes: 1.3e9,
          memoryTotalBytes: null,
          coreCount: 18,
        },
      ],
    };
  },
  async systemStopProcess(pid, mode, name) {
    const target = MOCK_PROTECTED.get(pid);
    if (target) throw { code: "other", message: `${target} cannot be stopped: ${MOCK_REASON}` };
    // Mirrors the engine: an id that now belongs to something else is refused.
    const current = mockProcessName(pid);
    if (name && current && current !== name) {
      throw {
        code: "other",
        message: `process ${pid} is now ${current}, not ${name}; nothing was stopped`,
      };
    }
    mockStopped.add(pid);
    console.info("[mock] stop", pid, mode);
  },
  async systemListProcesses(limit = 50) {
    const names = MOCK_PROCESS_NAMES;
    const critical = new Set(["WindowServer", "Finder", "kernel_task"]);
    return Array.from({ length: limit }, (_, i) => {
      const pid = 100 + i * 7;
      const name = names[i % names.length] ?? "proc";
      const isProtected = critical.has(name);
      if (isProtected) MOCK_PROTECTED.set(pid, name);
      return {
        pid,
        name,
        cpuPercent: Math.max(0, 40 - i * 3 + Math.random() * 3),
        memoryBytes: (900 - i * 40) * 1e6,
        user: "developer",
        parentPid: 1,
        canTerminate: !isProtected,
        protectedReason: isProtected ? MOCK_REASON : undefined,
      };
    }).filter((p) => !mockStopped.has(p.pid));
  },
  async cleanerListProviders() {
    return PROVIDERS;
  },
  async cleanerStartScan(providerIds) {
    const id = `scan-${Date.now()}`;
    const results = withMockProtections(fakeResults(providerIds));
    sessions.set(id, {
      id,
      status: "running",
      startedAt: new Date().toISOString(),
      results: [],
      totalBytes: 0,
      totalFiles: 0,
    });
    let done = 0;
    results.forEach((r, i) => {
      const steps = 4;
      for (let s = 1; s <= steps; s++) {
        setTimeout(
          () => {
            const session = sessions.get(id);
            if (!session || session.status === "cancelled") return;
            emit("prune://scan-progress", {
              scanId: id,
              providerId: r.providerId,
              scannedFiles: Math.round((r.totalFiles * s) / steps),
              discoveredBytes: Math.round((r.totalBytes * s) / steps),
              currentPath: r.targets[0]?.path,
              providersDone: done,
              providersTotal: results.length,
            });
            if (s === steps) done += 1;
          },
          150 * i + 120 * s,
        );
      }
    });
    setTimeout(
      () => {
        const session = sessions.get(id);
        if (!session || session.status === "cancelled") return;
        const finished: ScanSession = {
          ...session,
          status: "completed",
          finishedAt: new Date().toISOString(),
          results,
          totalBytes: results.reduce((a, r) => a + r.totalBytes, 0),
          protectedBytes: results.reduce((a, r) => a + (r.protectedBytes ?? 0), 0),
          totalFiles: results.reduce((a, r) => a + r.totalFiles, 0),
        };
        sessions.set(id, finished);
        emit("prune://scan-completed", finished);
      },
      150 * results.length + 700,
    );
    return id;
  },
  async cleanerCancelScan(scanId) {
    const s = sessions.get(scanId);
    if (s) {
      const cancelled: ScanSession = {
        ...s,
        status: "cancelled",
        finishedAt: new Date().toISOString(),
      };
      sessions.set(scanId, cancelled);
      emit("prune://scan-completed", cancelled);
    }
  },
  async cleanerGetScan(scanId) {
    const s = sessions.get(scanId);
    if (!s) throw { code: "unknown_scan", message: scanId };
    return s;
  },
  async cleanerPreview(scanId, targetIds, mode) {
    const s = sessions.get(scanId);
    if (!s) throw { code: "unknown_scan", message: scanId };
    const all = s.results.flatMap((r) => r.targets);
    // Asked again here, as the backend's policy is: a protection added after the scan counts.
    const keptBecause = (t: CleanupTarget) =>
      t.risk === "protected" ? "protected" : mockProtection(t.path);
    const chosen = all.filter((t) => targetIds.includes(t.id));
    const targets = chosen.filter((t) => !keptBecause(t));
    const blocked = chosen
      .filter((t) => keptBecause(t))
      .map((t) => ({ targetId: t.id, path: t.path, reason: keptBecause(t) ?? "protected" }));
    const plan: CleanupPlan = {
      id: `plan-${Date.now()}`,
      scanId,
      mode,
      createdAt: new Date().toISOString(),
      targets,
      blocked,
      totalBytes: targets.reduce((a, t) => a + t.sizeBytes, 0),
      fileCount: targets.reduce((a, t) => a + t.fileCount, 0),
      directoryCount: targets.filter((t) => t.kind === "directory").length,
    };
    plans.set(plan.id, plan);
    return plan;
  },
  async cleanerExecute(planId) {
    const plan = plans.get(planId);
    if (!plan) throw { code: "unknown_plan", message: planId };
    plans.delete(planId);
    // Asked again immediately before removal, as the backend's policy is.
    const kept = plan.targets.filter((t) => mockProtection(t.path));
    const going = plan.targets.filter((t) => !mockProtection(t.path));
    let removed = 0;
    for (let i = 0; i < going.length; i++) {
      await new Promise((r) => setTimeout(r, 120));
      removed += going[i]?.sizeBytes ?? 0;
      emit("prune://cleanup-progress", {
        planId,
        done: i + 1,
        total: going.length,
        currentPath: going[i]?.path ?? "",
        removedBytes: removed,
      });
    }
    const session = sessions.get(plan.scanId);
    if (session) {
      const ids = new Set(going.map((t) => t.id));
      session.results = session.results
        .map((r) => ({ ...r, targets: r.targets.filter((t) => !ids.has(t.id)) }))
        .map((r) => ({
          ...r,
          totalBytes: r.targets.reduce((a, t) => a + t.sizeBytes, 0),
          totalFiles: r.targets.reduce((a, t) => a + t.fileCount, 0),
        }));
      session.totalBytes = session.results.reduce((a, r) => a + r.totalBytes, 0);
      session.totalFiles = session.results.reduce((a, r) => a + r.totalFiles, 0);
    }
    forgetMockDuplicates(plan.scanId, new Set(going.map((t) => t.id)));
    const result: CleanupResult = {
      operationId: `op-${Date.now()}`,
      planId,
      mode: plan.mode,
      status: kept.length === 0 ? "success" : going.length === 0 ? "failed" : "partial",
      startedAt: plan.createdAt,
      finishedAt: new Date().toISOString(),
      removedTargets: going.length,
      removedFiles: going.reduce((a, t) => a + t.fileCount, 0),
      removedBytes: removed,
      failed: kept.map((t) => ({
        targetId: t.id,
        path: t.path,
        error: `kept: ${mockProtection(t.path)}`,
      })),
    };
    ops.unshift({
      id: result.operationId,
      at: result.finishedAt,
      title:
        going.length === 1
          ? `Clean ${going[0]?.label}`
          : `Clean ${new Set(going.map((t) => t.providerId)).size} categories`,
      mode: plan.mode,
      status: result.status,
      removedTargets: result.removedTargets,
      removedFiles: result.removedFiles,
      removedBytes: result.removedBytes,
      failedCount: kept.length,
      providers: [...new Set(going.map((t) => t.providerId))],
    });
    return result;
  },
  async diskStartScan(root) {
    const id = `disk-${Date.now()}`;
    const base = root && root.trim() ? root.trim() : HOME;
    diskScans.set(id, { root: base, cancelled: false });
    const total = 382e9;
    for (let s = 1; s <= 6; s++) {
      setTimeout(() => {
        const d = diskScans.get(id);
        if (!d || d.cancelled) return;
        emit("prune://disk-progress", {
          scanId: id,
          files: Math.round((1_204_000 * s) / 6),
          bytes: Math.round((total * s) / 6),
          dirs: Math.round((88_000 * s) / 6),
          currentPath: `${base}/Library/Developer/Xcode/DerivedData/item-${s}`,
        });
      }, 180 * s);
    }
    setTimeout(
      () => {
        const d = diskScans.get(id);
        if (!d || d.cancelled) return;
        const summary: DiskSummary = {
          scanId: id,
          root: base,
          status: "completed",
          totalBytes: total,
          fileCount: 1_204_000,
          dirCount: 88_000,
          durationMs: 1200,
          largeFileCount: mockLargeFiles(base).length,
          issueCount: 2,
          topExtensions: [
            { extension: "(none)", bytes: 96e9, count: 402_000 },
            { extension: "o", bytes: 61e9, count: 210_000 },
            { extension: "dmg", bytes: 24e9, count: 60 },
            { extension: "mov", bytes: 22e9, count: 140 },
            { extension: "js", bytes: 18e9, count: 380_000 },
            { extension: "png", bytes: 9e9, count: 88_000 },
            { extension: "zip", bytes: 7e9, count: 900 },
            { extension: "json", bytes: 5e9, count: 120_000 },
          ],
          startedAt: new Date().toISOString(),
        };
        // register large files as a session so cleanerPreview works
        const targets = mockLargeFiles(base).map((f): CleanupTarget => ({
          id: f.targetId,
          providerId: "large_files",
          path: f.path,
          kind: "file",
          sizeBytes: f.sizeBytes,
          fileCount: 1,
          risk: f.risk,
          label: f.name,
          description: f.extension,
          modifiedAt: f.modifiedAt,
          permanentOnly: false,
        }));
        sessions.set(id, {
          id,
          status: "completed",
          startedAt: summary.startedAt,
          finishedAt: summary.startedAt,
          results: [
            {
              providerId: "large_files",
              providerName: "Large Files",
              category: "large_files",
              targets,
              totalBytes: targets.reduce((a, t) => a + t.sizeBytes, 0),
              totalFiles: targets.length,
              durationMs: 0,
              issues: [],
            },
          ],
          totalBytes: 0,
          totalFiles: 0,
        });
        emit("prune://disk-completed", summary);
      },
      180 * 6 + 300,
    );
    return id;
  },
  async diskCancelScan(scanId) {
    const d = diskScans.get(scanId);
    if (d) {
      d.cancelled = true;
      emit("prune://disk-completed", {
        scanId,
        root: d.root,
        status: "cancelled",
        totalBytes: 120e9,
        fileCount: 300_000,
        dirCount: 20_000,
        durationMs: 400,
        largeFileCount: 0,
        issueCount: 0,
        topExtensions: [],
        startedAt: new Date().toISOString(),
      });
    }
  },
  async diskGetSummary(scanId) {
    const d = diskScans.get(scanId);
    if (!d) throw { code: "unknown_scan", message: scanId };
    return {
      scanId,
      root: d.root,
      status: "completed",
      totalBytes: 382e9,
      fileCount: 1_204_000,
      dirCount: 88_000,
      durationMs: 1200,
      largeFileCount: mockLargeFiles(d.root).length,
      issueCount: 2,
      topExtensions: [],
      startedAt: new Date().toISOString(),
    };
  },
  async diskGetNode(scanId, path) {
    const d = diskScans.get(scanId);
    if (!d) throw { code: "unknown_scan", message: scanId };
    return mockNode(d.root, path ?? d.root);
  },
  async diskListSaved(): Promise<SavedAnalysis[]> {
    return [
      {
        root: HOME,
        finishedAt: new Date(Date.now() - 3 * 86400e3).toISOString(),
        totalBytes: 412_000_000_000,
        fileCount: 1_240_000,
        dirCount: 210_000,
        durationMs: 142_000,
        issueCount: 0,
        folders: [
          { name: "Library", sizeBytes: 168_000_000_000 },
          { name: "Projects", sizeBytes: 96_000_000_000 },
          { name: ".ollama", sizeBytes: 61_000_000_000 },
          { name: "Documents", sizeBytes: 38_000_000_000 },
          { name: "Downloads", sizeBytes: 21_000_000_000 },
          { name: "Movies", sizeBytes: 9_000_000_000 },
        ],
      },
    ];
  },
  async diskFindDuplicates(root) {
    const id = `dup-${Date.now()}`;
    const base = root && root.trim() ? root.trim() : HOME;
    let files = 0;
    const timer = setInterval(() => {
      files += 96_000;
      emit("prune://duplicates-progress", {
        scanId: id,
        stage: files > 400_000 ? "comparing" : "listing",
        files,
        bytesRead: files > 400_000 ? (files - 400_000) * 90_000 : 0,
        currentPath: `${base}/Documents/file-${files}.bin`,
      });
    }, 150);
    setTimeout(() => {
      clearInterval(timer);
      if (duplicateReports.get(id)?.status === "cancelled") return;
      const report = mockDuplicates(id, base);
      duplicateReports.set(id, report);
      registerDuplicateSession(report);
      emit("prune://duplicates-completed", { scanId: id, status: "completed" });
    }, 1400);
    return id;
  },
  async diskCancelDuplicates(scanId) {
    const report = { ...mockDuplicates(scanId, HOME), status: "cancelled" as const, groups: [] };
    report.reclaimableBytes = 0;
    duplicateReports.set(scanId, report);
    registerDuplicateSession(report);
    emit("prune://duplicates-completed", { scanId, status: "cancelled" });
  },
  async diskGetDuplicates(scanId) {
    const report = duplicateReports.get(scanId);
    if (!report) throw { code: "scan_running", message: "search not finished" };
    return structuredClone(report);
  },
  async diskKeepDuplicate(scanId, targetId) {
    const report = duplicateReports.get(scanId);
    if (!report) throw { code: "unknown_scan", message: scanId };
    const group = report.groups.find((g) => g.copies.some((c) => c.targetId === targetId));
    const chosen = group?.copies.find((c) => c.targetId === targetId);
    if (!group || !chosen || chosen.keep || chosen.staysBecause)
      throw {
        code: "cannot_keep",
        message: "that copy is not part of this search or stays already",
      };
    group.copies.forEach((c) => (c.keep = c.targetId === targetId));
    group.reclaimableBytes = group.copies
      .filter((c) => !c.keep && !c.staysBecause)
      .reduce((a, c) => a + c.reclaimableBytes, 0);
    report.reclaimableBytes = report.groups.reduce((a, g) => a + g.reclaimableBytes, 0);
    registerDuplicateSession(report);
    return structuredClone(report);
  },
  async diskLargeFiles(scanId, minBytes, limit = 200) {
    const d = diskScans.get(scanId);
    if (!d) throw { code: "unknown_scan", message: scanId };
    const removed = new Set(
      sessions.get(scanId)?.results.flatMap((r) => r.targets.map((t) => t.id)) ?? [],
    );
    return mockLargeFiles(d.root)
      .filter((f) => f.sizeBytes >= minBytes && removed.has(f.targetId))
      .slice(0, limit);
  },
  async dockerStatus() {
    await new Promise((r) => setTimeout(r, 250));
    if (mockDockerPruned.has("system_prune")) {
      return { state: "ready" as const, usage: mockDockerUsage(0.15) };
    }
    return { state: "ready" as const, usage: mockDockerUsage(1) };
  },
  async dockerPrune(action) {
    await new Promise((r) => setTimeout(r, 600));
    mockDockerPruned.add(action);
    const reclaimed = action === "system_prune" ? 19.7e9 : 6.8e9;
    return {
      action,
      command:
        action === "system_prune" ? "docker system prune --force" : "docker builder prune --force",
      reclaimedBytes: reclaimed,
      output: `deleted: sha256:8f2b…\n\nTotal reclaimed space: ${(reclaimed / 1e9).toFixed(1)}GB`,
    };
  },
  async appsStartScan() {
    const id = `apps-${Date.now()}`;
    MOCK_APPS.forEach((a, i) => {
      setTimeout(
        () => {
          emit("prune://apps-progress", {
            scanId: id,
            done: i + 1,
            total: MOCK_APPS.length,
            app: { ...a, sizeBytes: MOCK_APP_SIZES[a.id] },
          });
          if (i === MOCK_APPS.length - 1)
            emit(
              "prune://apps-completed",
              MOCK_APPS.map((x) => ({ ...x, sizeBytes: MOCK_APP_SIZES[x.id] })),
            );
        },
        150 * (i + 1),
      );
    });
    return MOCK_APPS;
  },
  async appsGetDetail(appId) {
    const app = MOCK_APPS.find((a) => a.id === appId);
    if (!app) throw { code: "unknown_app", message: appId };
    await new Promise((r) => setTimeout(r, 250));
    const detail = mockAppDetail(app);
    const sid = `app:${appId}`;
    const targets = detail.items.map((i) => i.target);
    sessions.set(sid, {
      id: sid,
      status: "completed",
      startedAt: new Date().toISOString(),
      finishedAt: new Date().toISOString(),
      results: [
        {
          providerId: "uninstaller",
          providerName: `Uninstall ${app.name}`,
          category: "applications",
          targets,
          totalBytes: detail.totalBytes,
          totalFiles: targets.length,
          durationMs: 0,
          issues: [],
        },
      ],
      totalBytes: detail.totalBytes,
      totalFiles: targets.length,
    });
    return detail;
  },
  async appsRunUninstaller() {
    throw { code: "not_implemented", message: "vendor uninstallers exist only on Windows" };
  },
  async settingsGet() {
    return mockSettings();
  },
  async settingsSetProjectRoots(roots) {
    const bad = roots.find((r) => !r.startsWith(HOME));
    if (bad) throw { code: "invalid_path", message: `${bad}: must be inside your home folder` };
    mockProjectRoots = roots.filter((r) => r.trim().length > 0);
    return mockSettings();
  },
  async settingsSetMenuBar(icon, keep) {
    mockMenuBar = { menuBarIcon: icon, keepInMenuBar: keep };
    return mockSettings();
  },
  async settingsAddProtectedPath(path) {
    const trimmed = path.trim();
    if (!trimmed.startsWith("/")) {
      throw { code: "invalid_path", message: `${trimmed}: path must be absolute` };
    }
    if (!mockProtectedPaths.includes(trimmed))
      mockProtectedPaths = [...mockProtectedPaths, trimmed];
    return mockSettings();
  },
  async settingsRemoveProtectedPath(path) {
    mockProtectedPaths = mockProtectedPaths.filter((p) => p !== path);
    return mockSettings();
  },

  async settingsPickProtectedPath(kind) {
    // The browser has no native panel; pretend the user picked something plausible.
    return kind === "folder" ? `${HOME}/Projects/site/public` : `${HOME}/.config/app/keys.json`;
  },
  async startupList() {
    await new Promise((r) => setTimeout(r, 200));
    return MOCK_STARTUP;
  },
  async startupSetEnabled(itemId, enabled) {
    const item = MOCK_STARTUP.find((i) => i.id === itemId);
    if (!item) throw { code: "unknown_startup_item", message: itemId };
    if (!item.canToggle) throw { code: "other", message: item.reason ?? "cannot be changed" };
    await new Promise((r) => setTimeout(r, 150));
    item.enabled = enabled;
    return item;
  },
  async opsList(limit = 50) {
    return ops.slice(0, limit);
  },
  async fsReveal(path) {
    console.info("[mock] reveal", path);
  },
  async on(event, cb) {
    const set = listeners.get(event) ?? new Set();
    set.add(cb as Listener);
    listeners.set(event, set);
    const unlisten: UnlistenFn = () => {
      set.delete(cb as Listener);
    };
    return unlisten;
  },
};

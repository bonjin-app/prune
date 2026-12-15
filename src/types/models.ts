/**
 * TypeScript mirror of `crates/prune-core/src/models`. Keep in sync by hand; every Rust struct
 * serializes with `camelCase` field names and `snake_case` enum variants.
 */

export type RiskLevel = "safe" | "low" | "medium" | "high" | "protected";

export type Category =
  | "system_cache"
  | "application_cache"
  | "browser_cache"
  | "logs"
  | "temporary_files"
  | "trash"
  | "developer_files"
  | "ai_data"
  | "old_installers"
  | "large_files"
  | "duplicate_files"
  | "applications";

export type DeleteMode = "trash" | "permanent";

export type TargetKind = "file" | "directory";

export interface TargetGroup {
  key: string;
  label: string;
  /** When the project was last worked on, from its version control metadata. */
  lastActiveAt?: string;
}

export interface CleanupTarget {
  id: string;
  providerId: string;
  path: string;
  kind: TargetKind;
  sizeBytes: number;
  fileCount: number;
  risk: RiskLevel;
  label: string;
  description?: string;
  modifiedAt?: string;
  permanentOnly: boolean;
  /** What this belongs to, when the provider knows. */
  group?: TargetGroup;
  /** For a duplicate copy: the copy that stays, checked again before removal. */
  duplicateOf?: DuplicateOf;
}

export interface DuplicateOf {
  path: string;
  len: number;
  modifiedAt?: string;
  ownLen: number;
  ownModifiedAt?: string;
}

export interface ScanIssue {
  path: string;
  message: string;
}

export interface ScanResult {
  providerId: string;
  providerName: string;
  category: Category;
  targets: CleanupTarget[];
  /** Everything found, protected targets included. */
  totalBytes: number;
  totalFiles: number;
  /** The part of `totalBytes` held by protected targets, which can never be removed. */
  protectedBytes?: number;
  durationMs: number;
  issues: ScanIssue[];
}

export type ScanStatus = "running" | "completed" | "cancelled" | "failed";

export interface ScanProgress {
  scanId: string;
  providerId: string;
  scannedFiles: number;
  discoveredBytes: number;
  currentPath?: string;
  providersDone: number;
  providersTotal: number;
}

export interface ScanSession {
  id: string;
  status: ScanStatus;
  startedAt: string;
  finishedAt?: string;
  results: ScanResult[];
  /** Everything found, protected targets included. */
  totalBytes: number;
  totalFiles: number;
  protectedBytes?: number;
}

export interface ProviderInfo {
  id: string;
  name: string;
  category: Category;
  description: string;
  defaultRisk: RiskLevel;
  available: boolean;
  /** Whether it came from the user's providers.json rather than from Prune. */
  custom: boolean;
}

export interface BlockedTarget {
  targetId: string;
  path: string;
  reason: string;
}

export interface CleanupPlan {
  id: string;
  scanId: string;
  mode: DeleteMode;
  createdAt: string;
  targets: CleanupTarget[];
  blocked: BlockedTarget[];
  totalBytes: number;
  fileCount: number;
  directoryCount: number;
}

export interface CleanupProgress {
  planId: string;
  done: number;
  total: number;
  currentPath: string;
  removedBytes: number;
}

export interface FailedTarget {
  targetId: string;
  path: string;
  error: string;
}

export type CleanupStatus = "success" | "partial" | "failed";

export interface CleanupResult {
  operationId: string;
  planId: string;
  mode: DeleteMode;
  status: CleanupStatus;
  startedAt: string;
  finishedAt: string;
  removedTargets: number;
  removedFiles: number;
  removedBytes: number;
  failed: FailedTarget[];
  /** Set when the removal succeeded but could not be written to the operation log. */
  logError?: string;
}

export interface OperationRecord {
  id: string;
  at: string;
  title: string;
  mode: DeleteMode;
  status: CleanupStatus;
  removedTargets: number;
  removedFiles: number;
  removedBytes: number;
  failedCount: number;
  providers: string[];
}

export type Platform = "macos" | "windows" | "linux" | "unknown";

export interface SystemInfo {
  platform: Platform;
  osName: string;
  osVersion: string;
  kernelVersion: string;
  hostname: string;
  arch: string;
  cpuBrand: string;
  physicalCores: number | null;
  logicalCores: number;
  totalMemoryBytes: number;
  homeDir: string;
}

export interface CpuStatus {
  usagePercent: number;
  perCorePercent: number[];
}

export interface MemoryStatus {
  totalBytes: number;
  usedBytes: number;
  availableBytes: number;
  swapTotalBytes: number;
  swapUsedBytes: number;
}

export interface DiskStatus {
  name: string;
  mountPoint: string;
  fileSystem: string;
  totalBytes: number;
  availableBytes: number;
  isRemovable: boolean;
  isPrimary: boolean;
}

export interface SystemSnapshot {
  cpu: CpuStatus;
  memory: MemoryStatus;
  disks: DiskStatus[];
  network: NetworkStatus;
  uptimeSeconds: number;
  processCount: number;
  /** Absent on a machine without a battery, or where it cannot be read. */
  battery?: BatteryStatus | null;
  temperatures: Temperatures;
  /** Empty where the system reports no graphics processor. */
  gpus?: GpuStatus[];
  /** Wireless accessories reporting a charge; one entry per part for earbuds. */
  accessories?: AccessoryBattery[];
}

export interface AccessoryBattery {
  name: string;
  /** "left", "right" or "case" for accessories reporting several parts. */
  part?: string | null;
  /** 0–100. */
  percent: number;
}

/** A graphics processor. Null fields are ones the OS did not report. */
export interface GpuStatus {
  name?: string | null;
  /** 0–100: the busiest of its engines. */
  usagePercent?: number | null;
  /** On Apple silicon, its share of the memory it shares with the processor. */
  memoryUsedBytes?: number | null;
  /** Memory of its own, on a discrete card. */
  memoryTotalBytes?: number | null;
  coreCount?: number | null;
}

export interface BatteryStatus {
  /** 0–100. */
  percent: number;
  pluggedIn: boolean;
  charging: boolean;
  /** Until empty when discharging, until full when charging; null while the OS estimates. */
  minutesRemaining?: number | null;
  cycleCount?: number | null;
  designCycleCount?: number | null;
  /** What a full charge holds now, as a share of what it held new. 0–100. */
  capacityPercent?: number | null;
}

/** °C. Each is null where there is no such sensor or it cannot be read. */
export interface Temperatures {
  cpuCelsius?: number | null;
  batteryCelsius?: number | null;
  storageCelsius?: number | null;
}

export interface ProcessInfo {
  pid: number;
  name: string;
  cpuPercent: number;
  memoryBytes: number;
  user?: string;
  parentPid?: number;
  /** Whether Prune will let this process be stopped. */
  canTerminate: boolean;
  /** Why not, when it will not. */
  protectedReason?: string;
}

export type StopMode = "ask" | "force";

export interface NetworkStatus {
  downBytesPerSec: number;
  upBytesPerSec: number;
  totalReceivedBytes: number;
  totalTransmittedBytes: number;
}

export interface AppMeta {
  name: string;
  version: string;
  coreVersion: string;
  platform: Platform;
  arch: string;
  debug: boolean;
  operationLogPath: string;
}

export interface CommandError {
  code: string;
  message: string;
}

export const CATEGORY_LABEL: Record<Category, string> = {
  system_cache: "System Cache",
  application_cache: "Application Cache",
  browser_cache: "Browser Cache",
  logs: "Logs",
  temporary_files: "Temporary Files",
  trash: "Trash",
  developer_files: "Developer Files",
  ai_data: "AI Models & Data",
  old_installers: "Old Installers",
  large_files: "Large Files",
  duplicate_files: "Duplicate Files",
  applications: "Applications",
};

export const RISK_LABEL: Record<RiskLevel, string> = {
  safe: "Safe",
  low: "Low Risk",
  medium: "Medium Risk",
  high: "High Risk",
  protected: "Protected",
};

/** Categories shown in the Cleaner view; Developer Files has its own view. */
export const CLEANER_CATEGORIES: Category[] = [
  "system_cache",
  "application_cache",
  "browser_cache",
  "logs",
  "temporary_files",
  "trash",
  "old_installers",
];

/** The Developer view: toolchain caches and project artifacts, and what AI tools keep. */
export const DEVELOPER_CATEGORIES: Category[] = ["developer_files", "ai_data"];

// ---- Disk analyzer (crates/prune-core/src/analyzer) ----

export interface DiskNode {
  name: string;
  path: string;
  sizeBytes: number;
  fileCount: number;
  dirCount: number;
  childDirs: number;
  ownFileBytes: number;
}

export interface DiskNodeView {
  node: DiskNode;
  children: DiskNode[];
  breadcrumbs: DiskNode[];
  /** Full count under this node, including pathless global issues. Defaults to 0. */
  issueCount?: number;
  /** Up to 50 matching path/message pairs. Defaults to an empty array. */
  issues?: ScanIssue[];
  /** Cancelled scan or matching issues. Defaults to false. */
  partial?: boolean;
}

export interface LargeFile {
  targetId: string;
  path: string;
  name: string;
  sizeBytes: number;
  modifiedAt?: string;
  extension: string;
  risk: RiskLevel;
}

export interface ExtensionStat {
  extension: string;
  bytes: number;
  count: number;
}

export type DiskScanStatus = "running" | "completed" | "cancelled";

export interface DuplicateCopy {
  targetId: string;
  path: string;
  modifiedAt?: string;
  /** What removing this copy frees. Zero for a clone that shares all its blocks. */
  reclaimableBytes: number;
  /** The copy chosen to stay. */
  keep: boolean;
  /** Why this copy is never offered, when it is not. It stays, like the kept one. */
  staysBecause?: string;
}

export interface DuplicateGroup {
  key: string;
  sizeBytes: number;
  copies: DuplicateCopy[];
  reclaimableBytes: number;
}

export type DuplicateStage = "listing" | "comparing";

export interface DuplicateProgress {
  scanId: string;
  stage: DuplicateStage;
  files: number;
  bytesRead: number;
  currentPath?: string;
}

export interface DuplicateReport {
  scanId: string;
  root: string;
  status: DiskScanStatus;
  startedAt: string;
  durationMs: number;
  minBytes: number;
  filesExamined: number;
  bytesRead: number;
  groups: DuplicateGroup[];
  reclaimableBytes: number;
  truncated: boolean;
  issues: ScanIssue[];
}

export interface DuplicatesFinished {
  scanId: string;
  status: DiskScanStatus;
}

export interface DiskProgress {
  scanId: string;
  files: number;
  bytes: number;
  dirs: number;
  currentPath?: string;
}

/**
 * The last finished analysis of a folder, as remembered between runs. A record only: it has no
 * ids, so nothing can be previewed or removed from it.
 */
export interface SavedAnalysis {
  root: string;
  finishedAt: string;
  totalBytes: number;
  fileCount: number;
  dirCount: number;
  durationMs: number;
  issueCount: number;
  /** The largest folders directly inside `root`, largest first. */
  folders: { name: string; sizeBytes: number }[];
}

export interface DiskSummary {
  scanId: string;
  root: string;
  status: DiskScanStatus;
  totalBytes: number;
  fileCount: number;
  dirCount: number;
  durationMs: number;
  largeFileCount: number;
  issueCount: number;
  topExtensions: ExtensionStat[];
  startedAt: string;
}

// ---- Uninstaller (crates/prune-core/src/apps, platform::ApplicationInfo) ----

export interface ApplicationInfo {
  id: string;
  name: string;
  path: string;
  version?: string;
  bundleId?: string;
  publisher?: string;
  sizeBytes?: number;
  modifiedAt?: string;
  source: string;
  isSystem: boolean;
  uninstallCommand?: string;
}

export type AppDataKind =
  | "application"
  | "caches"
  | "application_support"
  | "preferences"
  | "logs"
  | "containers"
  | "saved_state"
  | "web_kit"
  | "http_storages"
  | "launch_agents"
  | "application_scripts"
  | "crash_reports"
  | "local_app_data"
  | "roaming_app_data";

export interface AppDataItem {
  kind: AppDataKind;
  kindLabel: string;
  target: CleanupTarget;
}

export interface AppDetail {
  app: ApplicationInfo;
  items: AppDataItem[];
  totalBytes: number;
  leftoverBytes: number;
  /** Paths of other installed copies answering to the same bundle identifier. */
  sharedWith?: string[];
}

export interface AppsProgress {
  scanId: string;
  done: number;
  total: number;
  app: ApplicationInfo;
}

// ---- Startup manager (crates/prune-core/src/platform::StartupItem) ----

export type StartupScope = "user" | "system";

export type StartupTrigger = "at_login" | "keep_alive" | "scheduled" | "on_demand";

export interface StartupItem {
  id: string;
  name: string;
  label?: string;
  path: string;
  command?: string;
  enabled: boolean;
  source: string;
  scope: StartupScope;
  trigger: StartupTrigger;
  canToggle: boolean;
  reason?: string;
}

export const STARTUP_TRIGGER_LABEL: Record<StartupTrigger, string> = {
  at_login: "At login",
  keep_alive: "Always running",
  scheduled: "On a schedule",
  on_demand: "On demand",
};

export const STARTUP_SOURCE_LABEL: Record<string, string> = {
  launch_agent: "Launch agent",
  launch_daemon: "Launch daemon",
  registry_run: "Registry",
  startup_folder: "Startup folder",
};

// ---- Permissions (crates/prune-core/src/platform::Permissions) ----

export type PermissionState = "granted" | "denied" | "not_applicable";

export interface Permissions {
  fullDiskAccess: PermissionState;
  /** Locations that were refused, by readable name. */
  blocked: string[];
  howToGrant?: string;
}

// ---- Settings (crates/prune-core/src/settings) ----

export interface Settings {
  projectRoots: string[];
  /** Never removed, and nothing containing one is removed either. */
  protectedPaths: string[];
  /** Prune's icon in the menu bar (notification area on Windows) while it runs. */
  menuBarIcon: boolean;
  /** Closing the window leaves Prune in the menu bar. Only takes effect with the icon on. */
  keepInMenuBar: boolean;
}

export interface SettingsView {
  settings: Settings;
  /** Folders that will actually be searched for project artifacts. */
  effectiveProjectRoots: string[];
  /** False when Prune is guessing because nothing has been configured. */
  projectRootsConfigured: boolean;
  homeDir: string;
  /** Why the settings file could not be read. Nothing is removed while this is set. */
  problem: string | null;
}

// ---- Docker (crates/prune-core/src/docker) ----

export type DockerKind = "images" | "containers" | "volumes" | "build_cache";

export interface DockerEntry {
  kind: DockerKind;
  label: string;
  note: string;
  totalCount: number;
  activeCount: number;
  sizeBytes: number;
  reclaimableBytes: number;
  /** False for volumes, which Prune never removes. */
  reclaimableByPrune: boolean;
}

export interface DockerUsage {
  entries: DockerEntry[];
  totalBytes: number;
  /** Excludes volumes, since Prune will not remove them. */
  reclaimableBytes: number;
}

export type DockerState =
  | { state: "not_installed" }
  | { state: "not_running"; message: string }
  | { state: "ready"; usage: DockerUsage };

export type DockerAction = "system_prune" | "builder_prune";

export interface DockerPruneResult {
  action: DockerAction;
  command: string;
  reclaimedBytes: number;
  output: string;
}

export const DOCKER_ACTION_LABEL: Record<DockerAction, string> = {
  system_prune: "Remove unused data",
  builder_prune: "Remove build cache",
};

export const DOCKER_ACTION_COMMAND: Record<DockerAction, string> = {
  system_prune: "docker system prune --force",
  builder_prune: "docker builder prune --force",
};

export const DOCKER_ACTION_DESCRIPTION: Record<DockerAction, string> = {
  system_prune:
    "Stopped containers, unused networks, dangling images and build cache. Images still in use and all volumes are kept.",
  builder_prune: "Layers cached from past builds. Images and containers are untouched.",
};

/** A problem in the user's providers.json. */
export interface CustomIssue {
  id?: string;
  message: string;
}

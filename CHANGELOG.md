# Changelog

All notable changes to Prune are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project uses
[Semantic Versioning](https://semver.org/).

## [Unreleased]

## [0.2.9] - 2026-12-16

Storage now finds duplicate files and removes the extra copies, always keeping one. LM Studio's
prompt cache is offered under AI data, and the Monitor shows the charge of connected wireless
accessories.

### Added

- **Duplicate files, in Storage and `prune duplicates`.** Finds identical copies of the same
  file by content, not by name, and lets you remove the extra copies.
  - **One copy always stays.** Prune picks the oldest. You can choose another with
    **Keep this**, and the copy that stays can never be selected.
  - **Checked again before anything goes.** Each copy is removed only while the copy that stays
    is still there and unchanged. If it was moved, edited or deleted after the search, the
    removal is refused.
  - **Some copies are never offered.** Copies inside an app or package, files a Git repository
    tracks, installed dependencies, a build output, a Unity or Gradle cache, a Python
    environment or an application's own data are listed but never offered. Taking one file out
    of those breaks what it belongs to. Git is asked again before each removal.
  - **What you get back is measured.** On APFS, a copy that shares its storage with another
    (Finder's Duplicate, `cp -c`) frees nothing and shows 0 B.
  - **Cost.** Files of 1 MB or more are compared, in three passes: length, then the first and
    last 64 KiB, then the whole file with a 128-bit keyed hash. On this developer machine, every
    file of 100 MB or more under the home folder (11.7 million files walked) took 6 min 23 s and
    65 MB of memory. Read-only until you review and confirm.

- **LM Studio's prompt cache, under AI data.** The model state LM Studio saves so a long
  conversation or document is not read again from the start
  (`~/.lmstudio/.internal/prompt-cache`). It is rebuilt as you chat, so it is offered at
  `Low`: the first reply after removing it is slower. While LM Studio has a file in it open,
  it is shown and kept. On this developer machine it had grown to 214 GB in a week, more than
  every downloaded model together.

- **Accessory batteries in the Monitor, the menu bar and `prune status`.** Connected wireless
  mice, keyboards and headphones that report their charge are listed. For earbuds, the left
  bud, the right bud and the case each have their own figure.
  - **macOS.** From the same registry and Bluetooth report System Settings uses. Apple's own
    accessories are covered, as are headphones and other Bluetooth devices that report a charge.
  - **Windows.** The charge Settings → Bluetooth & devices shows.
  - **What is not covered.** An accessory whose maker reports its charge only to its own
    software is not listed.
  - **Cost.** Read-only, and read at most once a minute.

### Fixed

- **macOS: a large folder was no longer marked as in use by Prune itself.** Prune measures what
  it found while it asks the system which files running programs have open, and the folder it
  was measuring counted as open in Prune. Large temporary folders could be kept back as "In
  use by a running program (prune)". What Prune itself has open is now left out.

## [0.2.8] - 2026-11-16

Prune now sits in the menu bar while it runs, and the Monitor shows how busy each graphics
processor is. A `dist` or `build` folder used to keep release evidence or database dumps is no
longer offered as build output, and a projects folder is no longer scanned twice.

### Added

- **Graphics in the Monitor and `prune status`.** Each graphics processor, with how busy it is
  and the memory it is using. Read-only, and read at most every 1.5 s.
  - **macOS.** From the same registry Activity Monitor uses. The model and core count come with
    it. On Apple silicon the memory is the share of memory it shares with the processor.
  - **Windows.** From the performance counters Task Manager's GPU graphs use. As there, an
    adapter is as busy as its busiest engine. Those counters do not name the adapter, so it is
    shown as GPU 1, GPU 2.
  - **Unknowns stay unknown.** A load the system does not report is said to be unknown, never
    shown as 0%.
- **Prune in the menu bar.** While Prune runs, its icon in the menu bar (the notification area
  on Windows) shows processor, memory, graphics, free space and battery. The menu also has Open
  Prune and Quit Prune.
  - **No timer.** The figures are read when the pointer reaches the icon, so an icon nobody
    looks at costs nothing.
  - **Optional.** Settings → Menu bar turns the icon off.
  - **Staying open.** It can also keep Prune there when its window is closed. That is off by
    default, so closing the window still quits.
  - **No background service.** Prune never starts by itself and adds no helper or login item.

### Fixed

- **A `dist`, `build` or `out` folder used to keep things is no longer offered as build
  output.** Some projects keep release evidence, deploy logs or database dumps taken before a
  deploy in `dist/`. Prune treated all of it as regenerable build output.
  - **What counts.** A folder holding dated folders (`2026-10-14`, `deploy-20261020`) or files
    a build does not make is now high risk, and says what it found. Files a build does not make
    are dumps, backups, signing keys and `.env` files.
  - **Not offered automatically.** `prune clean` never takes high risk on its own.
  - **On the machine this was checked on,** it caught two such folders (37 GB). Folders whose
    build copies migrations or certificates into its output were left as they were.
- **A projects folder is no longer scanned twice.** On a case-insensitive disk (the macOS and
  Windows default), the guessed `~/Projects` and `~/projects` are the same folder. Each build
  folder in it was listed twice, the total was doubled, and the second removal of each failed as
  missing.

## [0.2.7] - 2026-11-16

The Monitor and `prune status` now show the battery and temperatures. Ollama is broken down model
by model. Storage remembers its last analyses. The protected list can be edited from the command
line, and the open app follows those changes without a restart.

### Added

- **Battery and temperatures in the Monitor and `prune status`.**
  - **Battery.** Charge, whether it is charging or only plugged in, and time left or time to full. Also how much a full charge holds compared with new, and charge cycles out of the design count.
  - **Temperatures.** The hottest processor, battery and storage sensors.
  - **Unknowns stay unknown.** Anything the system does not report is shown as unknown, never as zero. On Windows that means charge cycles, wear and, on most machines, temperatures.
  - **How it is read.** All of it is read-only. On macOS the battery comes from `ioreg`, and on Windows from `GetSystemPowerStatus`. Readings are reused for 30 s (battery) and 10 s (sensors), so the Monitor costs no more than before.
- **Choose a folder or file to protect in the system's own panel.** Settings → Protected folders
  and files has Choose a folder… and Choose a file…, so a path no longer has to be typed. The
  panel is opened by the app itself; the page is given no file access by it.
- **`prune protect` edits the protected list from the command line.** `prune protect add <PATH>`,
  `prune protect remove <PATH>`, and `prune protect` to list. It is the same list the app shows
  in Settings. `~` and relative paths work.
  - **All or nothing.** If any path given is wrong (missing, or not on the list), nothing is
    saved.
  - **An unreadable settings file is left alone.** Nothing is changed until it is fixed or saved
    again from the app, which keeps a copy of it.
  - **The open app follows along.** A change made here is honoured by the app's next preview and
    removal, without a restart. A later save from the app starts from it rather than overwriting
    it.
- **Storage remembers its last analyses.** Until a new analysis finishes, the Storage view shows
  what earlier ones found, so it is not blank for the minutes a home folder takes.
  - **What is kept.** The last finished analysis of up to 8 folders: the total and the 12
    largest folders inside, with when it ran. Kept in `disk-history.json`, a few kilobytes.
  - **A record only.** It offers nothing but Analyze again, so a stale figure can never be the
    reason something is removed.
  - **Finished analyses only.** One that was stopped early is not kept, so a partial total is
    never shown as the whole.

### Changed

- **Ollama is shown model by model.** It used to be one row for the whole folder. Now each model
  has a row, under the name `ollama list` shows, with the space only it uses and the
  `ollama rm` command that frees it.
  - **Shared files.** Files several models share get one row per set of models.
  - **Files no model uses.** Files no model names get one row of their own. On the machine this
    was checked on, that was 442 files and 2.4 GB.
  - **No double counting.** The rows add up to the folder, so nothing is counted twice.
  - **Still read-only.** All of it remains protected and is shown only.
  - **Protected in Storage too.** Ollama's model files can no longer be removed from the Storage
    view either. Its large-files list used to offer them, and removing one there left Ollama
    pointing at data that was gone. Removing the whole `~/.ollama` folder is still possible.

## [0.2.6] - 2026-11-15

You can now protect folders and files yourself. Anything listed in Settings → Protected folders
and files is never removed, by any route, and neither is anything that contains it. An
unreadable settings file no longer silently drops those choices: until it is fixed, nothing is
removed at all.

### Added

- **Protect folders and files yourself.** Settings → Protected folders and files lists paths
  Prune must never remove, by any route: cleanup, the storage explorer or the uninstaller. Nor
  will it remove anything containing them. A protected item still appears in scans, labelled
  "you protected this" or "contains something you protected", and is never selected. A path
  must exist when you add it, and `~/` works. A path that later goes missing stays protected
  and is covered again when it comes back. The command line honours the same list.

### Fixed

- **An unreadable settings file no longer silently drops your choices.** Prune used to fall
  back to defaults. Now that settings hold protections, it refuses every removal instead and
  says why, in the app and on the command line. Saving settings again keeps the unreadable
  file beside the new one rather than overwriting it.

## [0.2.5] - 2026-11-15

0.2.4 kept build folders that hold committed files, but decided that only while scanning. A
folder committed between the scan and the cleanup was still removed. Git is now asked again
when the preview is made and immediately before each folder is removed.

### Fixed

- **A build folder committed after the scan is not removed.** The check that keeps folders Git
  tracks anything in ran only while scanning. It now runs again when a preview is made, and
  once more immediately before each folder is removed. A folder committed in between is shown
  as blocked ("Git now tracks files in it") or, in a cleanup already under way, reported as
  kept, and left where it is.

## [0.2.4] - 2026-11-15

Build folders that hold committed files are no longer offered. A `dist/` or `build/` next to a
project marker used to be taken for rebuildable output even when Git tracks files in it, as it
does in every JavaScript GitHub Action and in an Electron app's icons. Such folders are now shown
as protected and never selected, and so is any folder Git could not be asked about. Windows
release signing is ready for when there is a certificate, and the reason the NSIS installer
cannot be installed by winget is now known: it is unsigned.

### Added

- **Windows builds are signed when a certificate is configured.** With `WINDOWS_CERTIFICATE`
  set, the release signs the application, the NSIS installer and the MSI, and fails unless all
  three, and the application inside each installer, are signed and timestamped. A new
  `Windows signing` workflow proves the path with a throwaway certificate.

### Changed

- **Why the NSIS installer is not in the WinGet manifest is now known** ([#1]). winget marks the
  download as coming from the internet, and Windows holds an unsigned program started that way
  at a security prompt. On an unattended install nobody answers it, so the installer never
  starts. A program signed with a certificate from a public authority is not held, so signing
  with one is what brings it back.

### Fixed

- **Build folders that hold committed files are no longer offered.** A `dist/`, `build/` or
  `out/` next to a project marker was taken to be rebuildable output, and `prune clean
  --include-low` selected it. But every JavaScript GitHub Action commits its `dist/`, and
  Electron apps keep their icons in `build/`. Inside a Git repository each such folder is now
  checked with `git ls-files`. One that holds any tracked file, or that is a repository of its
  own, is shown as **Protected**, for example "build (committed to Git)", and never selected.
  If Git is missing or the check fails, the folder is kept and the scan says so. On the machine
  this was found on, 5 of 1,643 folders were kept this way, among them an app's icons and a
  build plugin's source.
- **Paging through a large folder with the keyboard no longer loses focus** at the first or last
  page, where the button just pressed becomes disabled. Focus moves to the other page button.

## [0.2.3] - 2026-11-15

Temporary files a running program is still using are no longer offered. A day without changes
used to be enough; now anything a program holds open is shown with the program's name and kept,
and macOS's own service folders are left alone. The operation log and settings file are read as
before.

### Added

- `scripts/verify-release.sh` checks a release, draft or published, the way a download meets it:
  every file against `SHA256SUMS`, the CLI's version, and for each disk image the app's version,
  architecture, signature and what Gatekeeper makes of it. RELEASING.md runs it before
  publishing; it fails on 0.2.0 and passes on 0.2.2.

### Changed

- README's first-run steps for macOS 15 and later, which no longer accept right-click → Open
  for an unverified app: Privacy & Security → Open Anyway instead. It also says what a
  "damaged" warning means.
- Development tools brought up to date: TypeScript 6, ESLint 10, Vitest 5, jest-dom 7 and the
  Node type definitions. `baseUrl` is gone from `tsconfig.json`, which TypeScript 6 deprecates;
  the `@/` import alias now resolves relative to `tsconfig.json` itself. Nothing Prune ships changes.

### Fixed

- Temporary Files no longer offers what a running program is still using. A day without
  changes is no proof that something is finished with: a browser's singleton socket, an
  editor's session folder or an app's lock file sits untouched for days while the program runs.
  Items a program holds open — a file, a socket, a working directory, anything inside a folder —
  are now Protected, shown with their size and the program using them, and never selected. On
  macOS this asks `lsof` once per scan, scoped to the current user, while sizes are measured; on
  Windows, which refuses to move an open file by itself, files directly in the temporary folder
  are checked. When the check cannot run, the scan says so instead of treating everything as
  unused.
- Temporary Files no longer offers macOS's own `com.apple.*` service folders. Several are
  protected by System Integrity Protection, so moving them failed and `prune clean` exited
  with an error.

## [0.2.2] - 2026-11-14

Up-to-date foundations, no change in what Prune does. Tauri, the system readings, the Windows
registry access and the build tools move to their current releases; what Prune finds, offers and
removes is the same, and the operation log and settings file are read as before.

### Changed

- Dependencies brought up to date: Tauri 2.12, sysinfo 0.40, winreg 0.56, dirs 7, Vite 8,
  jsdom 31, lucide-react 1, eslint-plugin-react-hooks 7, and tauri-action 1 for releases. The
  frontend is now compiled for Safari 15, the WebKit of macOS 12, the oldest release Prune
  supports; Vite 8 cannot target the Safari 13 the build used to name.
- The Docker card starts out loading, rather than idle for the moment before its first reading
  arrives.

## [0.2.1] - 2026-11-14

The same Prune as 0.2.0, packaged so that macOS will open it.

### Fixed

- A downloaded copy of the macOS app could be reported as damaged, with no way to allow it.
  Without a Developer ID certificate only the executable was signed, by the linker, while the
  bundle claimed sealed resources, which macOS reads as tampering. The whole bundle is now
  signed ad hoc, so macOS treats it as an app from an unidentified developer, which can be
  allowed once in System Settings → Privacy & Security. The release workflow now checks the
  signature and fails rather than publish the broken form. 0.1.6 and 0.2.0 were affected.

## [0.2.0] - 2026-11-14

Storage you can see, and totals you can believe. A disk view to find where the space went, AI
models and data accounted for without ever offering what cannot come back, protected space
reported apart from what can be removed, and sizes that agree with `du`. Nothing Prune removes
changed in kind: the safety rules are the same or stricter, and the operation log and settings
file are read as before.

### Added

- Storage overview with live volume capacity, a low-space warning, and quick analysis paths.
- Clickable folder space map, ranked folders, search, breadcrumbs, and 100-row pagination.
- Whole-disk/external-drive analysis shortcuts and a folder-to-project-review handoff that
  suggests a scan scope without automatically scanning, selecting or deleting anything.
- Per-folder skipped-path details and explicit partial results after cancellation or read errors.
- Post-cleanup available-capacity readings, with retry independent of the cleanup operation.
- Unity `Library` cache discovery only when sibling `Assets` and `ProjectSettings` directories
  identify a Unity project. Assets, Packages and ProjectSettings are excluded from artifact
  discovery. Library is Low Risk, never automatically selected, and still requires preview.
- AI models and data, a category of its own shown in the Developer view. Downloaded models —
  Hugging Face, LM Studio, PyTorch hub, Whisper — are Medium Risk: they come back, but only by
  downloading them again. Codex scratch folders are Medium and skip anything touched in the last
  day. Anything else in `~/.cache` is High Risk, since Prune cannot tell a cache from a
  program's own files there. Ollama models, Codex conversations and worktrees, Claude Code
  transcripts and the Claude desktop virtual machine are Protected: listed with their size so
  the space is accounted for, never removable through Prune. None of it is ever selected
  automatically, by the interface or by `prune clean --yes`.
- `prune clean --except <path>` leaves out anything at or under a path, compared with links
  resolved, so `/var/folders` and `/private/var/folders` match. Repeat it for more paths.
- Every release carries `SHA256SUMS`, taken from the release's own files after they are
  attached; README explains how to check a download.
- CodeQL analysis of the engine, the interface and the workflows, grouped Dependabot updates,
  CODEOWNERS, and a private route for security reports.
- Protected space is reported apart from what can be reclaimed, in the dashboard headline, the
  category list, and `prune scan`'s summary; a scan that finds only protected data exits as
  having found nothing to clean.

### Changed

- The dashboard fits on one screen at the default window size and at the smallest, with
  nothing below the fold: the disk as one line, what can be pruned beside where it is, three
  observations in one row, and live CPU per core, memory, network and uptime, which open the
  Monitor. Protected space is named under the figure rather than left out silently.

### Fixed

- Sparse files are counted by the space they occupy, not the size they report. A temporary
  directory holding eight hundred 160 GB virtual machine images that took no space was
  reported as 139 TB found on a 2 TB disk.
- A local release build on recent macOS toolchains failed with "can't find crate for
  `ctor_proc_macro`"; build-time crates are no longer stripped.
- Older folder/filter requests can no longer replace the latest navigation or scan results.
- Folder loading failures offer retry instead of an endless loading placeholder.
- Cancelled disk analysis retains its cancelled state in the cleanup session.
- Very short analyses no longer lose completion events that precede the launch response.
- Summary reconciliation recovers results when native completion notifications are missed,
  without duplicate completions resetting folder navigation.
- Cleanup invalidates earlier folder/filter reads and refreshes the intended destination, so
  deleted rows and pre-cleanup folder totals cannot reappear from an older request.
- Cleaner and Storage immediately acknowledge cancellation, including requests made before
  scan launch returns, and wait for completion rather than claiming OS work already stopped.
- Cleaner recovers missed completion events, rejects stale previews and duplicate cleanup,
  and retains rows when a cleanup result cannot be verified.
- Storage and app removal share Cleaner's preview lifecycle, so late previews cannot overwrite
  a cleanup in progress. Rescan and dismissal cannot abandon pending cleanup, and incomplete
  or contradictory IPC results are rejected before changing lists or claiming success.
- Folder pages stay bounded to 100 rows instead of accumulating every preceding page.
- Preview explicitly distinguishes high-risk items and excludes blocked items from totals.
- Cleanup results distinguish reported file sizes from current available disk space; moving
  files to Trash is not presented as reclaiming space.

### Notes

- Sizes count the space a file occupies, but each APFS clone is counted as if it were its own
  copy, and a file a running program still has open keeps its space until that program closes
  it. Moving to the Trash frees nothing until it is emptied. For all three reasons the gain in
  available space can be smaller than the total Prune removed; on one machine, emptying 232 GB
  from the Trash gave back 43 GB, most of the rest held by a running virtual machine.
- The macOS and Windows installers are not signed, as with earlier releases: macOS asks for
  the app to be allowed in Privacy & Security, and Windows SmartScreen warns, the first time.

## [0.1.6] - 2026-10-07

Fixes to the Windows uninstaller button, to how Prune waits for Docker, and to reading a damaged
operation log. The engine changed this time, but not what it writes: the operation log's format
and the settings file are as they were, and nothing is removed that was not before — the safety
rules are, if anything, stricter.

### Fixed

- **"Run vendor uninstaller" on Windows did nothing for almost every application.** The
  command was handed to `start` as one piece, so `MsiExec.exe /X{...}` reached it as a single
  program with that whole text for a name, which does not exist. Only a command that was a bare
  path with no arguments ran; that rules out nearly every MSI uninstaller and most others. It now
  reaches the shell as written.
- **That button also chose the silent uninstall when an application registered one.** Many
  installers register both an ordinary and a "quiet" uninstall command; the quiet one has no
  window and no confirmation. The button is a single click with no preview, so with the quiet
  command it uninstalled the application on the spot, around the rule that nothing is removed
  before you have read what will go — and an application cannot be got back. Only the ordinary
  command is offered now, and an application that registered only a quiet one is offered no
  button. Command text containing `&`, `|`, `<`, `>` or `^` outside quotes is refused rather than
  handed to the shell.
- Docker that did not answer left the Developer screen reading it for good. Docker Desktop that
  is starting, or has frozen, accepts the connection and says nothing, and Prune waited with no
  limit — and every refresh started another blocked wait behind the first. Asking Docker what it
  holds now gives up after 45 seconds and says so. Asking it to reclaim space is not limited: that
  can legitimately take minutes, and stopping Prune's wait would not stop Docker's work.
- On Windows, each question put to Docker briefly opened a console window, because Windows gives
  a console program started from a windowed one a window of its own. It no longer does.
- A damaged line in the operation log could hide every entry after it. The history is listed
  newest first, so what was lost was exactly what the screen is for. A write cut short by a crash
  can leave a line that is not valid UTF-8; reading the log as text stopped at the first one.
  The same line made the log's periodic shortening fail on every later write, so a log with one
  bad line in it would never be shortened again. And a record written after an unfinished line
  was glued onto it and lost along with it. The log is now read as bytes, bad lines are skipped,
  and a new record always starts on a line of its own.

## [0.1.5] - 2026-10-06

Three corrections to the interface and one to how removal starts out. The engine is untouched, so
the settings file, the operation log and the safety rules are exactly as they were.

### Changed

- **"Delete permanently" no longer outlasts the run it was chosen in.** It used to be remembered
  between runs, so choosing it once turned every later cleanup, whenever Prune was next opened,
  into one that cannot be undone, whether or not you still remembered choosing it. Prune now
  always starts with the recoverable option, and permanent deletion holds until you quit. If you
  had already chosen it, that choice is discarded the first time 0.1.5 starts. Settings says so.
- The browser preview (`pnpm dev`) accepts `?platform=windows` to show the Windows wording and
  layout without a Windows machine.

### Fixed

- On Windows the interface said "Move to Trash" on the button that puts things in the Recycle
  Bin, and again in the confirmation, the result and the settings. It now uses the word the
  platform uses. The cleaner's introduction also listed "the Trash" among the places Prune looks
  through, which it does not do on Windows, where the Recycle Bin is not scanned; it no longer
  says so there.
- Text fields gave a keyboard user no sign of focus. The filter in the cleaner, the search in the
  uninstaller and the two folder fields drew a box with a bare input inside it, and the input
  had no outline, so focusing one changed nothing on screen. The box now takes the focus ring.
  The search in the uninstaller, the directory field in Disk and its custom-size field were also
  named only by their placeholder text, which assistive technology does not treat as a name; they
  now have one.

## [0.1.4] - 2026-10-06

The interface, corrected where walking every screen of it found something wrong. Nothing about
what Prune finds or removes has changed: the engine is untouched, so the settings file, the
operation log and the safety rules are exactly as they were.

### Fixed

- Clicking an application in the uninstaller could open a different one, or none. Sizes are
  measured one application at a time and the list re-sorted by size after each, so every row
  moved while measuring was under way. The list now keeps name order until measuring is over and
  only then puts the biggest first. An application whose size could not be measured showed "…"
  for good — the same mark that means "still working" — and now shows "—" once measuring has
  finished, with a note saying why.
- Anything last touched more than thirty days ago printed its full date and time in the system
  locale: on a Korean machine, "2026. 09. 04. 오전 03:36" in the middle of an English row, three
  lines tall beside rows reading "26d ago". Ages now keep one short shape — "2mo ago", "1y ago" —
  and the operation log's absolute times are written 2026-09-04 03:36 whatever the locale.
- "1 files", "1 items", "1 months since work". Every count in the interface now agrees with its
  number.
- A folder was shown as inside your home directory whenever its name merely started with yours:
  with a home of `/Users/dev`, the folder `/Users/developer/x` read as `~eloper/x`. Paths are
  abbreviated only at a folder boundary.
- The Large Files tab counted at a different threshold from the list beneath it, so the badge
  said 11 above a list of 9. It now counts what it shows.
- Closing the notice that says some locations are hidden from Prune did nothing lasting: every
  screen builds its own, so it was back one click later. It now stays closed for the rest of the
  run. It is not remembered beyond that, deliberately — it says every total on screen is smaller
  than the truth, and one click silencing it for good would let you trust a number you had been
  told not to.
- Shortcut hints read "⌘1" on Windows, whose keyboards have no ⌘ key. They now read "Ctrl+1".
  Screen readers announced each menu item as "Dashboard, command 1"; the shortcut is now given
  to assistive technology separately instead of being part of the name.
- The "Worth a look" card sat flush against the list above it, and a result's file count such as
  "43,750 files" broke across two lines in every row.
- Monitor described itself as read-only above a table with a stop button on every row.

## [0.1.3] - 2026-09-22

The interface, laid out as a utility rather than as an administration console. Nothing about
what Prune finds or removes has changed.

0.1.2 carried this same work with the sections moved into a strip along the top. That was the
wrong trade for something people move between sections in — the strip had to fit the window,
the rail does not — so it was withdrawn before it was published and this release supersedes it.

### Changed

- The content sits in a column of a fixed measure rather than filling whatever width the window
  happens to have, so a line of text stays readable on a wide display.
- The home screen is one figure and one action — how much can be reclaimed, at a size you can
  read across a desk, with the button under it. It was previously three equal panels of live
  readings, a list and a history box, each bordered and shadowed alike, so nothing was more
  important than anything else and the only action was a small button in the corner of a card.
  The live readings are now a quiet line at the foot, where context belongs.
- Cards lost their shadow and softened their border, which was most of why every box on every
  screen carried the same weight.
- The cleaner's three separate clusters of controls became one bar, and the button that starts
  the work carries the number that makes it mean something: "Review 6 · 7.37 GB" rather than a
  bare "Review" beside a "Found 10.6 GB" label. Its rows, and the process table's, have room to
  be read rather than being packed like a spreadsheet.
- Startup no longer spends its right-hand column — where a row puts what you act on — on
  whether an item is a launch agent or a launch daemon.
- A disk scan reports its total first instead of chaining the total, the file count, the folder
  count and the scan duration together as though they mattered equally.

## [0.1.1] - 2026-09-22

A packaging fix. Nothing about what Prune does has changed; if 0.1.0 is installed and running,
there is no reason to hurry.

### Fixed

- The macOS disk image demanded that the MIT licence be agreed to before it would mount. `licenseFile` applies to every bundle at once — there is no per-installer setting in Tauri 2 — and on macOS that becomes a modal agreement, so `hdiutil attach` on the published `.dmg` answered "attach canceled" and any scripted install, Homebrew casks included, stopped there. MIT grants rights rather than asking for assent, so presenting it as something to accept was wrong twice over. The licence still ships: in the repository, in the command-line archives, and named in the application's own copyright string.

## [0.1.0] - 2026-09-21

The first release. Everything below is what Prune does on day one — there is no earlier version
to have changed from, so the Fixed entries record defects found and corrected during development
rather than regressions anyone shipped.

### Fixed

- The desktop app and the command line were both called `prune`, so they overwrote each other in `target/`. Running `pnpm tauri build` and then `./target/release/prune scan` opened the GUI and ignored the arguments, and a release cut from one directory could have shipped the desktop app under the command line's name. The desktop binary is now `prune-desktop` and a check in CI refuses any future collision. The bundle is still `Prune.app` and the command is still `prune`.
- The uninstaller's own view had no tests, including for the behaviour that was fixed in it earlier: that data another installed copy is still using is named as shared rather than quietly offered. Seven now hold that, and that something marked protected cannot be chosen by clicking its row or its checkbox, that selecting everything selects only what may be removed, that the button says whether it is uninstalling or only clearing up after, and that removal is asked for exactly what was ticked.
- A failed cleanup was drawn in the colour of a successful one. The badge at the top of the result — the largest thing on screen, and often the only thing read — stayed green whatever happened, with only a small icon inside it changing. It now matches the outcome: green when everything went, amber when some of it did, red when none of it did.
- Stopping a process trusted that the id still meant what it did a moment ago. The engine already re-applied its protection rules for exactly that reason — "by the time it arrives that id may belong to something else entirely" — but an id recycled onto an *ordinary* process passes every one of those rules, so the user could confirm one program and watch a different one die. The name they were shown now travels with the request and is checked against the process that actually holds the id. A caller with no name to check, such as `prune processes --stop 1234`, is served as before.
- The confirmation dialog had no tests, and it is the last thing anyone reads before something is removed. Ten now hold what it promises: that it lists every target with its path, that a blocked item says why it was blocked rather than being left out, that items which can only be deleted outright are named even when the button says "Move to Trash", that permanent deletion is called irreversible, and that the dialog cannot be dismissed halfway through a removal.
- The browser providers had no tests, and they are the ones that work *inside* a profile — beside cookies, logins, history, bookmarks and site data. A single wrong entry in the cache list would have started removing any of it, with nothing to catch it. The list is now pinned by a test that lays out a realistic profile and fails, by name, if anything outside it is ever reported. Which platform's profile directories are used is also chosen by argument rather than by `cfg!`, so the Windows answer is reachable from a test on either machine.
- "Ask to quit" reported a refusal the system never made. Windows has no POSIX signals, so there is nothing polite to send, and the code read that absence as the process having refused — leaving the Monitor's gentler option failing with a misleading message. It now says what is actually true: asking is not available here, and forcing is the only way, which loses anything unsaved. It does not quietly force instead, because the label promised to ask.
- A test of the custom-provider path tokens wrote its fixture as Unix paths. `expand` refuses anything that is not absolute, which is what makes `relative/path` no location at all — and on Windows `/home/u` is not absolute, it is relative to the current drive. The engine was right to refuse it; the test was measuring its own fixture. It now builds paths from a root the running platform calls absolute.
- The command-line tests assumed macOS. The cache provider deliberately looks in different places per platform — a unified `Caches` directory on macOS, specific well-known locations under `%LOCALAPPDATA%` on Windows, which has no single cache directory — but the test fixture only ever laid out the macOS shape, so on Windows a scan correctly reported no application caches and three tests read that as a failure. The engine was right; the tests were not. They now lay out both, and the one asserting that Prune refuses to stop the init process accepts that Windows has no pid 1 to refuse.
- The Windows CI job could not run the IPC tests at all. `src-tauri` still carried Tauri's mobile crate types (`staticlib` for iOS, `cdylib` for Android) although Prune builds neither, and on Windows the `cdylib` made the integration test link against `prune_lib.dll`; the test binary then failed to start with `STATUS_ENTRYPOINT_NOT_FOUND` before a single test ran. A plain `rlib` is what both consumers want.
- Windows had no tests at all. It is an advertised platform, it builds in CI, and none of the logic deciding what an uninstall may delete was covered — while the same logic on macOS had a shared-folder rule and four tests behind it. One uninstall could have claimed `%LOCALAPPDATA%\\Programs`, where every per-user installation lives and which cannot be added to the protected list because those applications are exactly what the uninstaller is for, or a vendor folder such as `%APPDATA%\\Microsoft`, which holds Office templates, mail signatures and the Start Menu. Windows now has the same rule, and the rules are compiled and tested on every platform rather than only on the one they ship to.
- The README and the architecture document described a project several phases behind the one in the repository: the disk analyzer, uninstaller, startup manager and command line were all marked as planned or as a read-only prototype, and the prototype they named had been deleted. Every one of them ships. Also corrected: the risk table implied that everything below High Risk is pre-selected, when only `Safe` ever is.
- "Select safe items" ticked the Trash even when the mode was "Move to Trash". Items already in the Trash can only be deleted outright, so one irreversible item sat among a list the user had been told was recoverable. `prune clean` already refused this, with the reasoning written down; the desktop app now applies the same rule. Choosing "Delete permanently" is asking for exactly that, so there it is still included.
- Six locks in the command layer still panicked on a lock a previous panic had poisoned, including the one on the removal path — one bug in one action would have left cleaning broken until the app was quit and reopened. They recover like the rest, which is sound because everything they guard is a cache and every path is re-validated at the moment of deletion.
- Uninstalling one copy of an application could delete the data another copy was using. Keeping `App-v1.2-backup.app` beside `App.app` is ordinary, and both read the same caches, preferences and application support, because those are keyed by bundle identifier rather than by which file was launched — so Prune offered the same leftovers under both, and removing the backup would have taken the working copy's settings with it. Found on a real machine, where two copies of one application shared every leftover. The leftovers are now reported as protected while more than one copy is installed, with the other copy's location named; once it is gone, a rescan offers them normally.
- A disk analysis held far more memory than it needed. Every directory stored its full path, and a `HashMap<PathBuf, usize>` stored the same path again as a key — on a tree with a million folders, twice a million paths, kept for as long as the analysis was, and the app keeps the last three. Nodes now know only their name and their parent; a path is rebuilt by walking up, and a lookup walks down. Measured on a 7.2M-file tree: peak memory fell from 564 MB to 142 MB with no change in speed.
- The largest-files list kept a side table that could only grow: every file that was ever briefly in the top two thousand stayed in it. On a tree walked smallest-first that is one entry per file — hundreds of megabytes on a home directory, to produce a list of two thousand. The paths live in the heap now, so the memory is bounded by the size of the list.
- The interface had no live regions at all, so a screen reader user was told nothing when a command failed, nothing while a two-minute scan ran, and nothing when it finished. Failures are now announced, the scan progress bar reports its position, and a completed scan says what it found. A polite region names the place being searched and nothing more — the file count and current path change several times a second and would talk over everything else.
- An error from a timer could not be dismissed. The Monitor polls every two seconds, so an unreachable backend set the same message again the instant the toast was closed. Dismissing now remembers the message, and a different failure still speaks up. Escape closes it.
- The faintest text failed WCAG AA at 2.94:1 in light and 3.27:1 in dark, and it is not decoration — it carries file paths, dates and item counts. Every text colour now clears 4.5:1 against every surface it can sit on, in both themes, with the three levels of text kept visibly apart. A test reads the palette out of the stylesheet and checks every pair, so a future shade adjustment cannot quietly take a category of information below the line.
- Prune was one of the busiest processes in its own process list. A live snapshot enumerated every mounted volume and walked all 2,600 processes, and the Monitor asked for one every two seconds: 439ms of work per tick, most of it re-reading disk capacities that had not changed. Volumes are now read at most once every ten seconds (and immediately after anything is removed, which is the one moment a stale free-space figure would be obvious), the process table is reused for the count rather than walked again, and each refresh asks only for the fields that are displayed. A snapshot went from 439ms to under a millisecond, and a process listing from 140ms to 55ms.
- Polling stopped for a window nobody is looking at. Leaving Prune open behind another window kept it reading the machine every two seconds, which costs battery for a view that cannot be seen. It pauses when the window is hidden and takes a fresh reading the moment it comes back, so what appears is current rather than however old the last one was.
- `prune processes` reported every process at 0.0% CPU. A process's share is the work it did between two readings and a one-shot command only took one, so the "busiest first" order was quietly "largest first" instead. It now takes both readings.
- "No network" is now checked rather than asserted. `scripts/check-no-network.sh` fails the build if any HTTP client or TLS stack appears anywhere in the workspace, or if anything socket-capable at all appears in the engine, and prints the dependency path that introduced it; a test does the same for the interface, refusing `fetch`, websockets, remote imports and the usual analytics packages. It also corrected the claim it was meant to enforce: the engine has no network crate at all, and the desktop app carries `tokio` because Tauri's own runtime needs it — the single-instance handover uses a Unix socket or a named pipe, which is local IPC, not a network.
- A path approved for removal was only checked once. Validation resolves the folders above a target, but removal happens later — after a preview the user reads, and after every other item in the plan — and in between anything with write access to the home directory could replace one of those folders with a link pointing elsewhere; `remove_dir_all` would then walk through it. The route is now re-resolved immediately before removal and the removal is refused if it changed.
- Settings were written in place, which truncates the file first. A crash or a full disk in between left an empty file where the user's project folders had been, and the next start silently fell back to guessing. The new settings are written beside the old ones and renamed over them, so the file on disk is always one version or the other.
- The operation log grew without limit. It is one line per removal and nothing ever trimmed it, so a machine cleaned regularly for a year would carry a history that had to be read in full every time the log was opened. It is now capped, and passing the cap rewrites it with the newest thousand entries kept — the same way settings are written, so a failure mid-rewrite cannot lose the history.
- Typing in the results filter was sticky. At the scale a real machine produces — a hundred projects, five hundred artifacts — every keystroke re-rendered the entire list, because nothing below the filter field was memoised. The list now updates a beat behind the field rather than blocking it, the rows and project sections skip renders whose input has not changed, and each section watches only its own selected count rather than the whole selection. Measured on the same tree: the median keystroke fell from 35ms to 2ms and the worst from 157ms to 7ms, and in a production build a burst of thirteen keystrokes and a five-hundred-item select both stay under the browser's long-task threshold.
- One panic could leave the application broken until it was quit and reopened. Rust poisons a lock when a thread panics holding it, and every later use panicked in turn; the locks now recover, which is safe here because everything they guard is a cache of scan results and removal re-validates every path at the moment of deletion rather than trusting anything cached.
- A rendering error blanked the window with nothing to read and nothing to click. An error boundary now explains that nothing was removed and offers a way back.
- Prune refused to start when its data directory could not be used. A bundled app has no console, so it simply did not open and nothing explained why. Opening the operation log can no longer fail: the directory is created on first write, an unreadable history reads as empty, and the application starts either way — losing the history is a degraded state, not a reason to refuse to run.

- `prune clean` emptied the Trash while promising to move things there. Items already in the trash can only be deleted outright, so a run that reads as reversible must leave them alone; it now does, and says why instead of reporting "nothing to remove".
- Uninstalling an application could offer to delete a vendor folder several products share. Removing one Google application would have taken Chrome's profiles and Drive's data with it. Vendor folders are never claimed now, but the product folder inside one still is, so Google Chrome correctly reports `Application Support/Google/Chrome` and leaves `Application Support/Google` alone.
- Old installers no longer match `.zip` on Windows. A zip is as likely to be a download worth keeping as an installer.
- A cleanup that succeeded but could not be written to the operation log was reported as a failure. The files were already gone, so the user was told the opposite of what happened and might have run it again. The removal now succeeds and the result carries the logging problem, which the result dialog shows.
- Scan sessions, cleanup plans and disk analyses were kept for the life of the process. An analysis of a home directory holds one node per directory — tens of thousands on a real machine — so a session spent scanning a few times grew steadily. Only the most recent few are kept now.
- Revealing a path in the file manager accepted anything under `/private`, so `/etc/hosts` was refused while `/private/etc/hosts`, the same file, was allowed. The check now compares canonical paths against the directories Prune actually works in.
- The Cleaner and Developer sections share one selection, but the Review button built its plan from everything selected anywhere. Selecting in Developer and then reviewing in Cleaner produced a plan bigger than the number on the button. Each section now plans only what it shows.

### Added

- Tauri 2 + React + TypeScript + Tailwind foundation with dark/light theme and sidebar navigation (Phase 1).
- `prune-core` crate: safety policy (whitelisted roots + protected paths), size calculation, trash/permanent removal, parallel provider scanning with progress and cancellation, overlap de-duplication, JSON-lines operation log.
- Dashboard with live storage / memory / CPU and potential cleanup summary (Phase 2).
- Cleaner: application caches, logs, temporary files, Trash, old installers, Chromium-family and Firefox caches (Phase 3).
- Developer: npm, pnpm (store plus registry metadata and dlx), Yarn, Bun, node-gyp, Deno, Playwright, Puppeteer, Cypress, Electron, pip, uv, Gradle, Maven, Cargo, Go, NuGet, CocoaPods, Swift Package Manager, pub, RubyGems, Composer, JetBrains, Homebrew, Xcode DerivedData / Archives / Device Support, Simulator caches, and a project artifact finder (`node_modules`, `target/`, `build/`, `dist/`, Python caches, virtualenvs, …) (Phase 4).
- Disk analyzer: single-pass directory tree with drill-down, largest files with size filters, file type statistics, cancellable; large files feed the same preview → remove pipeline (Phase 5).
- Uninstaller: application discovery (macOS `.app` bundles, Windows uninstall registry), leftover data matched by bundle identifier and bundle name, sizes measured in parallel, and removal through the same preview pipeline. System applications are listed with a protected bundle so only their leftovers can go (Phase 6).
- Startup manager: launch agents and daemons on macOS (with launchd's override database deciding the real state), `Run` registry keys and Start Menu Startup folders on Windows. Toggling is reversible and writes only to the override database / `StartupApproved`; nothing is deleted and items shared by all users stay read-only (Phase 7).
- Docker: what it is holding (images, containers, volumes, build cache) and two conservative ways to reclaim space. This is the one cleanup that does not go through Prune's pipeline, because the data lives inside Docker rather than in files Prune may touch, so the exact command is shown before it runs and Docker's own output is shown afterwards. `docker system prune` is used without `-a` and never with `--volumes`, so images in use and all volumes survive.
- Monitor: CPU per core, memory, swap, disks, network throughput, and top processes. A process can be asked to quit or forced to stop, with the same rule as everywhere else — Prune refuses what it must not touch: the kernel and init, anything that holds the session together (WindowServer, loginwindow, Finder, lsass.exe, explorer.exe and friends), processes owned by another user, and itself. The rules are re-applied at the moment of stopping, not trusted from the caller, and are also available as `prune processes --stop`.
- Preview (dry run) → confirm → remove → operation log pipeline with `Move to Trash` / `Delete permanently` modes.
- A stopped scan now says its results are partial instead of presenting a smaller total as the whole picture.
- Releasing is documented and scripted: `scripts/set-version.sh` writes the version everywhere, and tagging builds the desktop bundles and the CLI for macOS and Windows into a draft release.
- Animation is switched off for anyone whose system asks for reduced motion. All of it is decorative: a spinner that does not spin still says "working".
- The window reopens where it was left, and a second copy hands over to the one already running instead of scanning the same machine twice.
- Cache locations can be added without rebuilding. `providers.json` in the application data directory is read at start-up and its entries join the built-in providers, with `~` and `{cache}`-style locations so one file serves both platforms. A file only chooses where to look: every path it produces goes through the same safety layer, ids cannot shadow a built-in one, and a malformed entry is reported rather than silently skipped, because a provider that quietly failed to load looks exactly like one that found nothing.
- The dashboard has an opinion. A "Worth a look" card reads the scan and names the few things a total cannot say — dormant projects and what they hold, what can go with nothing at stake, a single directory that dwarfs the rest — and each one opens the section where it can be acted on, already filtered. It counts only what that destination will show, so the headline, the button and the plan all agree. Nothing there removes anything.
- Project artifacts are grouped by the project they belong to, with how long since anyone worked on it. A real machine produced 797 artifact directories; as 112 project rows, sorted by size and marked when nothing has touched them in three months, the list becomes something a developer can act on. The project is the nearest ancestor holding a `.git` directory, so a monorepo's scattered build folders count as one project, and the date comes from that repository's own metadata — an unknown date is reported as unknown, never as very old.
- Scan results can be filtered by name, path or kind and narrowed to safe items only, and are listed biggest first. With thirty providers and hundreds of project artifacts, the list needed a way in.
- Dashboard's Review & Clean arrives with the safe items already ticked.
- Command palette (⌘K / Ctrl+K) and ⌘/Ctrl + digit shortcuts for every view.
- Project folders are configurable: the developer scan searches the folders you name instead of the ones Prune guesses, persisted in `settings.json` next to the operation log. Folders must be inside your home directory, since that is the only place Prune can remove anything, and an unusable setting falls back to the guessed folders rather than silently disabling the scan. The Developer view says which folders it is searching and whether they were guessed.
- Permission awareness on macOS: locations the OS hides (Trash, Safari data, Mail, Messages) are detected and reported with a banner and a shortcut to the Full Disk Access settings, instead of silently shrinking every scan total.
- The project artifact walker measures what it found in parallel as well, cutting that scan from ~145s to ~100s on a machine with 789 artifacts and 4.1M files.
- Directory sizing is split across threads: the tree is divided into at least 32 independent subtrees (descending up to four levels to find them) and walked in parallel, with hard links still counted once through a sharded inode set. On a 12-core machine a 622k-file pnpm store drops from ~50s to ~20s and a 368k-file Gradle cache from 38s to 23s, with byte-identical results.
- Frontend tests for the selection, preview, execute and cleanup-bookkeeping logic in every store, plus component tests asserting that a protected target can never be selected and that dialogs trap and restore focus.
- IPC integration tests on Tauri's mock runtime covering the real command surface, including a full disk scan → preview → execute → operation log cycle.
- A `prune` command line built on the same engine: `status`, `providers`, `scan`, `clean`, `disk`, `apps`, `startup` and `log`, each with `--json` for scripting and meaningful exit codes. `clean` is a dry run unless `--yes` is passed and never selects anything riskier than low on its own. The read-only example prototypes it replaces have been removed.

[unreleased]: https://github.com/bonjin-app/prune/compare/v0.2.9...HEAD
[0.2.9]: https://github.com/bonjin-app/prune/compare/v0.2.8...v0.2.9
[0.2.8]: https://github.com/bonjin-app/prune/compare/v0.2.7...v0.2.8
[0.2.7]: https://github.com/bonjin-app/prune/compare/v0.2.6...v0.2.7
[0.2.6]: https://github.com/bonjin-app/prune/compare/v0.2.5...v0.2.6
[0.2.5]: https://github.com/bonjin-app/prune/compare/v0.2.4...v0.2.5
[0.2.4]: https://github.com/bonjin-app/prune/compare/v0.2.3...v0.2.4
[0.2.3]: https://github.com/bonjin-app/prune/compare/v0.2.2...v0.2.3
[0.2.2]: https://github.com/bonjin-app/prune/compare/v0.2.1...v0.2.2
[0.2.1]: https://github.com/bonjin-app/prune/compare/v0.2.0...v0.2.1
[0.2.0]: https://github.com/bonjin-app/prune/compare/v0.1.6...v0.2.0
[0.1.6]: https://github.com/bonjin-app/prune/compare/v0.1.5...v0.1.6
[0.1.5]: https://github.com/bonjin-app/prune/compare/v0.1.4...v0.1.5
[0.1.4]: https://github.com/bonjin-app/prune/compare/v0.1.3...v0.1.4
[0.1.3]: https://github.com/bonjin-app/prune/compare/v0.1.1...v0.1.3
[0.1.1]: https://github.com/bonjin-app/prune/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/bonjin-app/prune/releases/tag/v0.1.0
[#1]: https://github.com/bonjin-app/prune/issues/1

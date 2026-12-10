# Spike AZ-3881: gate S2, 100,000 watched files on Linux and Windows

**Ticket**: AZ-3881 (E-24/c01, gate S2), component 14_desktop_daemon
**Run**: 2026-12-10, batch 174
**Verdict**: the AC-15 budget holds on both OSes, on one condition: on Windows the file id must come from the folder listing, not from opening each file.

## Setup

- **Linux**: developer workstation, AMD Ryzen 9 3900XT, Ubuntu 26.04.1, kernel 7.0.0-48, ext4 on NVMe, load average 1 to 5 from other work. Run natively, not in a container.
- **Windows**: WIN-LAP (`tests/environment.md`): i7-8665U, 16 GB, NVMe, NTFS, Windows 11 Pro 26300, Defender real-time protection on, no exclusion on the test folder. The owner's browser was open: the CPU was 35 to 71 % busy when each run started.
- **Probe**: throwaway release build (Rust 1.97.1), not in the repository: notify 8.2.1 recursive watcher, walk plus stat without following links, rusqlite 0.41.1 in WAL mode with the daemon's own schema (`local_index/migrations/0001_init.sql`) and pragmas, 1,000 rows per transaction, one lookup per file.
- **Tree** (DS-11 shape): 100,000 files of 1 to 16 KiB in 3,906 folders, files at depths 1 to 6.
- **Cold**: Linux, the page, inode and dentry cache of the run's cgroup was reclaimed first; Windows, the system file cache and standby list were emptied. Neither machine was rebooted.
- **Not as the spec asked**: the Windows runs had an administrator token (a run with `runas /trustlevel` still reported an elevated token). `max_user_watches` on the Linux host is 501,210, not 524,288; only 3,906 were used.

## AC-1: numbers (three runs each, median / worst)

| Measure | Linux | Windows | Target / failure |
|---|---|---|---|
| Watch registration | 0.99 s / 1.01 s, 3,906 watches (one per folder, none per file) | 1 ms / 6 ms, 1 handle | none |
| First scan, cold, with index writes | 2.7 s / 2.8 s | ids from the folder listing: **17.3 s / 20.2 s**; one open per file for the id: 48.5 s / 51.5 s | 30 s / 60 s |
| Resident memory after the scan, 100,000 rows | 10.0 MB / 10.1 MB | 9.1 MB / 9.2 MB | 80 MB / 100 MB |
| Idle CPU over 10 min, of one core, no rescan in the window | 0.002 % / 0.002 % | 0.037 % / 0.044 % | 0.5 % / 1 % |
| Resident memory with 16 MiB of filled upload buffers | 27.7 MB / 27.8 MB | 26.3 MB / 26.3 MB | 80 MB / 100 MB |

The Linux first scan wrote rows as already synced (node id, revision, hash), which costs more than a real first scan; it is an upper bound. On Windows the same rows took 69 to 82 s with one open per file. That was the probe's fault, not a verdict: a file found by a first scan has no node id yet. The Windows figures in the table use rows without them, as the daemon will write them.

### What a rescan costs (warm, every file compared with its row)

| | CPU per rescan | Averaged over the 15 min interval |
|---|---|---|
| Linux | 0.55 to 0.62 s | 0.07 % of one core |
| Windows, size and mtime only | 1.9 to 3.0 s | at most 0.33 % |
| Windows, one open per file for the id | 14.7 to 21.6 s | **up to 2.4 %, over the 1 % limit** |

A folder listing that returns the id costs 1.0 to 1.4 s of CPU for the whole tree, without the row comparison.

### Where the Windows time goes

- `GetFileInformationByHandleEx` with `FileIdExtdDirectoryInfo` on the folder handle returns name, size, mtime, attributes and file id together. All 100,000 ids, sizes and mtimes were equal to the ones read by opening each file.
- Index writes alone, 100,000 rows: 11.7 s for rows not yet synced, 36.2 s for synced rows (random node ids spread over a second index). 10,000 rows per transaction instead of 1,000: 7.0 s. A 16 MB SQLite cache instead of the default: 10.0 s, for 15 MB more memory; not worth it.
- Index file: 49 MB on Linux, 62 MB on Windows, not the 11 MB 14 §4 stated.

## AC-2: verdict

| Measure | Linux | Windows |
|---|---|---|
| First scan | pass (target met) | pass (target met) with ids from the listing; with one open per file it misses the 30 s target and stays under 60 s |
| Idle CPU | pass | pass; with one open per file the rescans alone break the 1 % limit |
| Resident memory | pass | pass |
| Memory with the 16 MiB cap | pass | pass; the R27 cap stays at 16 MiB |

The probe has no tokio runtime, TLS, keyring or tray, so its memory is a floor: the rest of the daemon has about 50 MB to the target. PT-14-1 on the real daemon (E-31) stays the gate of record.

## AC-3: the Linux watch limit

Run in a user namespace with `max_inotify_watches` 2,000 against 3,906 folders (the host limit was not changed).

- `watch()` returns `Err` with `ErrorKind::MaxFilesWatch` and the path of the first folder that did not fit. Nothing arrives through the event callback.
- The 2,000 watches already registered stay active. A new file was reported in 53 of 101 sampled folders and **missed without any signal in 48**.
- So the daemon can detect the limit only from the return value of `watch()`, and must then drop the partial watcher.

## Also found

- **The scan triggers the watcher on Linux.** notify 8.2.1 subscribes to inotify `OPEN` and has no setting to leave it out. Each walk of the unchanged tree produced 11,716 events, three per folder. Every event treated as "maybe changed" would make each rescan mark every folder, and reading a file to hash it would do the same.
- **Windows buffer overflow is silent**, as 14 §7 says: the callback receives the byte count as `_bytes_written` and ignores it (`notify-8.2.1/src/windows.rs:333`), with a 16 KiB buffer. Read in the source, not provoked.

## AC-4: consequences

| Consequence | Carried by |
|---|---|
| Windows `walk` fills `FileStat.id` from the folder listing, never from one open per file | AZ-3893, Constraints and AC-7 |
| Drop inotify open events before they become hints; a rescan of an unchanged tree produces no hints | AZ-3894, Constraints and AC-9 |
| Detect the watch limit from the return value of `watch()` and drop the partial watcher | AZ-3894, Constraints |
| With the 60 s rescan interval of AZ-3894 AC-7 a Linux rescan averages 0.9 to 1.0 % of one core, at the limit itself | AZ-3894, Risks |
| In-flight cap (E-23) | no change |

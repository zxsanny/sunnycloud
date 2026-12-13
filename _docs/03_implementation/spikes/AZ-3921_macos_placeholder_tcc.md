# Spike AZ-3921: macOS dataless files and privacy refusals seen by a background agent

Status 2026-12-13: **measured on macOS 26.6.2 (build 25G83), Apple silicon.** Older macOS and Intel:
`NOT-RUN(HW-DEVICE)`. The rules that follow from it are in 14 §5 (*macOS placeholders and privacy*) and §15.

## Method

A throwaway Swift program (not kept in the repository) in an ad-hoc signed `.app` with a bundle id of its own, run as a
LaunchAgent in the signed-in user's `gui` domain on the owner's Mac. It took one command at a time from a file and
logged only counts, errno values and its own test files.

- Placeholders: it made 14 files of 256 KB in an iCloud Drive folder of its own, waited for the upload, evicted them
  with `FileManager.evictUbiquitousItem`, then made one call on each and read `st_flags` and `st_blocks` right after
  and 6 s later. "Stays dataless" below means the flag was set and `st_blocks` was 0 at both reads.
- Privacy: it looked at `~/Documents`, `~/Desktop`, `~/Downloads` and `~/Library/Safari` once a second. The operator
  answered the macOS prompts and turned the grant on in System Settings.

Everything it made was removed afterwards: the agent, the app and its registration, its privacy entries
(`tccutil reset All <bundle id>`) and the iCloud test folder (iCloud keeps deleted files in *Recently Deleted*).

## Dataless files (AC-1)

After eviction all 14 files: `SF_DATALESS`, `st_blocks` 0, `st_size` 262144, the same name, no `.icloud` stub.

| Call | Answer | File afterwards |
|---|---|---|
| `lstat`, `stat`, `fstatat` (no follow), `getattrlist` (flags and file id), `access`, `listxattr` | ok, 0 ms | dataless |
| `open` `O_EVTONLY`, `O_RDONLY`, `O_WRONLY` | ok, 0 ms | dataless |
| `rename` | ok, 0 ms | dataless |
| listing the parent (names; and with size, time, file id) | 13 entries, 0 ms | all 14 files dataless |
| `open` + `read` 1 byte, policy as launched (off) | `EDEADLK`, 0 ms | dataless |
| `open` + `read` 1 byte, materialization set off | `EDEADLK`, 0 ms | dataless |
| `open` + `read` 1 byte, materialization set on | 1 byte, **1205 ms** | **local, the whole file** |

- `getiopolicy_np` of the agent as launched: 1 (off).
- Evicting the folder that held two of the files did not make the folder dataless (size 128, no flag); it listed 2
  entries with the policy off and on, and the files stayed dataless.
- Not tried: `mmap`, `copyfile`, `clonefile`, writing or truncating, trash, listing a folder that is itself dataless.

## Privacy refusals (AC-2)

**A prompt appears** for `~/Documents`, `~/Desktop` and `~/Downloads`, one per folder, naming the app. The `open` of
the folder blocks until it is answered (1.5 to 1.9 s here: the time the operator took). `lstat` and `access` answered
ok before the prompt was shown.

`~/Documents` after *Don't Allow*, steady for more than an hour with one look a second and no new prompt:

| Call | Answer |
|---|---|
| `lstat` of the folder | ok |
| `access`, `open(O_RDONLY \| O_DIRECTORY)`, `opendir` | `EPERM` |
| `open` of a name that is not there | `ENOENT` |
| create a new file, then delete it | **ok** |

**Grant.** The operator turned *Documents Folder* on in System Settings → Privacy & Security → Files & Folders. The
system wrote it at 13:54:16.205 and the next look, 13:54:16.535, listed the folder. Same process: it was not killed or
restarted.

For comparison `~/Library/Safari` (needs Full Disk Access, never prompts): `lstat` ok; `access`, `open`, `opendir` and
creating a file `EPERM`; a missing name `ENOENT`.

Not tried: a refusal for `~/Desktop` and `~/Downloads`; taking a grant away in System Settings while the process
runs; opening an existing file in a refused folder; a bare binary outside an `.app`; whether a grant survives an update
signed differently.

## Probe rule (AC-3)

`open(root, O_RDONLY | O_DIRECTORY | O_NOFOLLOW)` and `close`, per pair, every 5 s, on a blocking worker thread with at
most one outstanding per pair. `EPERM` means refused. Worst case 5 s to report a refusal or a grant, inside the 10 s of
AC-67; the configured default was 10 s, which could miss it.

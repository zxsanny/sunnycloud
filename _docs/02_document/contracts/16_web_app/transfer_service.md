# Contract: transfer_service — the page-facing `TransferService` facade, the Worker protocol and the resume record

**Component**: 16_web_app
**Producer task**: E-26/c09 — `_docs/02_tasks/todo/B12-10_transfer_service_small_path.md` (facade, `enqueueUpload`, `cancelUpload`, `progress`); contributors E-26/c10 `B12-11_worker_large_upload.md` (Worker protocol, large path), E-26/c11 `B12-12_resume_edit_detection.md` (`resumeUpload`, resume record), E-26/c12 `B12-13_download_strategies.md` (`download`); keys assigned at Step 4
**Consumer tasks**: E-26/c08 (file browser row actions), E-26/c13 (public share page download), E-26/c17 (open action download offer), E-26/c19b (50 GiB runs), E-26/n01 (vault page, v1.2, needs the minor version below), pipeline `AZ-3671_pipeline_web_transfer`; resolved at Step 4
**Version**: 1.7.0
**Status**: draft
**Last Updated**: 2026-12-27

## Purpose

Pages hand files to one facade and read one progress store; they never talk to the Worker, the WASM module or the upload routes directly. Four tasks build the facade in parts, so its shape is fixed here, not in any one task spec.

Sources: `components/16_web_app/description.md` §2 (TransferService, Worker protocol), §4 (resume record), §5 (upload engine, downloads), §10; `epics/E-26_web_app.md` Interface Specification; `contracts/13_sync_core/sync_core_proto.md` (effective lanes, block size); `ui_mockups/web-files.html` (transfers panel).

## Shape

### Facade (TypeScript, behavioural)

```ts
type UploadJobId = string;                       // opaque, unique per tab
type NodeId = string;

interface UploadSource { file: File; relativePath?: string }   // relativePath for folder uploads

type UploadError =
  | 'InvalidName' | 'QuotaExceeded' | 'SizeTooLarge' | 'SessionCapReached'
  | 'FreeSpaceFloor' | 'ParentNotFound' | 'AccountNotActive' | 'NoAccess' | 'TooManyFiles'
  | 'StagedCapReached' | 'FileUnreadable' | 'FileChanged' | 'UploadSessionGone' | 'Network'
  | 'Failed';   // Failed: any other refusal, including a folder of a selection that cannot be created (1.1.0)
// NoAccess: a whole request was refused with 403 or 404; the share has ended or the person may only view now (1.3.0).
// A refusal carries the code and the text the page shows: { ok: false, error: { code: UploadError; text: string } }.
type ResumeError = 'FileUnreadable' | 'UploadSessionGone';
type DownloadFailure = 'HashMismatch' | 'Forbidden' | 'NotFound' | 'Network' | 'SaveFailed' | 'Cancelled'
  | 'HoldersOffline'                               // its bytes lie on family computers that are off
  | 'TooLarge' | 'NothingSaved';                   // only of a zip (1.5.0)
// SaveFailed: the chosen place could not be written, or the browser has no capabilities set up. Cancelled: the person
// closed the save dialog or pressed Cancel; the row is `cancelled`, not `failed`.

type ResumeOutcome =
  | { kind: 'Resumed'; resentBytes: number }
  | { kind: 'Restarted'; reason: 'ChangedSinceLastTime' };

type UnverifiedReason =
  | 'OverBrowserVerifyLimit'      // Firefox/Safari, file above web.hash_verify_max_ff_safari
  | 'NoVerifiedPathInBrowser'     // no mechanism recorded as passing for this engine (Safari until the Mac run)
  | 'NotEnoughBrowserStorage'     // the private copy of the OPFS pull does not fit the browser's free space
  | 'NoServerHash';               // public link: the link answer carries no file hash (server gap)

type DownloadTarget =
  | { nodeId: NodeId; revisionId?: string }
  | { shareToken: string };

type DownloadOutcome =
  | { kind: 'VerifiedSaved' }
  | { kind: 'SavedPartly' }                        // a zip without the items in `JobProgress.leftOut` (1.5.0)
  | { kind: 'SavedUnverified'; reason: UnverifiedReason; serverHash: string | null }
  | { kind: 'Failed'; reason: DownloadFailure };

interface JobProgress {
  id: UploadJobId;
  direction: 'upload' | 'download';
  name: string;
  parentId: NodeId;
  shareId?: string | null;                       // uploads: the share of the target folder (1.3.0)
  size: number;                                  // bytes of the file (of the selection's files for a selection row)
  state: 'queued' | 'running' | 'committing' | 'done' | 'failed' | 'stopped' | 'cancelled';
  phase: 'preparing' | 'sending' | null;         // `preparing`: the hash pass of a large file
  bytesDone: number;
  lanes: number;                                 // block lanes in use; 0 for the small path
  error?: UploadError;                           // with `errorText`, the text the panel shows
  errorText?: string;
  note?: string;                                 // something to know about a running job (a restart after a change)
  outcome?: DownloadOutcome;
  files?: { done: number; total: number };      // a multi-file selection's row, or a zip: files settled of all
  leftOut?: { path: string; reason: LeftOutReason }[];   // what is not in the zip (1.5.0)
}

interface TransferService {
  // `sources`: an array or the `FileList` itself (read lazily, at most `web.max_inflight_files` in flight);
  // `emptyFolders`: relative paths of dropped empty folders to create. A multi-file selection is one job (one row):
  // the returned id is the selection's, and `cancelUpload` of it cancels the whole selection. One id per selection:
  // up to 1.0.2 the result held one id per file; a single plain file is still its own job, with its own id.
  enqueueUpload(
    sources: ArrayLike<File | UploadSource>,
    targetFolder: NodeId,
    emptyFolders?: string[],
    shareId?: string | null,                         // the share that gives access to `targetFolder` (1.3.0)
    made?: { baseRevision?: string; released(): void },   // files the browser made: no resume record; `released` once no row reads them any more (1.7.0)
  ): Promise<{ ok: true; value: UploadJobId[] } | { ok: false; error: { code: UploadError; text: string } }>;
  resumeUpload(file: File, job: UploadJobId): Promise<Result<ResumeOutcome, ResumeError>>;
  resumeSame(files: File[]): { changed: string[]; unknown: string[] };   // files picked for all stopped uploads (1.3.0)
  cancelUpload(job: UploadJobId): Promise<void>;
  archives: Archives;                              // opens and makes zips (1.7.0, below)
  saveMade(file: File, drop: () => void): void;     // one file out of a zip, to the computer; `drop` ten minutes later (1.7.0)
  download(target: DownloadTarget): Promise<DownloadOutcome>;
  downloadItems(items: NodeView[], shareId: string | null): Promise<DownloadOutcome>;   // one file, or one zip (1.5.0)
  cancelDownload(job: string): void;                // a running download; nothing of it is kept (1.5.0)
  saveFile(content: Blob, target: SaveTarget): Promise<SaveResult>;   // an edited file written back (1.2.0)
  uploadSealed(file: SealedUpload): Promise<SealedUploadStarted>;     // an encrypted file of the vault (1.3.0)
  jobs: JobProgress[];                               // Svelte 5 `$state`, read reactively by the panel (was a store up to 1.0.2)
}
```

```ts
interface SaveTarget { shareId: string | null; parentId: NodeId; name: string; baseRevision?: string }   // without it: a new file (1.5.0)
type SaveResult =
  | { ok: true; value: { nodeId: NodeId; revisionId: string; conflictCopy: boolean } }
  | { ok: false; error: { code: UploadError; text: string } };
```

`uploadSealed` sends what the vault page encrypted (`{content, name, clientMeta, parentId}`) like any other file, small or large: `name` is the sealed name, `clientMeta` the wrapped key, in the same commit; no modified time is sent. It answers `{ok: true, id, ended}` or a refusal; `ended` resolves to `done`, `cancelled` or the `UploadError`. Its row in `jobs` is named "Encrypted file for the vault" and goes when the upload ends. It leaves no resume record, because encrypting the same file again gives other bytes.

`saveFile` takes the small path of an upload: a staged upload, then a batch of one with `baseRevision`, with the same commit ID on every retry. It has no row in `jobs`: the caller waits for the answer. Content above `ServerLimits.smallFileMax` is refused with `SizeTooLarge` and nothing is sent. `conflictCopy` means the file had changed since `baseRevision`, and one of the two contents now has a conflict-copy name (AC-83).

Uploads into a shared folder (1.3.0): with a `shareId` every request of the job, from the first to the abort, goes to the same path below `/api/v1/received-shares/{share_id}`. The id travels in each Worker message that sends something (`stage`, `batch`, `upload`, `resume`) and in the resume record, so an upload goes on in the share after the tab was closed; a record without the field is one of the person's own tree. A batch commits to one tree: files of different shares never go into the same batch. `QuotaExceeded` means the storage of the folder's owner and says so. A file that was shared on its own is saved with its own node id as `parentId`, because the person does not see its folder.

`state: 'stopped'` is a large upload that ended with the tab or a suspended page and has a resume record. The state names are proposed here and confirmed by E-26/c09.

### Download strategies and labels (AZ-3942)

`download(target)` never rejects: it resolves with the outcome and leaves a `direction: 'download'` row in `progress` that carries the label. It first reads the metadata (`GET /nodes/{id}`, `GET /revisions/{id}` for a named revision, `GET /public-shares/{token}`): a folder, a tombstone or a 404 is `Failed{NotFound}`, a 403 or 401 is `Failed{Forbidden}`. The server's file hash is the `content_hash` of that answer.

| Browser capability | Strategy | Outcome |
|--------------------|----------|---------|
| Save dialog (`showSaveFilePicker`, Chromium), any size | the Worker reads ranged pulls of four 2 MiB blocks (`Range: bytes=a-b`), hashes each block with `sync-core-wasm`, writes it into the chosen file; the file is closed only when the roll-up equals the server hash | `VerifiedSaved`; on a mismatch the write is aborted, the file removed where the browser allows, `Failed{HashMismatch}` |
| No dialog, OPFS, and the engine where the OPFS pull was recorded as passing (Firefox, spike AZ-3931 candidate A2), size at most `web.hash_verify_max_ff_safari` (2 GiB build constant, `TransferDeps.hashVerifyMax` in tests) | same pull into a private OPFS file with the Worker's synchronous handle; after the roll-up matched the page hands the file to the browser's download manager (`blob:` link). Private files older than one hour are removed at the next such download | `VerifiedSaved`; mismatch: the OPFS file is deleted and nothing is handed over |
| Anything else (Firefox above the limit, Safari at any size until its Mac run is recorded, not enough OPFS room, a public link) | the browser's own download of the API URL (a plain link) | `SavedUnverified{reason, serverHash}`; the row says "Saved by the browser without a check (...)" and, when `serverHash` is set, "Compare its hash:" with the hash and a copy action |

Rules: no whole-file `Blob` or buffer on any path (one 2 MiB block at a time); a status or `Content-Length` is never verification; a body that ends early, a status other than 206 for a range (200 only when the range is the whole file) and a failed write end as `Network` or `SaveFailed`, never as a good file; `VerifiedSaved` is returned only after the roll-up of the block hashes equals the server's hash. `Cancelled` and `SaveFailed` apply to the dialog strategy. A page that is hidden or put away ends a running download as `Failed{Network}`. A public link has no server hash, so it is always `SavedUnverified{NoServerHash, null}`. The displayed and copied hash is the 64 hex digits of `content_hash`, without a prefix.

### Folders and several items (1.5.0, AZ-4762)

`downloadItems` takes items of one folder. One file is `download`. A folder, or more than one item, is one zip without compression, named after the folder or `sunnycloud YYYY-MM-DD.zip`. The save dialog opens before any request. The Worker reads the folders to their end, then each file by its listed revision through the same verified read, and writes it into the zip as it arrives; the checksum goes into the entry's header afterwards.

- A file that fails its check, is gone, is refused or lies on computers that are off is taken out of the zip again and named in `leftOut` (`HoldersOffline`, `HashMismatch`, `Forbidden`, `NotFound`); so are a vault (`Vault`) and a path too long for the format (`PathTooLong`). The outcome is then `SavedPartly`, never `VerifiedSaved`. When no file is left, no zip is kept: `NothingSaved`.
- A request that found no server is made again after 1, 4 and 10 s; then the whole zip ends as `Network` and is discarded.
- Without a save dialog the zip goes to a private browser file (Firefox) or to memory, and more than `web.hash_verify_max_ff_safari` is refused as `TooLarge` before any file is read.

### A visitor's link (1.6.0, AZ-4789)

`openLinkTransfer(token, {onended, onlocked})` gives a `LinkTransfer`: the same queue and Worker engine with the link in the place of the person's own files (`linkApi`), so there is no second engine. Differences:

- The page sends the Worker `{type: 'link', token}` before the first upload; the token is in no other message, in no row and in no storage.
- `sendFiles(files)`: one row per file, no folders. A file that matches a stopped upload continues it.
- Resume records belong to `link:<SHA-256 of the token>`. Without WebCrypto (no HTTPS) nothing is resumed.
- An upload that meets a lost connection, a taken place (`session_cap_exceeded`, `staged_cap_reached`, 429) or a server fault (5xx but 507) goes back to `queued` with a `note` and is tried again after 2 s, doubled up to a minute, or after `Retry-After`. A large one goes on from its record. A small-file batch keeps its commit id through all of these and through a `password_required`, so a lost answer saves nothing twice. The hashes of a file whose start was refused are kept for its next try.
- `upload_session_gone` starts the upload once more with the same key: the server answers `received` when it was the answer that got lost.
- The first `not_found` ends everything: the Worker stops, the link's records are removed, `onended` runs once.
- `password_required` runs `onlocked`; the uploads wait until `unlocked()`.

### Routing rule

A file of at most `ServerLimits.smallFileMax` bytes (2 MiB) takes the small path: `PUT /api/v1/staged-uploads/{client_key}`, then `POST /api/v1/commits:batch` (at most `batchMaxEntries` entries, one random UUIDv7 commit ID per batch, kept in memory and reused on every retry). A larger file goes to the module Worker. `uploadsEnabled: false` refuses every upload.

Selections (1.1.0): a folder upload creates each folder once with `POST /api/v1/nodes`, parents before children and before any file of it; a name already held by a folder with the same server name key (NFC and case fold, `src/shared/names/src/key.rs`) is reused, a file holding it refuses that folder and the selection. A refusal about one file (`InvalidName`, `SizeTooLarge`, `ParentNotFound`) puts that file on a row of its own with Retry; a refusal about the account (`QuotaExceeded`, `AccountNotActive`, `FreeSpaceFloor`, `SessionCapReached`) or the access (`NoAccess`) ends the whole selection with that error on its row and no further file is sent. A selection ends `failed` when any of its files was not uploaded.

### Worker protocol (page to module Worker, structured clone; the page keeps a file's handle, never its bytes, until its upload has ended)

| Direction | Message | Fields |
|-----------|---------|--------|
| page → Worker | `start` | `file`, `parent`, `name`, `baseRevision?` |
| page → Worker | `resume` | `file`, `session` (from the resume record) |
| page → Worker | `cancel` | job id |
| Worker → page | `progress` | job id, `bytesDone`, `lanes` |
| Worker → page | `done` | job id, `revision` |
| Worker → page | `failed` | job id, typed error |
| page → Worker | `download` | job id, content route (`node` or `revision` id), `size`, server `hash`, sink (`picker` handle or `opfs` file name) |
| page → Worker | `zip` | job id, `shareId`, items (id, kind, name, size, hash, revision, modified, vault), sink (also `memory`), `maxBytes` |
| Worker → page | `zipProgress` | job id, `bytesDone`, `size`, `files` |
| Worker → page | `downloadProgress` / `downloadDone` (`file` for an OPFS sink) / `downloadFailed` | job id, bytes done / the finished file / `DownloadFailure` |

| page → Worker | `zipList` | job id, the zip (`source`, `size`, `hash`) |
| page → Worker | `unzip` | job id, the zip, entries (their places in the list), `password`, sink, `maxBytes` |
| page → Worker | `pack` | job id, `shareId`, items (as in `zip`), `password`, `into` (a zip and a sink for its copy, or null), sink, `maxBytes` |
| Worker → page | `zipListed` / `unzipped` / `packed` | job id, the entries / one file with where each unpacked file lies in it, and the folders / the zip |
| Worker → page | `archiveProgress` / `archiveFailed` | job id, bytes done and size / `ArchiveFailure`, `path?` |

### Zips (1.7.0, AZ-4933, AZ-4934)

`Archives` has `list`, `unzip` and `pack`. Each takes an `AbortSignal` and answers `{ ok: true, value }` or `{ ok: false, reason: ArchiveFailure, path? }`; none makes a row in the transfers panel. What they make is one private browser file (OPFS, name `zip-…`; in memory, at most 2 GiB, where the browser has none) and is uploaded with `enqueueUpload(…, made)`. `drop()` of the answer removes it. A file whose tab was closed is removed at the first visit after a day.

- Listing and extracting read only the parts of the zip that they need, from one revision. Those parts are not checked against the server's hash, which is of the whole file; each unpacked file is checked with the checksum in the zip.
- Names are made safe and unique before the page sees them. One bad file ends the whole `unzip`: no file of it reaches the page.
- `pack` reads every item, and the zip that is added to, as a verified download. One that cannot be read ends it. It writes AES-256 (AE-2) or no encryption.
- The password goes from the dialog to the Worker and nowhere else.

### Resume record (IndexedDB, per signed-in account)

| Field | Type | Note |
|-------|------|------|
| `fileName` | string | match key |
| `size` | number | match key |
| `lastModified` | number | match key |
| `sessionId` | string | upload session id |
| `clientKey` | string | random UUIDv7 created with the session, reused on every resume |
| `blocklist` | block hashes | avoids re-hashing on resume; the server re-verifies every block |
| `parentId` | string | the folder the file goes to; the session read (`GET /uploads/{id}`) returns only the received-block list and expiry, so the commit's parent must come from here (added by AZ-3941) |
| `shareId` | string or null | the share that gives access to that folder; missing in records from before 1.3.0, which are read as null |

Stored per account: the key is `(accountId, clientKey)`, and a listing reads one account's records only. Written when the session is created; removed on commit, on cancel and when the server reports the session gone. Never holds a token, password or cookie. If IndexedDB is unavailable, uploads still complete, no record is kept and one notice says resume is not offered.

`resumeSame(files)` takes files that were picked for all stopped uploads at once (owner, 2026-12-17). It continues an upload only with its own file: name, size and modified time are the record's. Any other file is not sent, because two files can have one name and the other upload may go to a folder that other people see. The answer names those files: `changed` have the name of a stopped upload, `unknown` have not.

`resumeUpload(file, job)` is for a file picked on the row of one upload. It applies to a job in state `stopped`: a file with the record's `fileName`, `size` and `lastModified` continues the session (the Worker `resume` message: read the session, send only missing blocks, no hash pass); any difference ends the old session (`DELETE /uploads/{id}`), drops the record and uploads the file from the start (`Restarted{ChangedSinceLastTime}`). `Resumed.resentBytes` is an upper bound for what the stopped run may have sent: the missing blocks before the last block the server holds, plus the first `lanes` missing blocks after it. A browser `File` is a snapshot: before commit the Worker re-reads `size` and `lastModified` and reads one byte; a change, or a refused read (the browser's answer to a file edited on disk), stops the job as `stopped` with the record kept, and selecting the file again restarts it. A page that is hidden or put away (`pagehide`) stops its large uploads the same way.

## Invariants

- Pages import only `TransferService` and the `ApiClient` facade; neither the Worker nor the WASM module is imported by a page.
- Hashing never runs on the main thread.
- At most `min(4, maxLanes)` block PUTs are in flight per upload; each request carries exactly one block; no streaming request bodies.
- At most `web.max_inflight_files` (200) `File` objects are queued in flight.
- A download whose hash does not match never ends as `VerifiedSaved`.
- Block hashes, roll-up, commit IDs and the resume diff come only from `sync-core-wasm`; there is no JavaScript implementation of these rules.

## Non-Goals

- Not covered: encryption. The vault page (v1.2, AZ-3954) encrypts a file itself and gives the ciphertext to `uploadSealed`; it decrypts what the parts of the verified download (`lib/transfer/parts`) bring to its own Worker.
- Not covered: change-feed sync (the browser does not sync), thumbnail states (pushed `ThumbState` frames over the realtime channel, E-26/c15, AZ-3945).

## Versioning Rules

- **Breaking**: a method, field or union member removed or renamed; a routing threshold no longer read from `ServerLimits`.
- **Non-breaking**: a new method or optional argument, a new `JobProgress` field, a new error member pages already show as a generic message.

## Test Cases

| Case | Input | Expected | Notes |
|------|-------|----------|-------|
| boundary | files of 2 MiB − 1, 2 MiB, 2 MiB + 1 | first two staged and batch-committed; third through the Worker | IT-16-3 |
| retried-batch | network cut after the batch request | retry carries the same commit ID; no duplicate files | IT-16-3, FT-N-38 |
| lanes | 5 GiB upload, `max_lanes` 4 | at most 4 concurrent block PUTs, one block each | IT-16-4 |
| resume | tab closed at 50 %, same file re-selected | `Resumed{resentBytes <= 10 MiB}` | IT-16-5 |
| changed | re-selected file with another `lastModified` | `Restarted{ChangedSinceLastTime}` | IT-16-5 |
| corrupt | one corrupt block on the server copy | `Failed{HashMismatch}`, never `VerifiedSaved` | IT-16-8 |
| no-file-on-page | after an upload is done or cancelled | the page holds no `File` of the job; a failed job keeps its handle, because Retry sends the file again | 16 §2; `src/web/tests/ui/transfer.ui.spec.ts` |

## Change Log

| Version | Date | Change | Author |
|---------|------|--------|--------|
| 1.0.0 | 2026-11-04 | Initial contract | decompose Step 2 (B12) |
| 1.0.1 | 2026-11-21 | Resume record gains `parentId`; per-account keying, `resentBytes` meaning, edit-before-commit and `pagehide` behaviour written down | AZ-3941 |
| 1.0.2 | 2026-11-21 | `download` as built: strategy table, `UnverifiedReason`, `serverHash: string \| null`, `DownloadFailure` gains `SaveFailed` and `Cancelled`, Worker `download` messages | AZ-3942 |
| 1.1.0 | 2026-11-30 | Folder upload and selections: `enqueueUpload` takes `ArrayLike<File \| UploadSource>` and optional `emptyFolders`; a multi-file selection is one job with `JobProgress.files`; folders are created with `POST /nodes` before their files, an existing folder of that name (server name key) is reused and a file of that name refuses the folder; `enqueueUpload` returns one id per selection; an account-wide refusal ends the selection | AZ-3939 |
| 1.1.1 | 2026-11-30 | Shape as built (docs only): `UploadError` lists every code the service returns; refusals carry `{code, text}`; `JobProgress` names (`size`, `phase`, `parentId`, `errorText`, `note`); progress is the reactive `jobs` array | cumulative review 149-151 |
| 1.2.0 | 2026-12-14 | `saveFile`: an edited text file written back with `base_revision`, outside the transfer panel | AZ-4635 |
| 1.2.1 | 2026-12-15 | The page keeps a file's handle (not its bytes) until the upload is done or cancelled, because Retry needs it; the earlier text said it keeps none after hand-off (owner decision D47). Docs only, no message or type changed | AZ-3940 |
| 1.3.0 | 2026-12-17 | Uploads and saves into a shared folder: optional `shareId` of `enqueueUpload`, `SaveTarget.shareId`, the share in the Worker messages, the resume record and `JobProgress`, one share per batch, `NoAccess`; `resumeSame`: files picked for all stopped uploads continue only their own upload | AZ-4679 |
| 1.4.0 | 2026-12-17 | `uploadSealed`: one encrypted file of the vault, with its sealed name and wrapped key, without a modified time and without a resume record | AZ-3954 |
| 1.5.0 | 2026-12-23 | `downloadItems`: folders and several items as one verified zip (`SavedPartly`, `leftOut`, `TooLarge`, `NothingSaved`, `zip` and `zipProgress` messages, the `memory` sink); `cancelDownload`; `saveFile` without `baseRevision` makes a new file | AZ-4762 |
| 1.6.0 | 2026-12-24 | `LinkTransfer`: a visitor's uploads through a link; the Worker message `link`; errors `LinkFull`, `CannotReceive` | AZ-4789 |
| 1.7.0 | 2026-12-27 | `archives` (`list`, `unzip`, `pack`), `saveMade`, the `made` argument of `enqueueUpload`, `baseRevision` of large uploads, the zip messages | AZ-4933, AZ-4934 |

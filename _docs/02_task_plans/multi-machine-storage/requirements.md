# Requirements: one main server, data servers and devices (draft)

2026-12-03. Not yet a spec. "Proposed" rows wait for the owner.

## The owner's words (verbatim)

"1. Admin chooses where to keep full copies of everything. Dataservers. This should be rig and zxstation. Photos, Videos,
Docs, Passwords - everything keeps on rig and zxstation, duplicated. As for mac, only docs and passwords are keeping
there, while photos and videos uploaded as well
2. Also Admin can choose from where to upload data. That flow suits for photos from iphone. I want to view them on
iphone, but don't store (except for some cache + tile previews)

So, we need to sync but only selected folders on selected machines.
The Main server could be 1, on rig, f.e.

Is One server scenario covers these needs?

Also, here are a lot of requirements for synchronisation, photo and video view and preview and caching on end devices,
like iphones, macs and windows."

## Answer

One main server covers these needs. The main server (rig) keeps the order of changes, sign-in and the index; the admin
gives every machine its role.

## Who keeps what

| Content | rig (main server and data server) | zxstation (data server) | Mac | iPhone |
|---|---|---|---|---|
| Documents | keeps all | keeps all | keeps | views (proposed: cache) |
| Passwords (end-to-end encrypted) | keeps all | keeps all | keeps | keeps |
| Photos, videos | keeps all | keeps all | uploads, does not keep | uploads, views; cache and tiles only |
| Other files | keeps all | keeps all | not stated (proposed: only if chosen) | views on demand (proposed) |
| Windows | | | not stated (proposed: same choices as the Mac) | |

Since D2: with two data servers that each keep everything, nothing is single-copy and the two disks do not add up; space
is that of the smaller one. "Pool that adds space" (D1) then applies only when a data server keeps a subset, or when
more data servers exist.

## Requirements

| id | requirement | state |
|---|---|---|
| P1 | The admin marks machines as data servers; each keeps a verified full copy of everything | owner |
| P2 | The admin chooses, per machine, which folders it keeps and which it only uploads from | owner |
| P3 | A machine shows per folder whether the required copies exist ("1 of 2", "2 of 2") | proposed |
| P4 | Originals leave a source device (iPhone, Mac) automatically, with no "free up space" step | owner ("Automatically", 2026-12-03) |
| P4a | An original is removed only after every data server holds a verified copy; while one is off, originals stay | proposed |
| P4b | Removing an original from a device is never taken as deleting the file in sunnycloud | proposed |
| P4c | An original is removed only when a database copy that lists it exists off the main server (need N6) | proposed |
| P4d | Automatic removal is off until sunnycloud is proven; then it replaces iCloud Photos | owner ("Replace once proven", 2026-12-03) |
| P4e | Proven means: zxstation holds verified copies of everything, a database copy exists off rig, a restore of the whole site from those two has been tested, and the admin switches removal on | proposed |
| P5 | Phones show a grid of tiles for the whole library without storing originals | owner |
| P6 | Tiles stay viewable with no connection; larger previews use a cache with a size limit the user sets | proposed |
| P7 | Opening a photo shows a screen-size preview first; the original is fetched only on zoom, share or download | proposed |
| P8 | A video plays while it downloads, from the 1080p version; adaptive streaming stays out | proposed |
| P9 | Mac and Windows view photos and videos they do not keep, in a gallery inside sunnycloud (app or website) | owner ("Gallery in sunnycloud", 2026-12-03) |
| P10 | Documents and passwords open on the Mac with the server unreachable | owner (from R6) |

## Gallery, caching and sync rules (proposed, for the owner to correct)

One gallery, the same on the website, Mac, Windows and iPhone.

| id | rule |
|----|------|
| G1 | A timeline by capture date, grouped by month and day; albums are folders; no face or text search |
| G2 | The grid shows the 320 px tiles; opening a photo shows the 1440 px preview; zoom, share or download fetches the original |
| G3 | A video shows a poster tile and plays the 1080p version while it downloads; the original is a separate download |
| C1 | iPhone: tiles for the whole library are kept and updated as photos arrive (roughly 1 to 1.5 GB per 50,000 photos, estimated, not measured) |
| C2 | Previews and opened originals share a cache with a size limit the user sets (default 2 GB), oldest dropped first |
| C3 | "Keep on this device" pins an album or a photo outside that limit |
| C4 | With no connection, tiles and cached or pinned items open; others say they need a connection |
| C5 | Signing out or revoking the device removes its cache |
| S1 | Per machine and folder the admin sets one of: keeps (two-way), uploads only (original removed after P4a-P4c), views |
| S2 | New photos on the iPhone upload as iOS allows in the background and fully when the app is open (AC-9) |
| S3 | Deleting in the gallery deletes the item for everyone; removing an original after upload (P4) never does |

## Encryption

Owner, 2026-12-03: "the storage in sunnycloud should be encrypted I think".

Today (ADR-006, AC-43): every stored file, thumbnail and transcode is encrypted by the server with its own key, wrapped
by a master key; a stolen disk or copy without that key reads nothing. A running or compromised server can read them.
The database (names, folder tree, accounts) is not encrypted by sunnycloud. The end-to-end vault, which the server
cannot read, is opt-in and planned for v1.2 (ADR-007): no server tiles, no link sharing, 100 MiB per file.

| id | rule | state |
|----|------|-------|
| E1 | Everything sunnycloud stores on a data server is encrypted | owner; true for files today |
| E2 | zxstation holds the master key and a readable database, so that it can take over | owner ("Able to take over", 2026-12-03); accepted risk, `revisit-security` |
| E3 | A database copy travels encrypted; on zxstation it is readable by the data server only | proposed |
| E4 | Files a computer keeps are ordinary files, protected by the system's disk encryption (FileVault, BitLocker, LUKS); the iPhone cache by iOS data protection | proposed |
| E5 | Passwords are encrypted end to end (a KeePass file now, the vault later) | owner |
| E6 | Because they are encrypted end to end, passwords may be kept on every machine, the iPhone included | owner ("so that's why we can store passwords anywhere, not only ipjone", 2026-12-03) |

A stolen copy of an end-to-end encrypted password store can still be guessed offline, so its strength is the strength of
its passphrase (the vault design already demands a strong one).

## What the iPhone allows (checked 2026-12-03, not tried on a device)

- Deleting photos from the library goes through a system confirmation; no documented way to suppress it
  ([Apple PhotoKit](https://developer.apple.com/documentation/photos/phassetchangerequest)). So on iPhone "automatic" means
  the app prepares the batch by itself and the user confirms it.
- Deleted photos stay in "Recently Deleted" for 30 days; with iCloud Photos on, the deletion also removes them from every
  device on the same Apple Account ([Apple Support](https://support.apple.com/en-us/104967)).
- Not verified: when the device storage is actually freed.

Owner, 2026-12-03: "yes, I do have icloud on iphone". Taken as iCloud Photos being on (to confirm). Then P4 removes a
photo from iCloud and the other Apple devices as well, so sunnycloud replaces iCloud Photos for what it has taken over.
With "Optimise iPhone Storage" on, an original may first have to be downloaded from iCloud before it can be uploaded
(the iOS design has that download as an opt-in, `components/18_ios_app/description.md` §1).

## What exists today against these

| Need | In the repository now | Missing |
|---|---|---|
| Main server, accounts, web upload | live on rig | |
| Tiles and screen previews | server makes `thumb` 320 px and `preview` 1440 px WebP (`components/08_media_jobs/description.md:54,147`); transcode exists in design, the MVP shows static previews only | video playback in the live product |
| Chosen folders per computer | designed as daemon sync pairs with include and exclude rules (`components/14_desktop_daemon/description.md:29,15`) | the daemon does not run yet; pairs are chosen on the device, not by the admin |
| Upload without keeping | | no upload-only mode; no "free up space" |
| Viewing on iPhone | iOS design backs up only; "file browsing" is out (`components/18_ios_app/description.md` §1 Scope); the app is not built and needs a Mac session | gallery, cache, free up space |
| Viewing on Android | file browsing out of v1.0 by owner decision (`components/17_android_app/description.md` §1) | same |
| Mac and Windows apps | macOS daemon is v1.1; Windows needs need N5 | all of it |
| Viewing without storing on computers | the web app is a file browser with thumbnails; files-on-demand placeholders stay out of scope (`14` §1) | the gallery |
| Video playback | transcoding is built (AZ-3860 to AZ-3866 are done); the MVP shows still previews only (`mvp_roadmap.md`) | not verified whether rig runs it; the player |
| Second data server | nothing | all of it, plus a disk on zxstation (R4) |
| Passwords | the vault is v1.2, opt-in, files up to 100 MiB (AC-13, AC-14) | a password store, or a KeePass file that an iPhone password app can open (the iOS design exposes no files) |

## Trash

Owner, 2026-12-03: "Yes, 30-day trash". Reverses "users get no trash" (`restrictions.md:17`) and touches ADR-005; the
documents and a new ADR change with the spec.

| id | rule | state |
|----|------|-------|
| T1 | A deleted file or photo stays 30 days in a trash from which its owner restores it | owner |
| T2 | Items in the trash count against the space limit; the user can empty it earlier | proposed |
| T3 | Deleting an account still removes everything at once, the trash included | proposed |
| T4 | Data servers keep trashed items as long as the main server does | proposed |

## Build order (proposed)

| step | what | needs |
|------|------|-------|
| 1 | zxstation as second data server: verified encrypted copy of everything, automatic database copy, tested restore | a disk on zxstation (need N7) |
| 2 | The 30-day trash | |
| 3 | Gallery on the website: timeline, tiles, previews, video playback (Mac and Windows can use it at once) | |
| 4 | Mac app: keeps documents and passwords, uploads photos and videos | the owner's Mac |
| 5 | iPhone app: gallery, cache, upload | a session on the Mac |
| 6 | Automatic removal switched on after P4e | |
| 7 | Windows app, installers with the disk and size questions | need N5 |

## Open (owner)

1. Encryption level (today's design stands unless the owner says otherwise): is server-side encryption (today) plus end-to-end passwords enough, or must the server be unable to
   read any file? The second means devices make every tile and video version, and web sharing changes: a large redesign.
2. Later: readable or encrypted copies on zxstation; which disk there; whether a manual switch to zxstation is enough
   when rig is down.

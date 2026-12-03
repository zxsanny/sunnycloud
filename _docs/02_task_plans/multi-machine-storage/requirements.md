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
| Passwords | keeps all | keeps all | keeps | not stated |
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
| P5 | Phones show a grid of tiles for the whole library without storing originals | owner |
| P6 | Tiles stay viewable with no connection; larger previews use a cache with a size limit the user sets | proposed |
| P7 | Opening a photo shows a screen-size preview first; the original is fetched only on zoom, share or download | proposed |
| P8 | A video plays while it downloads, from the 1080p version; adaptive streaming stays out | proposed |
| P9 | Mac and Windows view photos and videos they do not keep | owner (how: open) |
| P10 | Documents and passwords open on the Mac with the server unreachable | owner (from R6) |

## What the iPhone allows (checked 2026-12-03, not tried on a device)

- Deleting photos from the library goes through a system confirmation; no documented way to suppress it
  ([Apple PhotoKit](https://developer.apple.com/documentation/photos/phassetchangerequest)). So on iPhone "automatic" means
  the app prepares the batch by itself and the user confirms it.
- Deleted photos stay in "Recently Deleted" for 30 days; with iCloud Photos on, the deletion also removes them from every
  device on the same Apple Account ([Apple Support](https://support.apple.com/en-us/104967)).
- Not verified: when the device storage is actually freed.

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
| Viewing without storing on computers | the web app is a file browser with thumbnails; files-on-demand placeholders are out of product scope (`14` §1) | photo gallery view; on-demand files if wanted |
| Second data server | nothing | all of it, plus a disk on zxstation (R4) |
| Passwords | the vault is v1.2, opt-in, files up to 100 MiB (AC-13, AC-14) | a password store, or a KeePass file with an iPhone app |

## Open (owner)

1. Viewing on Mac and Windows: in the sunnycloud app or website, or as files in Finder and Explorer that download when
   opened (new scope, much more work)?
2. Are passwords needed on the iPhone too?
3. Is iCloud Photos in use? If so, removal on the iPhone also removes the photos from the other Apple devices.
4. Later: readable or encrypted copies on zxstation; which disk there; whether a manual switch to zxstation is enough
   when rig is down.

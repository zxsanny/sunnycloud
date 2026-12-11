# Design decisions: reinstalled app and edited photos (AZ-3998)

## Applied

### D33: how a reinstalled app recognises what it already backed up

**Safe to accept unread because**: reversible (no app is released, the table can be refilled), the worst error is one upload too many, standard mechanism, no critical resource, works by itself.
**Came up in**: the design of AZ-3998. The spec links a local photo to a server file by the photo's id in the phone's database, read from `client_meta`.
**Decision**: a photo is linked when its **content hash** equals the hash of a file in this device's camera folder; the id is not used.

**Evidence**: the listing has no `client_meta` (`src/sync-core-proto/src/tree.rs`, `ListingItem`) but has name, node, revision and content hash. Photo ids are given anew when the phone rebuilds its photo database, and a photo can be edited while the app is gone: by the id alone another or an edited photo would count as backed up and never be sent.

| | A: by the content hash | B: by the photo id from `client_meta` |
|---|---|---|
| Reversible | yes | yes |
| If it is wrong | one file is sent again | a photo is silently not backed up |
| Standard | the check `NothingToSend` already makes | own rule |
| Critical resource | none; every photo is read once after a reinstall | none |
| Automation | by itself | by itself, plus a fallback path and a rule when to take it |

**How**: the first run of an install lists the folder into the table `server_file` before it stores any asset and then sets the cursor key `server_listed`; a listing that was cut off starts anew. A photo whose hash is in the table takes over the file's name, node and revision and sends nothing; of several files the one with the photo's name is taken first. In a later run the file may have been deleted since, so `lookup_revisions` is asked first. Names in the table count as taken.
**Left out**: `rebuild_checkpoint`, `RebuildReport` and the batched lookup of 1,000 hashes (AC-2 of the spec): the listing has the hashes already, so there is no second path.
**Known limit**: two phones with the same device label share one camera folder and so link each other's identical files.
**Outcome**: A, applied 2026-12-11

### D34: the name of an edited photo, and its link to the original

**Safe to accept unread because**: reversible (no app is released), both files stay whatever the name is, the naming is the one users know from photo apps, no critical resource, works by itself.
**Came up in**: the open row of the AZ-3998 spec ("the name of an edited file that shares display name and asset id with its original").
**Decision**: the edit of `IMG_0001.jpg` is the new file `IMG_0001 (edited).jpg`, the next one `IMG_0001 (edited 2).jpg`. Its `client_meta` has `"original": "<revision id>"` of the first version.

| | A: `(edited)` names | B: the same name |
|---|---|---|
| Reversible | yes | yes |
| If it is wrong | a name to change | the server names the file a conflict copy, as if something had gone wrong |
| Standard | common in photo apps | no |
| Critical resource | none | none |
| Automation | by itself | by itself |

**How**: the name is chosen and stored with the new hash, before the upload, and kept on every retry. `asset.original_id` keeps the first revision over all later edits; it replaces the never-written `linked_from`.
**Outcome**: A, applied 2026-12-11

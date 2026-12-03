# Solution draft 01: storage across the user's own devices

2026-12-03. Input: `../problem.md`. Evidence: two independent web research passes that did not see the session's own
preference; nothing was tried hands-on. Their story sizes and several external claims are estimates or vendor figures.

## Recommendation

**One server that everyone joins.** It keeps the order of changes, sign-in and "where is my file". Computers keep full
copies of documents (and secrets); photos and videos stay on one or two machines with large disks; other machines lend
disk and only dial out; phones upload, view and pin. sunnycloud's own sync protocol stays; no BitTorrent.

It is the best fit for this owner and for households where one person runs a server. It is not effortless for people who
run nothing: for them only a hosted service is easier, and that is a different product with a bill and a responsibility.

## Existing products (none meets all of R1, R5-R8, per this search; the search was not exhaustive)

| Product | Closest at | Misses |
|---|---|---|
| [Syncthing](https://docs.syncthing.net/intro/getting-started.html) | free peer sync | rules set by hand per device; [no official iOS app](https://docs.syncthing.net/users/faq.html); [encrypted peers still beta](https://docs.syncthing.net/users/untrusted.html) |
| [Resilio Sync](https://help.resilio.com/hc/en-us/articles/32109883606035-FAQ-Resilio-Sync-3-0-0) | peer sync with placeholders | closed; no pool-wide copy guarantee; no secrets; [bought by an enterprise firm in 2026](https://www.nasuni.com/nasuni-acquires-resilio/) |
| [git-annex](https://git-annex.branchable.com/walkthrough/backups/) | the strongest placement rules | hard to use; [no iOS listed](https://git-annex.branchable.com/install/) |
| [Mylio Photos](https://manual.mylio.com/24.3/en/topic/set-a-device-sync-policy-preset) | the easiest placement experience | mainly media; [paid](https://support.mylio.com/how-much-does-mylio-photos-cost); [no Linux listed](https://support.mylio.com/what-devices-can-i-use-mylio-photos-on) |
| [Nextcloud](https://docs.nextcloud.com/server/stable/admin_manual/configuration_files/encryption_configuration.html), Seafile, OpenCloud | server with clients | no pool or per-folder copy count; upkeep complaints |
| [Immich](https://github.com/immich-app/immich), [Ente](https://ente.com/help/locker/) | photos; Ente also documents and credentials | not general files with placement rules |
| iCloud, Google Drive, Dropbox | the ease bar | not on the user's own devices |

## Ways to build it

| Way | User effort | When a machine is off | Cost and who pays | What of sunnycloud survives |
|---|---|---|---|---|
| **A. One server; other machines join it** | one person installs a server, others sign in | server off: local files open, no sync; member off: its single-copy files unavailable | the operator: one box or VPS and a domain | most |
| B. Server on a home computer, reached through a relay | install on own PC, set up a relay | that PC off: everything stops | power, and someone pays the relay | most on Linux; Windows and macOS need a server port |
| C. A service we host coordinates; user devices hold the data | easiest: sign in, pair | service off: no pairing or coordination | the project owner runs and pays service and relay | block hashing, daemon, uploader; breaks the self-hosted premise |
| D. Devices only, no server | pair devices, manage keys | any two online devices sync; no always-on copy | near zero, or paid relays | little: replaces server ordering, sessions, share links, web app |
| E. Build nothing: Syncthing, KeePass, Immich | set up several apps | per tool | own hardware | none |

Relays cannot be avoided without a public address: direct connections [fail often enough](https://arxiv.org/abs/2604.12484);
[iroh's free public relays carry no guarantee](https://docs.iroh.computer/iroh-services/relays/public). In A one public
server name is enough and every other machine connects outward.

## How the requirements work in A

| Topic | Proposal |
|---|---|
| Placement | per folder, said as outcomes: "every device" (R6), "2 copies" (R1), "large device only" (R7) |
| Secrets | do not build a password manager first: a KeePass file in an "every device" folder, merged by [KeePassXC](https://keepassxc.org/docs/KeePassXC_UserGuide) on conflict (by hand). Later the vault (v1.2) as a full replica, writable offline, merged per entry; today's vault design does not give R6 |
| Phones | source and viewer, never a required copy. [Android](https://developer.android.com/develop/background-work/background-tasks/uidt) and [iOS](https://developer.apple.com/documentation/photokit/uploading-asset-resources-in-the-background) limit background work. Unverified risk to test early: iOS background upload may not work with self-hosted addresses ([secondhand report](https://lemmy.world/comment/24568252)) |
| Second copies | two copies in one house do not survive fire or theft; one drive fails at about 1.4 % a year ([Backblaze](https://www.backblaze.com/blog/backblaze-drive-stats-for-2025/)) |

## First step and order

1. **Keeper on zxstation** (new, built on the unfinished daemon): pulls marked folders from rig over HTTPS, never pushes,
   keeps replaced and deleted files for a set time, reports what it has verified; plus an automatic database copy and the
   master key already saved. Gives redundancy first; added space comes with step 2. Not verified: that today's daemon
   syncs end to end (`src/desktop/daemon/src/main.rs:1` is an empty `main`).
2. Originals only on large machines, relayed by the server (R7, added space).
3. Installers with the disk and size questions (R3), Linux first, then Windows (need N5) and macOS.
4. Direct transfer between devices on the same network if relaying is too slow. A standby server last.

## Decisions it needs (new ADRs)

Blob locations (one volume assumed: `restrictions.md:13`, ADR-003), install shape (ADR-002, `restrictions.md:23`),
who holds keys on a storage machine and whether keeper copies are readable files or encrypted (ADR-006). ADR-004, 005,
008, 012 and 013 stay. Found on the way: `security_approach.md:9` and `restrictions.md:35` disagree on vault share links.

## Testing strategy

Two-machine tests on the existing stack: a marked folder reaches "2 copies"; the keeper off, lagging, full; a delete on
the server followed by recovery from the keeper; restore of the whole site from the keeper plus database copy.

## Open questions for the owner

1. Is it acceptable that each household needs one person running an always-on server? (Chooses A/B against C.)
2. When the server is off, is it enough that files already on a device open?
3. Keeper copies: ordinary readable files (easy rescue) or encrypted (safe if stolen, useless without the key)?
4. Is a KeePass file enough for secrets for now?

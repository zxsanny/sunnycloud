# Team spaces with one shared pool: what the market does

2026-12-21. Asked by the owner in chat: "research what's the best on the market and come up with solution". Read through
web search summaries of the pages linked, not by reading every page in full; a claim marked (community) comes from a forum.

## Sharing the space

| Product | How the space is shared | Limits inside the pool |
|---|---|---|
| [Google One family](https://support.google.com/googleone/answer/9004015) | Everyone keeps 15 GB of their own, then draws from one shared pool; each sees how much the others use | None found |
| [Dropbox Family](https://help.dropbox.com/plans/dropbox-family-plan) | One 2 TB pool for up to six people; a shared file counts once | None found |
| [iCloud+ family](https://support.apple.com/108783) | One pool, everyone's files stay private; all are told when it runs low | None found |
| [Ente family](https://ente.com/help/photos/features/account/family-plans) | One pool, private space for each person | Its help pages disagree on whether the admin can cap a person |
| [Google Workspace](https://support.google.com/a/answer/12002268) | One pool for the organisation; each licence adds to it | [Optional caps](https://knowledge.workspace.google.com/admin/storage/set-storage-limits-for-shared-drives) per person and per shared drive |
| [Dropbox teams](https://help.dropbox.com/plans/add-licenses-or-space) | One pool for the team; personal and team folders draw from it | Not checked |

**Taken from this**: one pool by default, private files stay private, a cap per person is an option and not the default,
everyone sees who uses what.

## Sharing the files

| Product | Model |
|---|---|
| [Nextcloud Team folders](https://github.com/nextcloud/groupfolders) | A folder that belongs to nobody, with its own optional quota and finer permissions |
| [Seafile departments](https://help.seafile.com/sharing_collaboration/departments) | Libraries belong to the department, not to a person; the quota is the department's |
| Google shared drives | Belong to the organisation; count against the pool |

**Taken from this**: the good products keep two models side by side: "I share my folder with you" and "this folder is
the team's". sunnycloud has the first (ADR-020) and lacks the second.

## People lending their own disks

| Product | What happened |
|---|---|
| [Wuala](https://en.wikipedia.org/wiki/Wuala) | Traded local disk for online space; dropped the trade, closed in 2015 |
| [Symform](https://www.theregister.co.uk/2016/06/17/quantum_file_sync_and_share_sinks/) | Contribute space to get space; closed in 2016 |
| [Hivenet](https://www.hivenet.com/post/how-is-hivedisk-changing-the-game-in-cloud-storage) | Lending is "temporarily unavailable" |
| [Storj](https://storj.dev/node/faq/why-is-my-node-disqualified) | Works, with machines that must stay online: long offline time leads to suspension, then removal (about 60 % online over 30 days, community) |
| [Garage](https://garagehq.deuxfleurs.fr/documentation/operations/layout/) | Self-hosted, mixed home hardware, three copies recommended; each machine gets a declared capacity and a site |
| [Tahoe-LAFS](https://tahoe-lafs.readthedocs.io/en/stable/specifications/servers-of-happiness.html) | Storage machines cannot read what they hold; an upload counts only when enough different machines have it |

The sources give business reasons for the closures, not technical ones. **Taken from this**:

1. The machines that lend space must be unable to read it (Tahoe-LAFS, Hivenet).
2. Copies cost space: with every file on two machines, the space gained is at most half of what is lent, and never more
   than what the machines beside the largest one offer.
3. Machines that are often off cannot count as space (Storj). A sleeping laptop is no storage machine.
4. No mainstream family product found lends members' disks. This part would set sunnycloud apart, and it is also the part
   with the least proven ground.

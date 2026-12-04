## Epic: Second data server that can take over

**Epic id**: E-33 (Jira AZ-4508)

**epic_type**: feature

**Name**: Second data server that can take over

**Goal**: Losing the main server no longer loses the site: zxstation holds a verified copy of every stored file and a
database copy seconds behind, shows how far behind it is, and can serve the site after the admin switches it on, with a
restore from it tried once.

**Scope**: component 21 data_server (proposed, ADR-019), stored-file operations in 04, data server routes in 11, wiring and
commands in 12, replication and installation under `deploy/`, runbooks. An installation without a data server is unchanged.

**Not in this epic**: the 30-day trash (step 2), the gallery, Mac, iPhone and Windows apps and installers, choosing folders
per machine, a pool that adds space, takeover without the admin.

### Tasks (17, 66 points; copy first, takeover later: owner 2026-12-04)

| Slice | Tasks | Points |
|-------|-------|--------|
| Decisions | AZ-4509 | 5 |
| Copy, delay, repair | AZ-4510 to AZ-4516 | 25 |
| zxstation, database, status, wiring | AZ-4517 to AZ-4521 | 20 |
| Takeover, fence, return, drill | AZ-4522 to AZ-4525 | 16 |

**Dependencies**: ADR-019 accepted (task AZ-4509); need N7 (disk on zxstation).

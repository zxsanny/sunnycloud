# Review, batch 160, loop 1: AZ-4509 (documents only)

**Verdict**: PASS_WITH_WARNINGS

No code changed, so no code review run. The parent checked the documents for consistency after four parallel workers:

| finding | severity | outcome |
|---------|----------|---------|
| The tunnel route and the replication login were each excluded by two specs (AZ-4516 and AZ-4518, AZ-4511 and AZ-4518): nobody owned them | High (Spec-Gap) | fixed: AZ-4518 owns both; AZ-4511 decides when; AZ-4516 excludes the tunnel |
| The replication stream would cross the CDN proxy readable (trial T4; `ssl=off` on rig) | High (Security) | fixed in the design: PostgreSQL TLS inside the tunnel, fingerprint and password in the sealed bundle (ADR-019, AZ-4518 AC-3); tokens and file lists cross the proxy as user sessions do today: told to the owner |
| No task built the admin page that D9 needs | Medium (Spec-Gap) | fixed: AZ-4530 created, AZ-4521 depends on it |
| Dependency table and tracker out of date (AZ-4511 3 to 5 points, AZ-4518 new dependencies) | Low | fixed |
| A stale flag in AZ-4510 about the component description | Low | fixed |
| Open for implementation: which database role may create replication logins (ADR-014); how a data server learns of new files (AZ-4513 flag); dated copies of a deleted account during a freeze (AZ-4519 flag); "release floor 7" read as the lowest delay setting (AZ-4514) | Low | left as flagged concerns in the specs |

Public repository: added lines scanned for IPv4 addresses, token prefixes and private keys: none.

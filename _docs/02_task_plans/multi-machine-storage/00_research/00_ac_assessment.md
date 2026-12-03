# Acceptance criteria assessment (proposed; the owner has not confirmed them)

Research skill, Mode A. Deviation: the owner asked first for an investigation of the options, so this Phase 1 table is
presented together with the draft instead of blocking before it.

| Criterion (outcome only) | Proposed | Why | Status |
|---|---|---|---|
| A folder marked "2 copies" counts a copy only after that machine has stored it durably and verified it | required | both research passes; sync alone is not backup | Added |
| A file never loses its last required copy because of a move, a full disk or a lowered space limit | required | data safety | Added |
| The user sees for every folder whether the rule is met ("1 of 2 copies") | required | a lagging copy is the main failure | Added |
| Documents and secrets open on every computer and phone that keeps them when the server is off | required (R6) | owner's words | Added |
| A phone never counts toward a required copy | required | iOS and Android limit background work | Added |
| Photos and files: 1 or 2 copies on large-storage devices, chosen per folder | required (R1, R7) | owner's words | Added |
| Deleted or replaced files on a second copy stay recoverable for a retention period | required | a delete or ransomware must not reach every copy at once | Added |
| A large-storage machine that is off shows its single-copy files as unavailable, not missing | required | | Added |
| The database is copied automatically off the server machine | required | without it, copies elsewhere cannot be read | Added |

Restrictions that the choice may change: one blob volume (`restrictions.md:13`), server-held encryption keys (`:14`),
Docker Compose as the install (`:23`), the opt-in v1.2 vault (`:34-35`).

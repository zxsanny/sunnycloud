# AZ-3917 decisions

## Applied without asking

The operator reviews this list instead of each decision. Every row is `safe to accept unread`.

| id | decided | why it is safe | undo | date |
|----|---------|----------------|------|------|
| AZ-3917-1 | The bandwidth limit is in KB/s (1 KB = 1000 bytes) for uploads and downloads together, and component 13 keeps it | reversible: yes, one constant (`src/desktop/daemon/src/control/settings.rs`, `KB`); if wrong: transfers are 2.4 % faster or slower than the user expects; standard: the unit in the approved mockup | change the constant | 2026-12-11 |
| AZ-3917-2 | "Go easy on the first scan" on = 25 % of one core (the default until now), off = 100 % of one core | reversible: yes, the window sends the number; if wrong: more or less load while files are hashed; threads keep their low priority either way (D28) | other numbers in the window | 2026-12-11 |
| AZ-3917-3 | Removing a pair deletes no file, here or on the server. The contract already said so, derived from "nothing is deleted except via the guard" | reversible: yes; if wrong: files stay that the user has to delete | none needed | 2026-12-11 |
| AZ-3917-4 | When another account signs in on this computer, its pairs are compared with the server without deleting anything | reversible: yes; if wrong: files stay that were deleted elsewhere; standard: the rule for a lost index (AC-41) | `LocalIndexStore::note_account` | 2026-12-11 |
| AZ-3917-5 | A mass delete hold can only be decided while the pair runs (signed in, server reachable once) | reversible: yes; if wrong: the user has to try again when online; the other way would lose the decision | one check in `resolve_hold` | 2026-12-11 |

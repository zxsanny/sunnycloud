# E-35: User trash — restore and delete forever

**Tracker**: AZ-4697 · **Design**: `../adr/008_user-trash.md` (accepted 2026-12-18) · **Acceptance**: AC-90 to AC-93

A user sees what they deleted within the retention period (default 30 days), restores it whole (folders with their
contents, same ids) or removes it forever. The vault is one trash item; removing it forever frees the slot for a new vault.
Web first; the desktop gets restores through the feed; Android and iOS later. Owner order: before the production deploy.

| Task | Points | Depends on |
|------|--------|------------|
| AZ-4698 Trash listing and whole-folder restore (server) | 8 | — |
| AZ-4699 Delete forever and empty trash (server) | 5 | AZ-4698 |
| AZ-4700 Web Trash page, vault row and vault restore | 5 | AZ-4698, AZ-4699, loop-3 merge |

# Feature assessment, loop 8 (AZ-4760), round 1

| Angle | State |
|-------|-------|
| Replace both secrets, or only one | built; both done live, one alone in the stand-in run |
| Unusable value; Apple key without its Key ID | refused, nothing changed |
| Connection lost in the middle | uploads removed, or the error names the folder |
| New value refused by the provider | Google: probe before the switch. Apple: only a real sign-in shows it; the way back is the old file until it is revoked |
| Generated secrets (database passwords, worker token, share key, master key) | not replaceable by this command, on purpose: those of rig were never published |
| The Google Drive import secret | never published; replaced by hand (`google_drive_import_setup.md`) |
| The old MVP's data | deleted 2026-12-23 on the owner's word |

**Verdict**: COMPLETE. AC-5 and AC-6 were met on 2026-12-23.

# Feature assessment, loop 8 (AZ-4760), round 1

| Angle | State |
|-------|-------|
| Replace both secrets, or only one | built; both done live, one alone in the stand-in run |
| Unusable value; Apple key without its Key ID | refused, nothing changed |
| Connection lost in the middle | uploads removed, or the error names the folder |
| New value refused by the provider | Google: probe before the switch. Apple: only a real sign-in shows it; the way back is the old file until it is revoked |
| Generated secrets (database passwords, worker token, share key, master key) | not replaceable by this command, on purpose: those of rig were never published |
| The Google Drive import secret | never published; replaced by hand (`google_drive_import_setup.md`) |
| The old MVP's data | open: decision S2 |

**Verdict**: COMPLETE for the scripts. AC-5 (old Google secret refused) and AC-6 (old data) are open in the task itself.

# Batch Report

**Batch**: 201
**Tasks**: AZ-3884_rfd_dialog_os_spike (its last check)
**Date**: 2026-12-12
**Tracker**: AZ-3884 In Testing with this commit
**Last cumulative review**: batches 198-200

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-3884_rfd_dialog_os_spike | Done | `components/15_desktop_settings/description.md` §7, `OPERATOR_TODO.md` | none (spike) | None |

The Windows laptop was unlocked (need N11 met), so the one check batch 184 left open ran: where the keyboard focus goes
after a native dialog closes on Windows.

| AC | Result | Evidence |
|----|--------|----------|
| AC-1 behaviour matrix | Pass | §7: Windows row complete: after 20 cancelled rounds each of folder pick, file pick and confirm, the focus was back on our window 60 of 60 times; each dialog was in front and our window disabled while it was open |
| AC-2 cancel versus no backend | Pass (batch 184) | §7: no backend looks exactly like a cancel; the window checks for a backend before it asks |
| AC-3 no hang (fallback trigger 4) | Pass | 12 Linux setups x 20 rounds (batch 184) and 3 x 20 on Windows now: no hang, no lost focus; trigger 4 not fired |
| AC-4 observation method | Pass (batch 184) | §7: the portal call on the session bus; on Windows a `#32770` window owned by ours |

Method: the probe window from batch 184 (`C:\sc-work`, a scratch folder on the laptop) ran in the desktop session through a
one-off scheduled task that the script removed afterwards, with the probe process. Its logs were deleted. The folder stays
until AZ-3886 has run its screen readers there (need N14); then it is deleted.

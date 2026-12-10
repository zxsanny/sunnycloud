# Batch Report

**Batch**: 184
**Tasks**: AZ-3882_settings_cold_start_spike, AZ-3884_rfd_dialog_os_spike, AZ-3886_screen_reader_spike
**Date**: 2026-12-10
**Tracker**: AZ-3882 → In Testing (read back after the commit); AZ-3884 and AZ-3886 stay In Progress
**Last cumulative review**: batches 180-182; next: batches 183-185

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-3882_settings_cold_start_spike | Done; gate S3 itself NOT-RUN(HW-REF) | Record in `components/15_desktop_settings/description.md` sections 7 and 15 | None (measurement) | Operator need N12 |
| AZ-3884_rfd_dialog_os_spike | Partial: one Windows check left | The same, section 7; handover in AZ-3909 | None (measurement) | Operator need N11 |
| AZ-3886_screen_reader_spike | Partial: the two Windows readers left | The same, section 15 | None (measurement) | Operator need N11 |

One test window serves all three: Slint 1.18.1 as section 5 plans it, rfd 0.17.2, the frame and the Folders screen. No product code.

| Task, AC | Result | Evidence |
|----------|--------|----------|
| AZ-3882 AC-1, AC-2, AC-4 | NOT-RUN(HW-REF), informational numbers | 40 cold starts each on the Windows laptop (330 / 797 / 851 ms) and in an Ubuntu GNOME container (77 / 107 / 108 ms); no variable set. Verdict for the named machines: open |
| AZ-3882 AC-3 | Pass | 100 to 175 % on Windows and Wayland, a real move between two displays |
| AZ-3884 AC-1 | Partial | Four setups, three calls. Focus after a dialog on Windows is open |
| AZ-3884 AC-2 | Pass | They look the same; what to ask first is recorded |
| AZ-3884 AC-3 | Partial | 12 times 20 rounds, no hang, trigger 4 not fired; Windows focus open |
| AZ-3884 AC-4 | Pass | `FileChooser.OpenFile` on the bus; class `#32770` owned by our window |
| AZ-3886 AC-1 | Partial | Orca passes all; NVDA and Narrator open |
| AZ-3886 AC-2 | Partial | A `SpinBox` without `accessible-label` has no name; with it, it has one |
| AZ-3886 AC-3 | Pass | Both trees dumped with the driver of the test kit |

## Discovered during implementation

| What | Spec ref | Handling | Clear? |
|------|----------|----------|--------|
| The driver of the test kit nearly doubles a cold start on Windows, because it makes Windows load UI Automation | PT-15-1, AZ-3888 | Recorded with the method in 15 section 15; PT-15-1 must measure without it | clear |
| A new program file starts about 0.5 s slower for its first runs | AC-16 | Recorded; signing is R19 | clear |
| The question dialog on Linux needs zenity even with a portal, and answers "no" unseen without it | AZ-3909 AC-4 | Handover in AZ-3909 with a recommendation; decided when that task starts | open |
| The laptop's display scale was changed for about 10 seconds and put back; nothing else on it was changed | | | clear |

## Code Review Verdict: PASS (documents only)

## Test Suite

Not run: no source changed since `b33e0ec`.

## Commit

`[AZ-3882] [AZ-3884] [AZ-3886] Settings window: start, dialogs, reader`

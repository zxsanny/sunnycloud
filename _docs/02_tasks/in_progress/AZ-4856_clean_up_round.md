---
loop: 43
branch: dev
---
# Clean-up round: four small findings

**Task**: AZ-4856_clean_up_round
**Complexity**: 5 points
**Dependencies**: None
**Component**: 13 sync_core, 14 desktop daemon, 16 web_app, tests
**Tracker**: AZ-4856
**Epic**: AZ-3624
**Ref**: `_docs/02_task_plans/hygiene-43/queue_item.md`

## Acceptance Criteria

- **AC-1**: A batch replayed after its receipt expired makes no second copy: an entry answered `upload_session_gone` counts
  as committed when its folder holds a file of the same name and content. A file that is missing or differs is sent again. A
  listing that fails for another reason than a missing folder keeps the batch for the next run.
- **AC-2**: A first sync asks for up to eight folder listings at once, both when it compares the trees and when it makes the
  folders. A folder that disappears while the trees are compared still fails the merge as a whole.
- **AC-3**: The two unsteady tests wait for the event they need, not for a time.
- **AC-4**: The built style sheet has no `light-dark()`: Chrome 111, Safari 16.4 and Firefox 128 show light and dark colours.

Not in this round: the Android emulator that sometimes does not start (owner decision D20: no test infrastructure work, and
20 emulator starts are heavy work on rig's UPS), and the start of the acceptance stack on rig (the session's permission
check refused the change). Both went back to the list.

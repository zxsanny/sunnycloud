# Cumulative Code Review

**Batches**: 240-241 (AZ-4027, AZ-3675) | **Date**: 2026-12-17 | **Verdict**: PASS

## Findings

None open.

## Checked across the batches

- **One vault, two clients**: the web page and the phone use the same core for every rule, and the same words for the same errors.
  The size of a file that is too large is written as each app writes sizes: 105.9 MB on the web, 106 MB on the phone.
- **Layers**: Flutter knows the channel only, the channel knows the library of the phone, and that one the vault core. The app
  without the vault has none of the last three.
- **The lock** means the same in both: the keys go first, then the names. They differ where the owner approved it: the phone also
  locks after five minutes away, the web page when it is left or reloaded.
- **The test server** has one script for both stacks; its defaults are unchanged.

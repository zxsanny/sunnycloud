# Acceptance criteria: Android vault screens make no picture (loop 11)

Inherits project AC-9 and AC-19 (F32 maps there, `_docs/00_research/raw/b_security.md:94`); this file adds:

| id | criterion | target |
|----|-----------|--------|
| VNP-1 | While the Vault tab, or a page opened from it, is on screen, the window is secure (no screenshot, recording or recent-apps picture), whatever the vault's state (none, locked, open) | secure in 3 of 3 states |
| VNP-2 | When the Vault tab leaves the screen (another tab, sign-out, the app's screen closed), the window is no longer secure | 0 secure windows outside the Vault tab |
| VNP-3 | The recovery key keeps the window secure until it is closed, independent of VNP-2 | secure while shown, 100 % |

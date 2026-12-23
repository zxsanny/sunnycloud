# Loop 32 smoke — a list of vaults on the phone (AZ-4783, AZ-4784)

LOCAL: the app on a virtual phone (API 34) against the test stack, server and web with the vault
Branch: dev
Run: `MOBILE_VAULT=1 E2E_API_VARIANT=vault E2E_ANDROID_ARGS=android/test_vault.py tests/run.sh --profile android-emu`

## Agent walk (2026-12-23, 9/9 PASS)

- [x] A vault is made; a short and an easy passphrase are refused; it opens again with the passphrase and with the recovery key
- [x] A second vault gets a name; each opens from the list with its own passphrase only
- [x] Back leads from a locked vault to the list
- [x] A vault that somebody shares is listed apart, with "Can view", and opens with its passphrase
- [x] There it has no Add a file, Rename or Delete; a file can still be saved
- [x] Once its owner allows it, the list says "Can edit" and a file is added
- [x] A file goes in and comes out unchanged; the server has only ciphertext
- [x] A file that is too large, or was exchanged on the server, is refused in plain words
- [x] A photo is backed up beside the vault, never into it

The look of the pages: drawn by a widget test with the app's fonts (list, form, locked, to view), as a screenshot of a vault page is black
(the app forbids it on purpose). Long names wrap in the list and are cut in the title.

## For the operator

Nothing to check. Seen by tests of the screens only: a vault in the Trash, and one that is gone while it is chosen.

# Loop 11 smoke — Android makes no picture of the Vault tab (AZ-4729)

Target: the release vault app (`MOBILE_VAULT=1`) built from `1fddc353` on the virtual phone (API 34) of
`E2E_API_VARIANT=vault tests/run.sh --profile android-emu`, against the local stack of the same commit.
Branch: dev

## Checks
- [x] AC-1: Vault tab with no vault yet: the app window has `FLAG_SECURE`
- [x] AC-1: Vault tab, vault open (names shown): `FLAG_SECURE`
- [x] AC-1: Vault tab, vault locked (unlock page): `FLAG_SECURE`
- [x] AC-2: Backup tab: no `FLAG_SECURE`
- [x] AC-1: back on the Vault tab: `FLAG_SECURE` again
- [x] Regression: the vault phone suite `tests/consumer/android/test_vault.py`, 4 of 4

## Agent walk
- Window flags read with `dumpsys window windows` from a throwaway, uncommitted pytest check run through
  `tests/run.sh rerun`: none / open / locked / Backup / back = SECURE / SECURE / SECURE / not secure / SECURE.
  The first try read the flags right after the tap and saw SECURE on the Backup tab; with a wait of up to 10 s for the
  change all five matched (`fl=LAYOUT_IN_SCREEN SECURE ...` vs `fl=LAYOUT_IN_SCREEN LAYOUT_INSET_DECOR ...`). PASS.
- Recent-apps view with the Vault tab open: `screencap` gave a 15,580-byte PNG for the 1080×2400 screen (an all-dark
  picture; not inspected by eye). PASS as supporting evidence; `FLAG_SECURE` is Android's documented guard for it.
- `test_vault.py`: 3 passed in the full run; `test_a_file_goes_in_and_comes_out_...` failed in its setup when adb lost
  the phone (exit 255, before the Vault tab was opened) and passed on its rerun. PASS.

## For the operator
Nothing.

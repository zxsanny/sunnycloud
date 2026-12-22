# Loop 17 smoke — several vaults, each shared on its own (AZ-4754)

LOCAL_URL: http://localhost:19300 (a second acceptance stack: `ACC_NAME=sunnycloud-acc17`, own data, target and ports, fresh database)
Branch: loop/17-multiple-shared-vaults

The server was built with `--features sunnycloud-server/vault` and the web with `WEB_VAULT_PAGE=1`, then started with
`ACC_SKIP_BUILD=1 scripts/dev/acceptance-up.sh`: that script alone builds neither. Two people, three real browsers.

Script: `_docs/loops/loop17/smoke17.mjs`

## Agent walk (2026-12-22, 10/10 PASS)

- [x] Two vaults, each at `/vaults/{its id}`
- [x] `/vaults` lists both
- [x] A vault that was left is locked, and only its own passphrase opens it
- [x] The second vault is shared from the Vaults page
- [x] The other person sees that vault only
- [x] They open it with its passphrase; the private one answers 404, and its address says there is no such vault
- [x] A browser that knows other vaults asks once about a new one, not a second time
- [x] An older copy of a vault is refused with the red warning
- [x] The old `/vault` leads to the list, a folder's id to its vault
- [x] No page raised an error

Two earlier runs stopped in the script, not in the product: it chose a file before "Add files" was ready, and it missed the "My own
passphrase" tab. The older `vault-pipeline.spec.ts` missed the same tab since AZ-4708; corrected, not run (it needs the full stack).

## For the operator

Nothing to check. One question is open: `_docs/02_task_plans/multiple-shared-vaults/decisions.md` V4.

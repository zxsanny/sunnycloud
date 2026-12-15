# Batch Report

**Batch**: 233
**Tasks**: AZ-4012_lock_zeroize
**Date**: 2026-12-15
**Tracker**: AZ-4012 In Testing with this commit
**Last cumulative review**: batches 231-233 (`cumulative_review_batches_231-233_loop1_report.md`)

Locking a vault leaves no key in the memory of the program, and this is now measured. The first search that worked found a
real leak: the key of a file stayed in memory after the file was finished, in the optimised build too.

## What was wrong, and what changed

1. **The search of batch 230 was blind.** It stopped reading a region of memory at the first page that was never used, and
   the stack of a thread begins with such pages. The new one goes page by page, and first has to find a key that the test
   left on the stack on purpose.
2. **Keys stayed on the stack.** An encryptor held its key directly, so returning it left a copy behind, and the cipher
   crate leaves the key it derives for each file. Now the cipher sits on the heap, and every operation that handles a key
   overwrites the 64 KiB of stack below it before it returns (the deepest one uses about 40 KiB, measured).
3. **Secrets have no `==`.** Commitments, seals and checksums have a type of their own whose only comparison takes the same
   time for every input. A plain `==` on one does not compile.

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-4012_lock_zeroize | Done | `src/vault-core/src/{secret,unlock,file,create,header,recovery,lib}.rs`, `ci/vault-core-ci.sh` | `tests/wiping.rs`, type checks in `src/tests.rs`, two examples on `lock` | None |

## AC Coverage

| AC | Test (`src/vault-core`) |
|----|------|
| AC-1 | `src/tests.rs` `assert_lacks!` (no `Clone` on a key, vault, encryptor or decryptor: the tests do not compile otherwise); the `compile_fail` example of `lock` (a locked vault cannot be used), next to the same code without the mistake |
| AC-2 | `assert_lacks!` (no `Debug` on a key, encryptor or decryptor), `create::tests::no_key_appears_in_the_header_or_in_debug_output`, `tests::no_variant_carries_a_secret_typed_field` (errors) |
| AC-3 | `tests/wiping.rs`: eight keys, computed outside the crate (`spikes/AZ-4012_known_keys.py`), searched in all writable memory after each of 11 steps, once with `lock` and once with a plain drop. It replaces the test-only hook of the spec: a hook sees only the buffers it is told about |
| AC-4 | `Mac` and `Key` without `==` (`assert_lacks!`); a seeded `==` on the commitment is a compile error |

**Deliberate breaks:** 18. Removing the wipe from any one of the seven places that have it, the heap cipher, the wiping of a key, or the
cipher's `zeroize` feature fails `wiping.rs`; a `Clone`, an `==`, a `lock` that only borrows and a comparison that always
agrees are caught too. Four of the seven show the leak in both builds, two only in the optimised one and one only
in the unoptimised one, so CI runs the search in both.

## Code Review Verdict: PASS

Checked: no byte of the format changed (the known header and file still match); a panic inside an operation skips the
wipe, which is accepted because the crate returns typed errors; WebAssembly cannot promise wiped memory, so the page ends
its Worker after `lock` (caller duty in `vault_core_api.md`). Not covered, as before: zxcvbn's copies of a *new* passphrase
(`vault_core_api.md` Open point 10).

## Test Suite

Only `src/vault-core` changed, and nothing in the workspace depends on it, so the legs of `ci_cd_pipeline.md` for this crate
ran, not the workspace tests (they passed with batches 231 and 232 an hour before). Passed on 2026-12-15: the static gates,
lint, the crate natively (77 tests, the header bounds, the memory search in both builds, the two examples), in a browser
engine (23 and 74 tests) and through UniFFI, licences, phone bindings. The first lint run found a helper that the default
build does not use; it has the condition of its callers now, and lint and the native tests ran again.

## Commit

`[AZ-4012] Vault: locking leaves no key in memory`

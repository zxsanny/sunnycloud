# Design decisions: vault memory limits (AZ-4005)

## Decided

### D48: how much memory may unlocking a vault take in the browser and on phones

**Needs attention because**: it is a cryptography setting that every vault header carries. Raising it later needs updated
clients, and lowering it later can lock people out of existing vaults.
**Came up in**: AZ-4005 AC-2; `vault_format.md:25`, `:90`; `vault_core_api.md:137`
**Decision**: a vault stores how much memory its password check takes (Argon2id `m`). The header comes from the server, so a
client refuses values above a fixed limit before it starts. Desktop has 512 MiB; the browser and the phones have no limit yet,
and the header format (AZ-4009) and the vault tasks behind it wait for it. No vault exists yet.

**Evidence**: measurements in `_docs/03_implementation/spikes/AZ-4005_argon2_timing.md`; AC-14 (1 s native, 2 s browser, 250 MB
in total) and AC-61 (64 to 512 MiB), `acceptance_criteria.md:46`, `:48`; `src/vault-core/src/constants.rs:8-16`;
AZ-4009 AC-1 to AC-3; AZ-4010 AC-7 (creates a 128 MiB vault); 19 `tests.md:58`; `blackbox-tests.md:2207`;
`security-tests.md:700`; `resource-limit-tests.md:215`, `:230` (contradict each other on the 250 MB)
**Not verified**: iPhone time (the Safari run is inconclusive: the phone ran all code 20 to 40 times slower than its chip
should), Chrome on Android, native iPhone, 512 MiB anywhere

| | A: 128 MiB for both | B: 64 MiB for both |
|---|---|---|
| Reversible | costly: raising needs updated clients; lowering only while no larger vault exists | costly: the limit equals the minimum, so every later increase locks out apps not yet updated |
| If it is wrong | outage: an unlock that is slow on a weak phone; a hostile server costs at most about 131 MiB and a few seconds | outage: the same with half the memory |
| Standard | common practice: the client bounds the cost a header may ask for | the same |
| Critical resource | none named; leaves about 115 of the 250 MB in the browser | none named; leaves about 180 MB |
| Automation | by itself; the iPhone and Android Chrome unlock times are checked by hand before v1.2 | the same |

Common to both: new vaults stay at 64 MiB, 3 passes, 1 thread. `create_vault` and `rewrap_header` refuse more than the
shared limit on every platform, desktop included, so no client makes a vault that another kind of client cannot open.
256 MiB is out: 1.8 s on the moto g24, and 268 MB in the browser, which WASM never gives back.

**Simplest alternative**: B. It lost because it leaves no room to strengthen new vaults later without locking out older apps.

**What goes wrong → what happens**

| who or what is wrong, and in which direction | A | B |
|-----------------------------------------------|---|---|
| A hostile server asks for too much memory | refused before any work | refused before any work |
| A hostile server asks for the limit with 10 passes | about 3 to 5 s on a weak phone, then refused | about half of that |
| A weak phone in power saving, vault at 128 MiB | 1.5 s instead of 1 s | cannot happen |
| A weak phone in power saving, vault at the default | 0.8 s | 0.8 s |
| Vaults should get stronger in a few years | possible up to 128 MiB, every client opens them | older apps refuse the new vaults |
| iPhone Safari really is as slow as measured | 4 s at the default: AC-14 and AC-61 conflict, the owner decides again | the same |

**Recommendation**: A, decided by the only one that can be strengthened later without locking anyone out
**Second opinion**: 128 MiB for the browser and for phones, defaults unchanged, and the creation limit on every platform: agrees
(the creation limit is its addition)
**Outcome**: A, the owner, 2026-12-15 (OPERATOR_TODO D48). Written into `vault_format.md` 1.3.0 and `vault_core_api.md` 1.4.0
**Flagged**: AZ-4009 Flagged concerns, tagged `revisit-security`

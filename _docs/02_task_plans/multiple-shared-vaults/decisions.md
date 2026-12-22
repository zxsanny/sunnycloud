# Decisions: several vaults

| # | Decision | By | Date |
|---|----------|----|------|
| V1 | Any number of vaults per account, each created and shared on its own | owner | 2026-12-22 |
| V2 | `/vaults` is the list, `/vaults/{vault id}` one vault | owner | 2026-12-22 |
| V3 | A record per vault in the browser, looked up by server id, then by the id in the header | agent, same result from an independent check | 2026-12-22 |
| V4 | First meeting with a vault that is new to a browser which knows others: **open question** | owner, not answered | |

## V4: what a browser does with a vault it has not seen (revisit-security)

With one vault, any other vault was a sign of trouble. With several, an unknown one is mostly a vault made on another computer, and
rarely one that a broken-into server made up to collect files.

| Option | What the person sees | Cost of being wrong | Can be changed later |
|--------|----------------------|---------------------|----------------------|
| Ask once (built) | "This browser has not opened this vault before", one click per vault and browser | one needless click | yes, a line in the web app |
| Open without asking | nothing | files go into a vault somebody else can open, unnoticed | yes, but not for files already sent |

Asked twice on 2026-12-22; both answers were about the addresses (V2). The careful option is built and is not taken as the owner's
choice. Second opinion (independent agent, Opus, read-only, 2026-12-22): the same option with the warning "If you have opened it here
before, stop."

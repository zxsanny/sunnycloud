# Security lite, loop 15 (AZ-4738, server limit slider)

| Trigger | Result |
|---|---|
| T1 sensitive path, T2 sensitive content, T4 dependencies | no |
| T3 size | hit: 8 or more source files (one field through contracts, 04, 07, 11 and the web) |
| T5 carried finding, T6 stale audit, T8 revisit row | no: no open finding names these files; not a ship loop; no row added |

Verdict: ESCALATE on T3 alone. The audit, scoped to the diff:

| Phase | Checked | Result |
|---|---|---|
| Dependencies | no manifest or lockfile changed | nothing to check |
| Static | no SQL, path or command from input: `main_disk_bytes` takes no argument and runs `statvfs` on the configured blob root; the web renders numbers through text bindings, no inline style | none |
| Access | the route is unchanged and admin only; `AdminServiceImpl::space_limits` authorizes before it reads the disk (tests: a member and a device get `Forbidden`) | none |
| Disclosure | one number, the disk's size, to an admin who already sees its free space | none |
| Input | the slider sends whole bytes through the existing PUT, which validates them on the server | none |
| Infrastructure | no deploy file changed | nothing to check |

**Audit verdict: PASS, no findings.**

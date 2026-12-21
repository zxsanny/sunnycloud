# Design decisions: team-pool

## Given by the owner (chat, 2026-12-21)

| id | decision | words |
|----|----------|-------|
| D56 | Team spaces, re-planned on in-place sharing (option A of `../team-spaces-replan/decisions.md`) | "I think team spaces it is", after the choice was explained as: build the family folder on the sharing that works, drop the 27 old tasks, this answers D56 with A |
| — | The limit is shared by the team and follows the real free space of connected machines | "System should check all the team's connected devices free real space, and quota should be team shared, I think for now" |
| — | Members can lend storage | "each team member could add their storage as well" |

## Asked

### D66: how many copies of a file that lies on members' computers

**Needs attention because**: a wrong choice loses people's files, and it decides how much space lending gives.
**Came up in**: chat, 2026-12-21; `design.md` section 3.
**Decision**: on 2026-12-03 the owner chose two copies for marked folders and one for the rest (multi-machine-storage D2). That was
said about the owner's own two machines. Members' computers are switched off, replaced and filled by other programs.

| | A: always two, on two machines | B: one, two for marked folders |
|---|---|---|
| Reversible | yes: the server's rule; more or fewer copies are made later | yes for the rule, no for files already lost |
| If it is wrong | outage: both holders are off at once | data loss: one broken laptop loses its files |
| Standard | common for untrusted storage machines (Garage, Tahoe-LAFS keep more) | against common practice |
| Critical resource | none named; space: half of what is lent, two machines needed before any space is gained | none named; all lent space counts |
| Automation | by itself | manual: somebody marks what matters, before the loss |

**Simplest alternative**: members add ordinary data servers. No new code, no space gained, and each holds the key to everyone's
files: rejected as a leak.
**Recommendation**: A, decided by no loss of data.
**Second opinion** (independent agent, Opus, 2026-12-21): the same role without a key, two copies on different members' machines,
measured availability, no phones: agrees. Differs in two points. It limits the pool to team folders and leaves private files on
own limits; this design counts both, by the owner's words and the market. Its size formula halves everything, the main server
included; then a first machine of 0.1 TB would shrink a 1.4 TB pool to 0.1 TB, so the formula here halves only what is lent.
**Outcome**: asked 2026-12-21, answer: "Always two" (A). It replaces "the rest keep one" of multi-machine-storage D2 for members' computers.
**Flagged**: `revisit-security`: files of other people on a member's computer (encrypted), enrolment of storage machines, AC-27.

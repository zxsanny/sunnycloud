---
title: The secret scan in CI reads the history of every pushed branch, so a finding on one branch turns `dev` red
applies_when: CI on dev fails only in `supply-chain`, or a branch with made-up keys or test vectors is pushed
source: loop 1, 2026-12-17: dev was red from morning to afternoon over four test values that were only on loop/2-vault
---

`scripts/ci/secret-scan.sh` scans all commits of the clone, and the CI job fetches all branches. A finding names its commit:
`git branch -r --contains <commit>` shows whose it is.

The exemption (`.gitleaksignore`, by exact fingerprint, after the owner's yes) has to be on the branch that CI runs, which is
`dev`. On the other branch alone it does not help. So scan before the first push of a branch with test keys.

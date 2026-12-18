# Code Review: batch 267 (loop 1)

**Scope**: AZ-4517 part 2 | **Level**: medium | **Verdict**: PASS

| # | Severity | File | Finding | Outcome |
|---|----------|------|---------|---------|
| 1 | High (Bug) | `compose.yml` | Short bind syntax creates a missing folder on the system disk | Fixed: long syntax |
| 2 | High (Bug) | `data-server.sh` | Log and build output captured into function results (image tag) | Fixed: stderr |
| 3 | High (Bug) | `data-server.sh` | A false `(( ))` ending the while body trips errexit | Fixed: `if` |
| 4 | High (Data) | `data-server.sh` | First install could re-own a non-empty folder (N7) | Fixed: refused |

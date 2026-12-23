# Implementation report — a list of vaults on the phone (loop 32)

**Date**: 2026-12-23
**Tasks**: AZ-4783 (phone library), AZ-4784 (Android screens)

The Vault tab lists every vault a person can open, own and shared, makes further ones and opens one at a time. A shared vault is used
through its share; one that may only be viewed offers no change. The phone keeps a record for each vault (ADR-024).

| Check | Result |
|-------|--------|
| Library, sync core, backup library (nextest) | 382 passed |
| Two people against the real server (`pipeline_vault`) | 3 passed |
| Screens (`flutter test`) | 80 passed |
| Android bridge with the vault (Kotlin) | 13 passed |
| Virtual phone against the real server (`test_vault.py`) | 6 passed |
| GitHub, `d6a22d0a` | all jobs green |

Reviewed by an independent agent; its findings and the security ones: `assessment32.md`, `security_report_loop32_phone_list_of_vaults.md`.

The test stack now also runs on a rootless Docker engine (`tests/run.sh`, `tests/compose.test.yml`): the ids of the containers, the
phone's ping, and the e2e-ctl stub inside the engine's network.

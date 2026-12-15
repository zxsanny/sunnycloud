# A client finds the vault of its account: `GET /api/v1/vaults` [v1.2]

**Task**: AZ-4661_vault_list_route
**Name**: Vault list route
**Description**: Add `GET /api/v1/vaults`, which lists the vault of the signed-in account, so that a second device or a reloaded page can find it and unlock it
**Complexity**: 2 points
**Dependencies**: AZ-3926_vault_routes_registration
**Component**: 20 vault_service [v1.2] (the route is in 11)
**Tracker**: AZ-4661
**Epic**: AZ-3648 (E-30)

## Problem

Only the answer to the creation names the vault's id (`vault_http_api.md`, operations table). No other answer says whether
the account has a vault, which id it has or which folder is its root, and a node's answer does not name a vault either. So
no device but the one that made the vault could fetch the header and unlock (AT-20-1 step 2).

## Outcome

- `GET /api/v1/vaults` (`Session`, no body) answers `{"items": [{"id", "root_node_id"}]}`: one entry or none, because an
  account has at most one vault (`vaults_account_id_key`). No header: `GET /vaults/{id}` gives it with its `ETag`.
- `VaultService` gets the read; `vault_http_api.md`, `api_v1_surface.md` and the OpenAPI document of vault builds get the route.

## Acceptance Criteria

**AC-1: The account's vault is listed**
Given an account with a vault and an account without one
When each asks for the list
Then the first gets one entry with the id and the root folder of its vault, the second an empty list, both with 200

**AC-2: Nobody else's vault appears**
Given accounts A and B, A with a vault
When B asks with a session, and A and B ask with a device token (desktop app)
Then B's list is empty, each device token gets 403 like on the other vault routes, and A's id appears in none of these answers

Corrected 2026-12-15 while building: this check first expected an empty list for a device token too. `Session` refuses
device tokens (`api_v1_surface.md`), and desktop vault access is out of scope (E-29).

**AC-3: Absent without the feature**
Given a v1.1 build
When the route is called
Then the answer is the 404 of an unknown route, and the OpenAPI document has no entry for it

## Constraints

- What the list says is only the server's word. A client ties what it remembers of a vault to the account, never to the
  id in this answer (decision D53, `02_task_plans/vault-format-v1/decisions.md`).

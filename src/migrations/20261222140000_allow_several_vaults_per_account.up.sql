-- Owner: components/20_vault_service (AZ-4754, owner request 2026-12-22). An account may have several vaults, each on a
-- folder of its own, so the key that allowed one goes. vaults_root_node_id_key (one vault per folder) and the composite
-- foreign key (a folder of the same account) stay. The index serves the list of an account's vaults, oldest first: an
-- app that knows of one vault only takes the first, which stays the vault it has opened so far.
ALTER TABLE vaults DROP CONSTRAINT vaults_account_id_key;

CREATE INDEX vaults_account_idx ON vaults (account_id, created_at, id);

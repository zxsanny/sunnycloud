-- Fails while any account has more than one vault: which one would stay is a person's decision, never this file's.
ALTER TABLE vaults ADD CONSTRAINT vaults_account_id_key UNIQUE (account_id);

DROP INDEX vaults_account_idx;

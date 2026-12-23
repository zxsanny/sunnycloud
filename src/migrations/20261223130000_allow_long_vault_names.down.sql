-- Owner: components/02_tree. Reverts 20261223130000_allow_long_vault_names.up.sql; it fails while an entry of a vault
-- has a long name, because nobody but the vault's owner can shorten one.
ALTER TABLE nodes DROP CONSTRAINT nodes_name_key_size_check;
ALTER TABLE nodes ADD CONSTRAINT nodes_name_key_size_check CHECK (octet_length(name_key) <= 1024);
ALTER TABLE nodes DROP CONSTRAINT nodes_name_size_check;
ALTER TABLE nodes ADD CONSTRAINT nodes_name_size_check CHECK (octet_length(name) <= 255);

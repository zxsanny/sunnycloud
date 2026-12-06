-- Fails while a 1,216-byte key is stored: a revert must not drop a data server's key.
ALTER TABLE data_servers DROP CONSTRAINT data_servers_public_key_check;
ALTER TABLE data_servers ADD CONSTRAINT data_servers_public_key_check
    CHECK (public_key IS NULL OR octet_length(public_key) = 32);

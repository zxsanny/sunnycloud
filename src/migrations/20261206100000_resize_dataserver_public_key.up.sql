-- Owner: components/21_data_server (domain word dataserver, ADR-019). A data server's public key is an X-Wing
-- encapsulation key (ML-KEM-768 + X25519, decision D17 of AZ-4538): 1,216 bytes instead of the 32 of X25519.
ALTER TABLE data_servers DROP CONSTRAINT data_servers_public_key_check;
ALTER TABLE data_servers ADD CONSTRAINT data_servers_public_key_check
    CHECK (public_key IS NULL OR octet_length(public_key) = 1216);

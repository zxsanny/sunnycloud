-- Owner: components/02_tree (domain word tree). The encrypted name of an entry in a vault may be 1,444 base64url
-- characters, followed by at most 39 bytes that the server adds to a conflict copy (AZ-4779, owner decision D73,
-- vault_format.md). The rule does not look at vault_id: deleting a vault clears it on the tombstones. A key can be
-- longer than its name, because folding case can grow the 39 bytes.
ALTER TABLE nodes DROP CONSTRAINT nodes_name_size_check;
ALTER TABLE nodes ADD CONSTRAINT nodes_name_size_check CHECK (
    octet_length(name) <= 255
    OR (octet_length(name) BETWEEN 1444 AND 1483 AND left(name, 1444) ~ '^[A-Za-z0-9_-]+$')
);
ALTER TABLE nodes DROP CONSTRAINT nodes_name_key_size_check;
ALTER TABLE nodes ADD CONSTRAINT nodes_name_key_size_check CHECK (octet_length(name_key) <= 1600);

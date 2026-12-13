-- Schema version 5 (D43): why a pending original waits, and how often an asset has ended `failed`, which limits its
-- retries. Android leaves `needs_space` empty.
ALTER TABLE asset ADD COLUMN needs_space INTEGER NOT NULL DEFAULT 0 CHECK (needs_space IN (0, 1));
ALTER TABLE asset ADD COLUMN failures INTEGER NOT NULL DEFAULT 0;

-- Owner: components/01_identity. What an account is (ADR-022, AZ-4736): a person who signs in, or a team, which
-- nobody signs in to and whose folder is shared with its people through node_shares. Existing rows are people.
-- An identity is bound to a person only; 01 checks it where an identity is inserted or rebound.
ALTER TABLE accounts
    ADD COLUMN kind text NOT NULL DEFAULT 'person',
    ADD CONSTRAINT accounts_kind_check CHECK (kind IN ('person', 'team'));

-- Une conversation porte le compteur `seq` (AD-5) ; un MP a une ligne `dm_pairs`.
CREATE TABLE conversations (
    id          uuid PRIMARY KEY,
    kind        text NOT NULL CHECK (kind IN ('dm')),
    seq         bigint NOT NULL DEFAULT 0,
    created_at  timestamptz NOT NULL DEFAULT now()
);

-- `user_low` ou `user_high` passent à NULL à la suppression du compte (story 2.4).
CREATE TABLE dm_pairs (
    conversation_id  uuid PRIMARY KEY REFERENCES conversations (id) ON DELETE CASCADE,
    user_low         uuid,
    user_high        uuid,
    CONSTRAINT dm_pairs_pair_key UNIQUE (user_low, user_high),
    CONSTRAINT dm_pairs_order CHECK (user_low < user_high)
);
CREATE INDEX dm_pairs_high_idx ON dm_pairs (user_high);

-- Une ligne par paire, réécrite à chaque nouvelle demande (AD-31).
CREATE TABLE friendships (
    id            uuid PRIMARY KEY,
    user_low      uuid NOT NULL,
    user_high     uuid NOT NULL,
    requester_id  uuid NOT NULL,
    status        text NOT NULL,
    created_at    timestamptz NOT NULL DEFAULT now(),
    updated_at    timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT friendships_pair_key UNIQUE (user_low, user_high),
    CONSTRAINT friendships_order CHECK (user_low < user_high),
    CONSTRAINT friendships_requester CHECK (requester_id IN (user_low, user_high)),
    CONSTRAINT friendships_status CHECK (status IN ('requested', 'accepted', 'refused', 'cancelled', 'removed'))
);
CREATE INDEX friendships_high_idx ON friendships (user_high);

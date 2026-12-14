-- Liens d'invitation d'un serveur (E04). `creator_id` sans clé étrangère, comme `servers.owner_id`.
CREATE TABLE invites (
    code        text PRIMARY KEY,
    space_id    uuid NOT NULL REFERENCES spaces (id) ON DELETE CASCADE,
    creator_id  uuid,
    created_at  timestamptz NOT NULL DEFAULT now(),
    expires_at  timestamptz,
    max_uses    int,
    uses        int NOT NULL DEFAULT 0 CHECK (uses >= 0),
    revoked_at  timestamptz
);

CREATE INDEX invites_space_id_idx ON invites (space_id);
CREATE INDEX invites_creator_id_idx ON invites (creator_id);

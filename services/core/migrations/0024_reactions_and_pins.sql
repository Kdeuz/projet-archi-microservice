-- E06 : réactions et épingles (AD-67, AD-68).
CREATE TABLE message_reactions (
    message_id uuid NOT NULL REFERENCES messages (id) ON DELETE CASCADE,
    user_id uuid NOT NULL,
    emoji text NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (message_id, user_id, emoji)
);

CREATE INDEX message_reactions_by_message ON message_reactions (message_id, created_at);

ALTER TABLE messages ADD COLUMN pinned_at timestamptz;
-- Sans clé étrangère : le compte supprimé met la colonne à NULL (account_deleted).
ALTER TABLE messages ADD COLUMN pinned_by uuid;

CREATE INDEX messages_pinned ON messages (conversation_id, pinned_at) WHERE pinned_at IS NOT NULL;

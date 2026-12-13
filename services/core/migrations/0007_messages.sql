CREATE TABLE messages (
    id               uuid PRIMARY KEY,
    conversation_id  uuid NOT NULL REFERENCES conversations (id) ON DELETE CASCADE,
    seq              bigint NOT NULL,
    last_change_seq  bigint NOT NULL,
    author_id        uuid,
    state            text NOT NULL CHECK (state IN ('sent', 'edited', 'deleted')),
    content          text,
    idempotency_key  uuid NOT NULL,
    created_at       timestamptz NOT NULL DEFAULT now(),
    edited_at        timestamptz,
    deleted_at       timestamptz,
    -- INV-7 : le contenu d'un message supprimé n'existe plus.
    CONSTRAINT messages_deleted_content CHECK ((state = 'deleted') = (content IS NULL)),
    CONSTRAINT messages_seq_key UNIQUE (conversation_id, seq),
    CONSTRAINT messages_idempotency_key UNIQUE (conversation_id, author_id, idempotency_key)
);
CREATE INDEX messages_changes_idx ON messages (conversation_id, last_change_seq);
CREATE INDEX messages_author_idx ON messages (author_id);

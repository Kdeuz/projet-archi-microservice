-- Position de lecture par participant, monotone (AD-33). Un compte supprimé : story 2.4.
CREATE TABLE read_markers (
    conversation_id uuid NOT NULL REFERENCES conversations (id),
    user_id         uuid NOT NULL,
    last_read_seq   bigint NOT NULL CHECK (last_read_seq >= 0),
    updated_at      timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (conversation_id, user_id)
);
CREATE INDEX read_markers_user_idx ON read_markers (user_id);

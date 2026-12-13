CREATE TABLE files (
    id           uuid PRIMARY KEY,
    owner_id     uuid NOT NULL,
    purpose      text NOT NULL CHECK (purpose IN ('avatar', 'export')),
    content_type text NOT NULL,
    size_bytes   bigint NOT NULL,
    ticket_id    uuid,
    export_id    uuid,
    created_at   timestamptz NOT NULL DEFAULT now()
);
-- Un billet `upload` ne sert qu'une fois (AD-10).
CREATE UNIQUE INDEX files_ticket_id_key ON files (ticket_id) WHERE ticket_id IS NOT NULL;
CREATE INDEX files_owner_idx ON files (owner_id);

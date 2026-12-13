-- Tables communes à chaque service qui a une base (arch-epic, Data schema and migrations).
-- `payload` porte le champ `data` de l'enveloppe ; le relais (story 3) complète id, type, version.
CREATE TABLE outbox_events (
    id           uuid PRIMARY KEY,
    subject      text NOT NULL,
    payload      jsonb NOT NULL,
    created_at   timestamptz NOT NULL DEFAULT now(),
    published_at timestamptz
);
CREATE INDEX outbox_events_unpublished_idx ON outbox_events (created_at) WHERE published_at IS NULL;

CREATE TABLE processed_events (
    event_id     uuid PRIMARY KEY,
    processed_at timestamptz NOT NULL DEFAULT now()
);

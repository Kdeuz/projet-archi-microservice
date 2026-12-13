-- Exports de données (AD-28). `ready_at` fixe le départ de la rétention du ZIP ; `retried_at`
-- garantit une seule republication à mi-délai.
CREATE TABLE exports (
    id           uuid PRIMARY KEY,
    user_id      uuid NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    status       text NOT NULL CHECK (status IN ('requested', 'assembling', 'ready', 'failed', 'expired')),
    requested_at timestamptz NOT NULL DEFAULT now(),
    deadline_at  timestamptz NOT NULL,
    file_id      uuid,
    ready_at     timestamptz,
    retried_at   timestamptz
);
CREATE INDEX exports_user_idx ON exports (user_id, requested_at DESC);
-- Au plus un export en cours par utilisateur.
CREATE UNIQUE INDEX exports_in_progress_key ON exports (user_id) WHERE status IN ('requested', 'assembling');

CREATE TABLE export_parts (
    export_id   uuid NOT NULL REFERENCES exports (id) ON DELETE CASCADE,
    part        text NOT NULL,
    object_name text NOT NULL,
    PRIMARY KEY (export_id, part)
);

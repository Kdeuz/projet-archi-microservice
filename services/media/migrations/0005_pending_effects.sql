-- Effets hors base à rejouer (ADR-0005) : écrit dans la transaction de `processed_events`,
-- supprimé après un `after_commit` réussi.
CREATE TABLE pending_effects (
    event_id   uuid PRIMARY KEY,
    done       jsonb NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now()
);

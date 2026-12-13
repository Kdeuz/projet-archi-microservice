-- `params` porte le jeton en clair le temps de l'envoi ; le travailleur le vide à l'envoi.
CREATE TABLE outbound_emails (
    id              uuid PRIMARY KEY,
    user_id         uuid REFERENCES users (id) ON DELETE CASCADE,
    to_address      text NOT NULL,
    template        text NOT NULL,
    params          jsonb NOT NULL DEFAULT '{}',
    attempts        int NOT NULL DEFAULT 0,
    next_attempt_at timestamptz NOT NULL DEFAULT now(),
    sent_at         timestamptz,
    created_at      timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX outbound_emails_pending_idx ON outbound_emails (next_attempt_at) WHERE sent_at IS NULL;

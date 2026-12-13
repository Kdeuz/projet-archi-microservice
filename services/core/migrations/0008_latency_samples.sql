-- Sonde OKR-1 (AD-35).
CREATE TABLE latency_samples (
    id            bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    message_id    uuid NOT NULL REFERENCES messages (id) ON DELETE CASCADE,
    recipient_id  uuid NOT NULL,
    latency_ms    int NOT NULL,
    recorded_at   timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX latency_samples_recorded_idx ON latency_samples (recorded_at);

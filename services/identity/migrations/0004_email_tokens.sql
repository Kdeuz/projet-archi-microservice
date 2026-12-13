CREATE TABLE email_tokens (
    id         uuid PRIMARY KEY,
    user_id    uuid NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    session_id uuid,
    purpose    text NOT NULL
               CHECK (purpose IN ('verify_email', 'reset_password', 'change_password', 'change_email')),
    token_hash bytea NOT NULL UNIQUE,
    new_email  text,
    expires_at timestamptz NOT NULL,
    used_at    timestamptz
);
CREATE INDEX email_tokens_user_purpose_idx ON email_tokens (user_id, purpose) WHERE used_at IS NULL;

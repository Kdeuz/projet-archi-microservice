CREATE TABLE users (
    id              uuid PRIMARY KEY,
    email           text,
    username        text,
    password_hash   text,
    status          text NOT NULL CHECK (status IN ('unverified', 'active', 'deleted')),
    chosen_presence text NOT NULL DEFAULT 'online'
                    CHECK (chosen_presence IN ('online', 'away', 'dnd', 'offline')),
    avatar_file_id  uuid,
    created_at      timestamptz NOT NULL DEFAULT now(),
    verified_at     timestamptz,
    deleted_at      timestamptz
);
CREATE UNIQUE INDEX users_email_key ON users (lower(email)) WHERE email IS NOT NULL;
CREATE UNIQUE INDEX users_username_key ON users (username) WHERE username IS NOT NULL;
CREATE INDEX users_unverified_idx ON users (created_at) WHERE status = 'unverified';

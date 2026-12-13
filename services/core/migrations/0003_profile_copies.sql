-- Copie des profils, alimentée par `identity.profile.updated` (AD-34). Une ligne sans pseudo
-- est créée à la première écriture d'un acteur (verrou `FOR SHARE`) ; `deleted_at` marque un
-- compte supprimé.
CREATE TABLE profile_copies (
    user_id              uuid PRIMARY KEY,
    username             text,
    avatar_file_id       uuid,
    source_occurred_at   timestamptz,
    deleted_at           timestamptz
);
CREATE INDEX profile_copies_username_idx ON profile_copies (username) WHERE username IS NOT NULL;

-- Serveurs (AD-46) : un espace de `kind = 'server'`, un propriétaire membre de l'espace.
ALTER TABLE spaces DROP CONSTRAINT spaces_kind_check;
ALTER TABLE spaces ADD CONSTRAINT spaces_kind_check CHECK (kind IN ('group', 'server'));

CREATE TABLE servers (
    space_id  uuid PRIMARY KEY REFERENCES spaces (id) ON DELETE CASCADE,
    owner_id  uuid NOT NULL
);

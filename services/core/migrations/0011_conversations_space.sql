-- Une conversation de groupe appartient à un espace ; un MP n'en a pas.
ALTER TABLE conversations DROP CONSTRAINT conversations_kind_check;
ALTER TABLE conversations ADD CONSTRAINT conversations_kind_check CHECK (kind IN ('dm', 'group'));
ALTER TABLE conversations ADD COLUMN space_id uuid REFERENCES spaces (id) ON DELETE CASCADE;
ALTER TABLE conversations ADD CONSTRAINT conversations_space_check CHECK ((kind = 'dm') = (space_id IS NULL));
CREATE UNIQUE INDEX conversations_space_idx ON conversations (space_id) WHERE kind = 'group';

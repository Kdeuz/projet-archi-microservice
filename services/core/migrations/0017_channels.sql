-- Salons et catégories (AD-47). Le salon est une conversation de `kind = 'channel'` ; l'index
-- unique partiel `conversations_space_idx` reste limité à `kind = 'group'`.
ALTER TABLE conversations DROP CONSTRAINT conversations_kind_check;
ALTER TABLE conversations ADD CONSTRAINT conversations_kind_check
    CHECK (kind IN ('dm', 'group', 'channel'));

CREATE TABLE categories (
    id        uuid PRIMARY KEY,
    space_id  uuid NOT NULL REFERENCES spaces (id) ON DELETE CASCADE,
    name      text NOT NULL,
    position  integer NOT NULL
);
CREATE INDEX categories_space_idx ON categories (space_id, position);

CREATE TABLE channels (
    conversation_id  uuid PRIMARY KEY REFERENCES conversations (id) ON DELETE CASCADE,
    category_id      uuid REFERENCES categories (id) ON DELETE SET NULL,
    name             text NOT NULL,
    position         integer NOT NULL
);

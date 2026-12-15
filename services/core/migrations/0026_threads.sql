-- E06 : fils (AD-73). Un fil est une conversation `kind = 'thread'` qui copie `space_id` de son
-- parent et porte son propre `seq`.
ALTER TABLE conversations DROP CONSTRAINT conversations_kind_check;
ALTER TABLE conversations ADD CONSTRAINT conversations_kind_check
    CHECK (kind IN ('dm', 'group', 'channel', 'thread'));

ALTER TABLE conversations ADD COLUMN parent_id uuid REFERENCES conversations (id) ON DELETE CASCADE;
ALTER TABLE conversations ADD COLUMN root_message_id uuid UNIQUE REFERENCES messages (id) ON DELETE CASCADE;
ALTER TABLE conversations ADD COLUMN thread_name text;
ALTER TABLE conversations ADD COLUMN created_by uuid;

ALTER TABLE conversations DROP CONSTRAINT conversations_space_check;
ALTER TABLE conversations ADD CONSTRAINT conversations_space_check
    CHECK (kind = 'thread' OR (kind = 'dm') = (space_id IS NULL));
ALTER TABLE conversations ADD CONSTRAINT conversations_thread_parent_check
    CHECK ((kind = 'thread') = (parent_id IS NOT NULL));
ALTER TABLE conversations ADD CONSTRAINT conversations_thread_root_check
    CHECK ((kind = 'thread') = (root_message_id IS NOT NULL));

CREATE INDEX conversations_parent_idx ON conversations (parent_id, id) WHERE parent_id IS NOT NULL;

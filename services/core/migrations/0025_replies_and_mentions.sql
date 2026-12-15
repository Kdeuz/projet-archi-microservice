-- E06 : réponses citées et mentions (AD-71, AD-72).
ALTER TABLE messages ADD COLUMN reply_to_id uuid REFERENCES messages (id) ON DELETE SET NULL;
ALTER TABLE messages ADD COLUMN mention_user_ids uuid[] NOT NULL DEFAULT '{}';
ALTER TABLE messages ADD COLUMN mention_role_ids uuid[] NOT NULL DEFAULT '{}';
ALTER TABLE messages ADD COLUMN mention_everyone boolean NOT NULL DEFAULT false;

CREATE INDEX messages_reply_to_idx ON messages (reply_to_id) WHERE reply_to_id IS NOT NULL;
CREATE INDEX messages_mention_users ON messages USING gin (mention_user_ids);

-- Neuvième droit : `mention_everyone`.
ALTER TABLE servers DROP CONSTRAINT servers_default_permissions_check;
ALTER TABLE servers ADD CONSTRAINT servers_default_permissions_check CHECK (default_permissions <@ ARRAY[
    'invite_members', 'mute_members', 'kick_members', 'ban_members',
    'manage_messages', 'view_audit_log', 'manage_roles', 'manage_webhooks', 'mention_everyone']::text[]);

ALTER TABLE members DROP CONSTRAINT members_permissions_check;
ALTER TABLE members ADD CONSTRAINT members_permissions_check CHECK (permissions <@ ARRAY[
    'invite_members', 'mute_members', 'kick_members', 'ban_members',
    'manage_messages', 'view_audit_log', 'manage_roles', 'manage_webhooks', 'mention_everyone']::text[]);

ALTER TABLE roles DROP CONSTRAINT roles_permissions_check;
ALTER TABLE roles ADD CONSTRAINT roles_permissions_check CHECK (permissions <@ ARRAY[
    'invite_members', 'mute_members', 'kick_members', 'ban_members',
    'manage_messages', 'view_audit_log', 'manage_roles', 'manage_webhooks', 'mention_everyone']::text[]);

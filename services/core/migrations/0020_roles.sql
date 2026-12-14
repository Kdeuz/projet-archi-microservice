-- Rôles et droits d'un serveur (AD-58, AD-59, AD-64). Les huit droits : `invite_members`,
-- `mute_members`, `kick_members`, `ban_members`, `manage_messages`, `view_audit_log`,
-- `manage_roles`, `manage_webhooks`.
ALTER TABLE servers ADD COLUMN default_permissions text[] NOT NULL DEFAULT '{invite_members}';
ALTER TABLE servers ADD CONSTRAINT servers_default_permissions_check CHECK (default_permissions <@ ARRAY[
    'invite_members', 'mute_members', 'kick_members', 'ban_members',
    'manage_messages', 'view_audit_log', 'manage_roles', 'manage_webhooks']::text[]);

ALTER TABLE members ADD COLUMN permissions text[] NOT NULL DEFAULT '{}';
ALTER TABLE members ADD CONSTRAINT members_permissions_check CHECK (permissions <@ ARRAY[
    'invite_members', 'mute_members', 'kick_members', 'ban_members',
    'manage_messages', 'view_audit_log', 'manage_roles', 'manage_webhooks']::text[]);

CREATE TABLE roles (
    id           uuid PRIMARY KEY,
    space_id     uuid NOT NULL REFERENCES spaces (id) ON DELETE CASCADE,
    name         text NOT NULL,
    position     int NOT NULL CHECK (position >= 1),
    permissions  text[] NOT NULL DEFAULT '{}' CHECK (permissions <@ ARRAY[
        'invite_members', 'mute_members', 'kick_members', 'ban_members',
        'manage_messages', 'view_audit_log', 'manage_roles', 'manage_webhooks']::text[]),
    created_at   timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT roles_space_position_key UNIQUE (space_id, position) DEFERRABLE INITIALLY DEFERRED
);

CREATE TABLE member_roles (
    space_id  uuid NOT NULL,
    user_id   uuid NOT NULL,
    role_id   uuid NOT NULL REFERENCES roles (id) ON DELETE CASCADE,
    PRIMARY KEY (space_id, user_id, role_id),
    FOREIGN KEY (space_id, user_id) REFERENCES members (space_id, user_id) ON DELETE CASCADE
);
CREATE INDEX member_roles_role_idx ON member_roles (role_id);

ALTER TABLE audit_log DROP CONSTRAINT audit_log_action_check;
ALTER TABLE audit_log ADD CONSTRAINT audit_log_action_check
    CHECK (action IN ('message.removed', 'member.excluded', 'admin.transferred', 'owner.transferred',
                      'role.created', 'role.updated', 'role.deleted', 'roles.reordered',
                      'member.roles_changed', 'member.permissions_changed',
                      'server.permissions_changed'));

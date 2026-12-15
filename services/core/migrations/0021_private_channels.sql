-- Salons privés (AD-60) : un salon privé est lu par le propriétaire et par les porteurs d'un rôle
-- de `channel_roles`.
ALTER TABLE channels ADD COLUMN private boolean NOT NULL DEFAULT false;

CREATE TABLE channel_roles (
    conversation_id  uuid NOT NULL REFERENCES channels (conversation_id) ON DELETE CASCADE,
    role_id          uuid NOT NULL REFERENCES roles (id) ON DELETE CASCADE,
    PRIMARY KEY (conversation_id, role_id)
);
CREATE INDEX channel_roles_role_idx ON channel_roles (role_id);

ALTER TABLE audit_log DROP CONSTRAINT audit_log_action_check;
ALTER TABLE audit_log ADD CONSTRAINT audit_log_action_check
    CHECK (action IN ('message.removed', 'member.excluded', 'admin.transferred', 'owner.transferred',
                      'role.created', 'role.updated', 'role.deleted', 'roles.reordered',
                      'member.roles_changed', 'member.permissions_changed',
                      'server.permissions_changed', 'channel.access_changed'));

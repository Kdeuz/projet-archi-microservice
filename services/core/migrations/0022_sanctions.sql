-- Sanctions (AD-61) : fin de mute d'un membre, bannissements d'un espace.
ALTER TABLE members ADD COLUMN muted_until timestamptz;

CREATE TABLE bans (
    space_id   uuid NOT NULL REFERENCES spaces (id) ON DELETE CASCADE,
    user_id    uuid NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (space_id, user_id)
);

ALTER TABLE audit_log DROP CONSTRAINT audit_log_action_check;
ALTER TABLE audit_log ADD CONSTRAINT audit_log_action_check
    CHECK (action IN ('message.removed', 'member.excluded', 'admin.transferred', 'owner.transferred',
                      'role.created', 'role.updated', 'role.deleted', 'roles.reordered',
                      'member.roles_changed', 'member.permissions_changed',
                      'server.permissions_changed', 'channel.access_changed',
                      'member.muted', 'member.unmuted', 'member.banned', 'member.unbanned'));

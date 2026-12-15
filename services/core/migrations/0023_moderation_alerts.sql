-- Alertes de modération (AD-62, AD-63) : une alerte ouverte au plus par message, signalements
-- rattachés sans identité visible, décision tracée.
CREATE TABLE moderation_alerts (
    id              uuid PRIMARY KEY,
    space_id        uuid NOT NULL REFERENCES spaces (id) ON DELETE CASCADE,
    conversation_id uuid NOT NULL,
    message_id      uuid NOT NULL REFERENCES messages (id) ON DELETE CASCADE,
    source          text NOT NULL CHECK (source IN ('report', 'classifier')),
    reason          text NOT NULL CHECK (reason IN ('report', 'score', 'no_verdict')),
    status          text NOT NULL DEFAULT 'open' CHECK (status IN ('open', 'confirmed', 'rejected')),
    opened_at       timestamptz NOT NULL DEFAULT now(),
    decided_at      timestamptz,
    -- Sans clé étrangère : `null` quand le compte du décideur est supprimé.
    decided_by      uuid,
    classes         text[] NOT NULL DEFAULT '{}',
    max_score       real,
    model_version   text,
    CHECK ((reason = 'report') = (source = 'report')),
    CHECK ((status = 'open') = (decided_at IS NULL))
);

CREATE UNIQUE INDEX moderation_alerts_open_message
    ON moderation_alerts (message_id) WHERE status = 'open';
CREATE INDEX moderation_alerts_space_status
    ON moderation_alerts (space_id, status, opened_at);

CREATE TABLE alert_reports (
    alert_id    uuid NOT NULL REFERENCES moderation_alerts (id) ON DELETE CASCADE,
    reporter_id uuid NOT NULL,
    created_at  timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (alert_id, reporter_id)
);

ALTER TABLE audit_log DROP CONSTRAINT audit_log_action_check;
ALTER TABLE audit_log ADD CONSTRAINT audit_log_action_check
    CHECK (action IN ('message.removed', 'member.excluded', 'admin.transferred', 'owner.transferred',
                      'role.created', 'role.updated', 'role.deleted', 'roles.reordered',
                      'member.roles_changed', 'member.permissions_changed',
                      'server.permissions_changed', 'channel.access_changed',
                      'member.muted', 'member.unmuted', 'member.banned', 'member.unbanned',
                      'alert.confirmed', 'alert.rejected'));

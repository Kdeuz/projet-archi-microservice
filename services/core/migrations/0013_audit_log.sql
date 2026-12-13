-- Journal d'audit (AD-42). Aucune clé étrangère : la suppression d'un groupe garde les lignes.
CREATE TABLE audit_log (
    id                 uuid PRIMARY KEY,
    space_id           uuid NOT NULL,
    actor_kind         text NOT NULL CHECK (actor_kind IN ('user')),
    actor_id           uuid NOT NULL,
    action             text NOT NULL CHECK (action IN ('message.removed')),
    target_user_id     uuid,
    target_message_id  uuid,
    details            jsonb NOT NULL DEFAULT '{}',
    created_at         timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX audit_log_space_idx ON audit_log (space_id, created_at);

-- `core` tourne en superutilisateur : les droits ne le bloquent pas, le déclencheur si.
CREATE FUNCTION audit_log_append_only() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    RAISE EXCEPTION 'audit_log is append-only';
END;
$$;
CREATE TRIGGER audit_log_no_delete BEFORE DELETE OR TRUNCATE ON audit_log
    FOR EACH STATEMENT EXECUTE FUNCTION audit_log_append_only();

REVOKE ALL ON audit_log FROM CURRENT_USER;
GRANT SELECT, INSERT, UPDATE ON audit_log TO CURRENT_USER;

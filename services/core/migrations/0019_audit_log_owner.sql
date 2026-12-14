-- Transfert de propriété d'un serveur journalisé (AD-42).
ALTER TABLE audit_log DROP CONSTRAINT audit_log_action_check;
ALTER TABLE audit_log ADD CONSTRAINT audit_log_action_check
    CHECK (action IN ('message.removed', 'member.excluded', 'admin.transferred', 'owner.transferred'));

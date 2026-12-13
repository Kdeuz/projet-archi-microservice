-- Retrait d'un message par l'administrateur du groupe (AD-41).
ALTER TABLE messages DROP CONSTRAINT messages_state_check;
ALTER TABLE messages ADD CONSTRAINT messages_state_check
    CHECK (state IN ('sent', 'edited', 'deleted', 'removed'));
ALTER TABLE messages ADD COLUMN removed_at timestamptz;
ALTER TABLE messages DROP CONSTRAINT messages_deleted_content;
-- INV-7 : le contenu d'un message supprimé ou retiré n'existe plus.
ALTER TABLE messages ADD CONSTRAINT messages_erased_content
    CHECK ((state IN ('deleted', 'removed')) = (content IS NULL));

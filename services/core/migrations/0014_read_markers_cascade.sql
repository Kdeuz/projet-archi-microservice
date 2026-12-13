-- La suppression d'un groupe emporte les positions de lecture de sa conversation (E03-REQ-26).
ALTER TABLE read_markers DROP CONSTRAINT read_markers_conversation_id_fkey;
ALTER TABLE read_markers ADD CONSTRAINT read_markers_conversation_id_fkey
    FOREIGN KEY (conversation_id) REFERENCES conversations (id) ON DELETE CASCADE;

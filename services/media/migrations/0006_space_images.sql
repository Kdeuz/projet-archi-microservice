-- Images d'espace (E03) : `core` signe les billets `space_icon` et `space_background`.
ALTER TABLE files DROP CONSTRAINT files_purpose_check;
ALTER TABLE files ADD CONSTRAINT files_purpose_check
    CHECK (purpose IN ('avatar', 'export', 'space_icon', 'space_background'));

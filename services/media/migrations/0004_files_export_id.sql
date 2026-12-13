-- Un export produit un seul ZIP (AD-28).
CREATE UNIQUE INDEX files_export_id_key ON files (export_id) WHERE purpose = 'export';

-- Billets `upload` déjà servis (AD-10) : survivent à l'effacement de leur fichier jusqu'à `exp`.
CREATE TABLE used_tickets (
    jti        uuid PRIMARY KEY,
    expires_at timestamptz NOT NULL
);

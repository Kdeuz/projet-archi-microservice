-- Une base par service (AD-2). Ne tourne que sur un volume vide ;
-- volume existant : docker compose exec postgres createdb -U messagerie media
CREATE DATABASE media;

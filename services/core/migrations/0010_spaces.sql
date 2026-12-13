-- Espaces, groupes et membres (AD-37). Un groupe est un espace de `kind = 'group'`.
CREATE TABLE spaces (
    id                  uuid PRIMARY KEY,
    kind                text NOT NULL CHECK (kind IN ('group')),
    name                text,
    icon_file_id        uuid,
    background_file_id  uuid,
    created_at          timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE groups (
    space_id    uuid PRIMARY KEY REFERENCES spaces (id) ON DELETE CASCADE,
    admin_id    uuid NOT NULL,
    add_policy  text NOT NULL CHECK (add_policy IN ('admin_only', 'all_members'))
);

CREATE TABLE members (
    space_id   uuid NOT NULL REFERENCES spaces (id) ON DELETE CASCADE,
    user_id    uuid NOT NULL,
    nickname   text,
    joined_at  timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (space_id, user_id)
);
CREATE INDEX members_user_idx ON members (user_id);

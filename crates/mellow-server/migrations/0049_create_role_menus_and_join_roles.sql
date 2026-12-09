-- Role menus in messages and roles given on joining (ADR-0069). A menu goes with its message; an
-- option, or a role given on joining, goes with its role. `granter_user_id` is whose authority
-- gives the roles: the manager who last saved the menu or the join roles. Each take is checked
-- against that member's rank and permissions as they are then.
CREATE TABLE role_menus (
    message_id INTEGER PRIMARY KEY REFERENCES messages (id) ON DELETE CASCADE,
    title TEXT NOT NULL,
    description TEXT NOT NULL,
    -- 0 multiple, 1 single, 2 verification.
    mode INTEGER NOT NULL CHECK (mode IN (0, 1, 2)),
    is_closed INTEGER NOT NULL CHECK (is_closed IN (0, 1)),
    granter_user_id INTEGER NOT NULL REFERENCES users (id),
    revision INTEGER NOT NULL CHECK (revision >= 0)
) STRICT;

CREATE TABLE role_menu_options (
    message_id INTEGER NOT NULL REFERENCES role_menus (message_id) ON DELETE CASCADE,
    role_id INTEGER NOT NULL REFERENCES roles (id) ON DELETE CASCADE,
    -- The manager's order, 0 first.
    position INTEGER NOT NULL CHECK (position BETWEEN 0 AND 19),
    label TEXT NOT NULL,
    emoji TEXT,
    PRIMARY KEY (message_id, role_id)
) STRICT, WITHOUT ROWID;

-- ON DELETE CASCADE from roles looks options up by role.
CREATE INDEX role_menu_options_by_role_id ON role_menu_options (role_id);

CREATE TABLE guild_join_roles (
    guild_id INTEGER NOT NULL REFERENCES guilds (id) ON DELETE CASCADE,
    role_id INTEGER NOT NULL REFERENCES roles (id) ON DELETE CASCADE,
    granter_user_id INTEGER NOT NULL REFERENCES users (id),
    PRIMARY KEY (guild_id, role_id)
) STRICT, WITHOUT ROWID;

CREATE INDEX guild_join_roles_by_role_id ON guild_join_roles (role_id);

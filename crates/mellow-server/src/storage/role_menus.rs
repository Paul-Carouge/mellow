//! Role menus in messages (migration 0049, ADR-0069): the menu, stored with its message, and the
//! member role changes its clicks make. Every change to a menu bumps its `revision` in one short
//! write transaction that reads the result back, as checklists do (ADR-0047).

use std::collections::HashMap;

use mellow_protocol::{
    NewRoleMenu, Permissions, RoleMenu, RoleMenuMode, RoleMenuOption, Snowflake,
};

use super::Database;
use super::guild_roles::member_role_ids;
use super::guilds::{BEGIN_WRITE_TRANSACTION, permissions_to_integer};
use crate::storage::audit_log::{NewAuditEntry, insert_audit_entry};
use crate::storage::messages::{MessageStorageError, json_array_of_ids};
use crate::storage::sqlite_integers::{
    convert_integer, lookup_integer, to_snowflake, to_sqlite_integer,
};

/// The conditions every statement giving or taking back a role without a moderator repeats about
/// the role it names as `roles` (ADR-0069, `is_self_service_role`), with the numbered parameters
/// holding `Permissions::NOT_SELF_ASSIGNABLE` (`$staff`), `Permissions::RANK_COMPARING`
/// (`$everyone_staff`) and `Permissions::SELF_ASSIGNABLE` (`$allowed`): strictly below every staff
/// role (a named role holding a `$staff` bit, or `@everyone` holding a `$everyone_staff` bit),
/// since rank is power, and no channel overwrite allowing it anything beyond self-service. Its own
/// bits are checked against the granter's beside it.
macro_rules! self_service_role_guard {
    ($staff:literal, $everyone_staff:literal, $allowed:literal) => {
        concat!(
            " AND NOT EXISTS (SELECT 1 FROM roles AS staff WHERE staff.guild_id = roles.guild_id \
             AND staff.position <= roles.position AND ((staff.id != staff.guild_id \
             AND (staff.permissions & ",
            $staff,
            ") != 0) OR (staff.id = staff.guild_id AND (staff.permissions & ",
            $everyone_staff,
            ") != 0))) \
             AND NOT EXISTS (SELECT 1 FROM channel_permission_overwrites AS overwrite \
             WHERE overwrite.target_id = roles.id AND overwrite.target_kind = 'role' \
             AND (overwrite.allow & ~",
            $allowed,
            ") != 0)"
        )
    };
}
pub(crate) use self_service_role_guard;

/// The conditions a role menu's statements repeat about its granter, with the numbered
/// parameters holding the guild (`$guild`) and the granter the domain checked (`$granter`): still
/// the menu's (no manager saved it again meanwhile) and still a member.
macro_rules! menu_granter_guard {
    ($guild:literal, $granter:literal) => {
        concat!(
            " AND role_menus.granter_user_id = ",
            $granter,
            " AND EXISTS (SELECT 1 FROM guild_members AS granter WHERE granter.guild_id = ",
            $guild,
            " AND granter.user_id = ",
            $granter,
            ")"
        )
    };
}

/// The bits `self_service_role_guard!` binds, in its order.
#[derive(Debug, Clone, Copy)]
pub(crate) struct SelfServiceGuardBits {
    pub(crate) staff: i64,
    pub(crate) everyone_staff: i64,
    pub(crate) allowed: i64,
}

pub(crate) fn self_service_guard_bits() -> SelfServiceGuardBits {
    SelfServiceGuardBits {
        staff: permissions_to_integer(Permissions::NOT_SELF_ASSIGNABLE),
        everyone_staff: permissions_to_integer(Permissions::RANK_COMPARING),
        allowed: permissions_to_integer(Permissions::SELF_ASSIGNABLE),
    }
}

/// A role menu to store with its message, validated and allowed by the domain.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NewStoredRoleMenu {
    pub(crate) menu: NewRoleMenu,
    /// Whose authority gives its roles: the manager sending it.
    pub(crate) granter_id: Snowflake,
    /// The `RoleMenuCreate` entry, written with the message, which becomes its target.
    pub(crate) audit: NewAuditEntry,
}

/// A stored menu with whose authority gives its roles.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct StoredRoleMenu {
    pub(crate) menu: RoleMenu,
    pub(crate) granter_id: Snowflake,
}

/// What a take or a give-back did to the member's roles.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum MenuRoleOutcome {
    /// Written: the member's roles afterwards, without `@everyone`.
    Changed(Vec<Snowflake>),
    /// Already so: nothing written.
    Unchanged(Vec<Snowflake>),
    /// Not written: the user is no longer a member, the menu closed or lost the role meanwhile,
    /// or the role now carries a permission its granter may not hand out.
    Refused,
}

const fn mode_to_integer(mode: RoleMenuMode) -> i64 {
    match mode {
        RoleMenuMode::Multiple => 0,
        RoleMenuMode::Single => 1,
        RoleMenuMode::Verification => 2,
        // Refused by `validated_role_menu`; the table's CHECK refuses it too.
        RoleMenuMode::Unknown => 3,
    }
}

/// The migration's CHECK allows nothing else.
const fn mode_from_integer(value: i64) -> RoleMenuMode {
    match value {
        1 => RoleMenuMode::Single,
        2 => RoleMenuMode::Verification,
        _ => RoleMenuMode::Multiple,
    }
}

/// Stores the message's role menu and its audit entry, inside the transaction that stores the
/// message.
///
/// # Errors
/// Fails on database errors.
pub(crate) async fn insert_role_menu(
    connection: &mut sqlx::SqliteConnection,
    message_id: Snowflake,
    new_menu: &NewStoredRoleMenu,
) -> Result<(), MessageStorageError> {
    let message = to_sqlite_integer(message_id.raw())?;
    sqlx::query(
        "INSERT INTO role_menus (message_id, title, description, mode, is_closed, \
         granter_user_id, revision) VALUES (?, ?, ?, ?, 0, ?, 0)",
    )
    .bind(message)
    .bind(&new_menu.menu.title)
    .bind(&new_menu.menu.description)
    .bind(mode_to_integer(new_menu.menu.mode))
    .bind(to_sqlite_integer(new_menu.granter_id.raw())?)
    .execute(&mut *connection)
    .await?;
    insert_options(connection, message, &new_menu.menu.options).await?;
    let audit = NewAuditEntry {
        target_id: Some(message_id),
        ..new_menu.audit.clone()
    };
    insert_audit_entry(connection, &audit).await?;
    Ok(())
}

async fn insert_options(
    connection: &mut sqlx::SqliteConnection,
    message: i64,
    options: &[RoleMenuOption],
) -> Result<(), MessageStorageError> {
    for (position, option) in options.iter().enumerate() {
        // Only a role of the message's own guild, still there: one deleted since the domain
        // checked it refuses the write instead of failing on the foreign key.
        let inserted = sqlx::query(
            "INSERT INTO role_menu_options (message_id, role_id, position, label, emoji) \
             SELECT ?1, roles.id, ?3, ?4, ?5 FROM roles WHERE roles.id = ?2 \
             AND roles.id != roles.guild_id AND roles.guild_id = (SELECT channels.guild_id \
             FROM messages JOIN channels ON channels.id = messages.channel_id \
             WHERE messages.id = ?1)",
        )
        .bind(message)
        .bind(to_sqlite_integer(option.role_id.raw())?)
        .bind(convert_integer::<_, i64>(position)?)
        .bind(&option.label)
        .bind(option.emoji.as_deref())
        .execute(&mut *connection)
        .await?
        .rows_affected();
        if inserted == 0 {
            return Err(MessageStorageError::RoleMenuRoleGone);
        }
    }
    Ok(())
}

/// Message id, title, description, mode, closed, granter, revision.
type MenuRow = (i64, String, String, i64, bool, i64, i64);

/// The role menus of the messages in the JSON array `ids`, options in their order: two queries.
///
/// # Errors
/// Fails on database errors.
pub(crate) async fn role_menus_of(
    connection: &mut sqlx::SqliteConnection,
    ids: &str,
) -> Result<HashMap<Snowflake, StoredRoleMenu>, MessageStorageError> {
    let rows: Vec<MenuRow> = sqlx::query_as(
        "SELECT message_id, title, description, mode, is_closed, granter_user_id, revision \
         FROM role_menus WHERE message_id IN (SELECT value FROM json_each(?))",
    )
    .bind(ids)
    .fetch_all(&mut *connection)
    .await?;
    if rows.is_empty() {
        return Ok(HashMap::new());
    }
    let mut menus = HashMap::with_capacity(rows.len());
    for (message_id, title, description, mode, is_closed, granter, revision) in rows {
        menus.insert(
            to_snowflake(message_id)?,
            StoredRoleMenu {
                menu: RoleMenu {
                    title,
                    description,
                    mode: mode_from_integer(mode),
                    options: Vec::new(),
                    is_closed,
                    revision: convert_integer(revision)?,
                },
                granter_id: to_snowflake(granter)?,
            },
        );
    }
    let options: Vec<(i64, i64, String, Option<String>)> = sqlx::query_as(
        "SELECT message_id, role_id, label, emoji FROM role_menu_options \
         WHERE message_id IN (SELECT value FROM json_each(?)) ORDER BY message_id, position",
    )
    .bind(ids)
    .fetch_all(&mut *connection)
    .await?;
    for (message_id, role_id, label, emoji) in options {
        if let Some(stored) = menus.get_mut(&to_snowflake(message_id)?) {
            stored.menu.options.push(RoleMenuOption {
                role_id: to_snowflake(role_id)?,
                label,
                emoji,
            });
        }
    }
    Ok(menus)
}

/// The message's role menu, `None` if it has none.
///
/// # Errors
/// Fails on database errors.
pub(crate) async fn find_role_menu(
    database: &Database,
    message_id: Snowflake,
) -> Result<Option<StoredRoleMenu>, MessageStorageError> {
    let mut connection = database.readers().acquire().await?;
    Ok(
        role_menus_of(&mut connection, &json_array_of_ids(&[message_id]))
            .await?
            .remove(&message_id),
    )
}

/// Replaces the message's menu (its texts, mode and options; open or closed stays), records
/// `granter_id` as whose authority gives its roles from now on and bumps its revision. `None`
/// when the message has no menu.
///
/// # Errors
/// Fails on database errors. Nothing is written then.
pub(crate) async fn replace_role_menu(
    database: &Database,
    message_id: Snowflake,
    menu: &NewRoleMenu,
    granter_id: Snowflake,
    audit: &NewAuditEntry,
) -> Result<Option<RoleMenu>, MessageStorageError> {
    let message = to_sqlite_integer(message_id.raw())?;
    let mut transaction = database
        .writer()
        .begin_with(BEGIN_WRITE_TRANSACTION)
        .await?;
    let updated = sqlx::query(
        "UPDATE role_menus SET title = ?, description = ?, mode = ?, granter_user_id = ?, \
         revision = revision + 1 WHERE message_id = ?",
    )
    .bind(&menu.title)
    .bind(&menu.description)
    .bind(mode_to_integer(menu.mode))
    .bind(to_sqlite_integer(granter_id.raw())?)
    .bind(message)
    .execute(&mut *transaction)
    .await?
    .rows_affected();
    if updated == 0 {
        return Ok(None);
    }
    sqlx::query("DELETE FROM role_menu_options WHERE message_id = ?")
        .bind(message)
        .execute(&mut *transaction)
        .await?;
    insert_options(&mut transaction, message, &menu.options).await?;
    insert_audit_entry(&mut transaction, audit).await?;
    let stored = role_menus_of(&mut transaction, &json_array_of_ids(&[message_id]))
        .await?
        .remove(&message_id);
    transaction.commit().await?;
    Ok(stored.map(|stored| stored.menu))
}

/// Closes (`is_closed`) or opens the message's menu again, opening it on `new_granter_id`'s
/// authority when given. `Some((menu, true))` when it changed,
/// with a new revision and the audit entry; `Some((menu, false))` when it already was so; `None`
/// when the message has no menu.
///
/// # Errors
/// Fails on database errors. Nothing is written then.
pub(crate) async fn set_role_menu_closed(
    database: &Database,
    message_id: Snowflake,
    is_closed: bool,
    new_granter_id: Option<Snowflake>,
    audit: &NewAuditEntry,
) -> Result<Option<(RoleMenu, bool)>, MessageStorageError> {
    let message = to_sqlite_integer(message_id.raw())?;
    let new_granter = new_granter_id
        .map(|granter_id| to_sqlite_integer(granter_id.raw()))
        .transpose()?;
    let mut transaction = database
        .writer()
        .begin_with(BEGIN_WRITE_TRANSACTION)
        .await?;
    let has_changed = sqlx::query(
        "UPDATE role_menus SET is_closed = ?1, revision = revision + 1, \
         granter_user_id = COALESCE(?3, granter_user_id) WHERE message_id = ?2 AND is_closed != ?1",
    )
    .bind(is_closed)
    .bind(message)
    .bind(new_granter)
    .execute(&mut *transaction)
    .await?
    .rows_affected()
        > 0;
    if has_changed {
        insert_audit_entry(&mut transaction, audit).await?;
    }
    let stored = role_menus_of(&mut transaction, &json_array_of_ids(&[message_id]))
        .await?
        .remove(&message_id);
    transaction.commit().await?;
    Ok(stored.map(|stored| (stored.menu, has_changed)))
}

/// Gives `role_id` to a member from the menu of `message_id`, and in a single-choice menu takes
/// back its other roles, in one write transaction. The statements check again that the menu is
/// open, still given on `granter_id`'s authority (a member), offers the role, and that each role
/// given or taken back carries only
/// `assignable_permissions` (the granter's, `RoleManager::self_assignable_permissions`), so a
/// change committed meanwhile cannot slip through.
///
/// # Errors
/// Fails on database errors. Nothing is written then.
pub(crate) async fn take_menu_role(
    database: &Database,
    guild_id: Snowflake,
    user_id: Snowflake,
    message_id: Snowflake,
    role_id: Snowflake,
    granter_id: Snowflake,
    assignable_permissions: Permissions,
) -> Result<MenuRoleOutcome, MessageStorageError> {
    let (Some(guild), Some(user), Some(message), Some(role), Some(granter)) = (
        lookup_integer(guild_id),
        lookup_integer(user_id),
        lookup_integer(message_id),
        lookup_integer(role_id),
        lookup_integer(granter_id),
    ) else {
        return Ok(MenuRoleOutcome::Refused);
    };
    let assignable = permissions_to_integer(assignable_permissions);
    let mut transaction = database
        .writer()
        .begin_with(BEGIN_WRITE_TRANSACTION)
        .await?;
    let bits = self_service_guard_bits();
    let inserted = sqlx::query(concat!(
        "INSERT OR IGNORE INTO member_roles (guild_id, user_id, role_id) \
         SELECT guild_members.guild_id, guild_members.user_id, roles.id \
         FROM guild_members JOIN roles ON roles.guild_id = guild_members.guild_id \
         WHERE guild_members.guild_id = ?1 AND guild_members.user_id = ?2 AND roles.id = ?4 \
         AND roles.id != roles.guild_id AND (roles.permissions & ~?5) = 0 \
         AND EXISTS (SELECT 1 FROM role_menu_options JOIN role_menus \
         ON role_menus.message_id = role_menu_options.message_id \
         WHERE role_menu_options.message_id = ?3 AND role_menu_options.role_id = ?4 \
         AND role_menus.is_closed = 0",
        menu_granter_guard!("?1", "?9"),
        ")",
        self_service_role_guard!("?6", "?8", "?7")
    ))
    .bind(guild)
    .bind(user)
    .bind(message)
    .bind(role)
    .bind(assignable)
    .bind(bits.staff)
    .bind(bits.allowed)
    .bind(bits.everyone_staff)
    .bind(granter)
    .execute(&mut *transaction)
    .await?
    .rows_affected();
    let is_held: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM member_roles WHERE guild_id = ? AND user_id = ? \
         AND role_id = ?)",
    )
    .bind(guild)
    .bind(user)
    .bind(role)
    .fetch_one(&mut *transaction)
    .await?;
    if !is_held {
        return Ok(MenuRoleOutcome::Refused);
    }
    // Also when the role was held already: a menu turned single-choice leaves several held.
    let removed = sqlx::query(concat!(
        "DELETE FROM member_roles WHERE guild_id = ?1 AND user_id = ?2 AND role_id != ?4 \
         AND role_id IN (SELECT role_menu_options.role_id FROM role_menu_options \
         JOIN role_menus ON role_menus.message_id = role_menu_options.message_id \
         JOIN roles ON roles.id = role_menu_options.role_id \
         WHERE role_menu_options.message_id = ?3 AND role_menus.mode = 1 \
         AND role_menus.is_closed = 0 AND (roles.permissions & ~?5) = 0",
        menu_granter_guard!("?1", "?9"),
        self_service_role_guard!("?6", "?8", "?7"),
        ")"
    ))
    .bind(guild)
    .bind(user)
    .bind(message)
    .bind(role)
    .bind(assignable)
    .bind(bits.staff)
    .bind(bits.allowed)
    .bind(bits.everyone_staff)
    .bind(granter)
    .execute(&mut *transaction)
    .await?
    .rows_affected();
    transaction.commit().await?;
    let role_ids = member_role_ids(database, guild_id, user_id).await?;
    Ok(if inserted + removed > 0 {
        MenuRoleOutcome::Changed(role_ids)
    } else {
        MenuRoleOutcome::Unchanged(role_ids)
    })
}

/// Takes `role_id` back from a member through the menu of `message_id`, checking in the same
/// statement that the menu is open, offers the role, is not a verification menu and that the
/// role carries only `assignable_permissions`.
///
/// # Errors
/// Fails on database errors. Nothing is written then.
pub(crate) async fn give_back_menu_role(
    database: &Database,
    guild_id: Snowflake,
    user_id: Snowflake,
    message_id: Snowflake,
    role_id: Snowflake,
    granter_id: Snowflake,
    assignable_permissions: Permissions,
) -> Result<MenuRoleOutcome, MessageStorageError> {
    let (Some(guild), Some(user), Some(message), Some(role), Some(granter)) = (
        lookup_integer(guild_id),
        lookup_integer(user_id),
        lookup_integer(message_id),
        lookup_integer(role_id),
        lookup_integer(granter_id),
    ) else {
        return Ok(MenuRoleOutcome::Refused);
    };
    let bits = self_service_guard_bits();
    let removed = sqlx::query(concat!(
        "DELETE FROM member_roles WHERE guild_id = ?1 AND user_id = ?2 AND role_id = ?4 \
         AND EXISTS (SELECT 1 FROM role_menu_options JOIN role_menus \
         ON role_menus.message_id = role_menu_options.message_id \
         JOIN roles ON roles.id = role_menu_options.role_id \
         WHERE role_menu_options.message_id = ?3 AND role_menu_options.role_id = ?4 \
         AND role_menus.is_closed = 0 AND role_menus.mode != 2 \
         AND (roles.permissions & ~?5) = 0",
        menu_granter_guard!("?1", "?9"),
        self_service_role_guard!("?6", "?8", "?7"),
        ")"
    ))
    .bind(guild)
    .bind(user)
    .bind(message)
    .bind(role)
    .bind(permissions_to_integer(assignable_permissions))
    .bind(bits.staff)
    .bind(bits.allowed)
    .bind(bits.everyone_staff)
    .bind(granter)
    .execute(database.writer())
    .await?
    .rows_affected();
    let role_ids = member_role_ids(database, guild_id, user_id).await?;
    Ok(if removed > 0 {
        MenuRoleOutcome::Changed(role_ids)
    } else {
        MenuRoleOutcome::Unchanged(role_ids)
    })
}

#[cfg(test)]
mod tests {
    use mellow_protocol::{NewRoleMenu, Permissions, RoleMenuMode, RoleMenuOption, Snowflake};

    use super::*;
    use crate::domain::accounts::tests::migrated_database;
    use crate::storage::guild_invites::{JoinOutcome, JoinRoleGrant, join_with_invite};

    const GUILD: Snowflake = Snowflake::from_raw(10);
    const MEMBER: Snowflake = Snowflake::from_raw(1);
    /// The owner, who sent both menus and chose the join roles.
    const GRANTER: Snowflake = Snowflake::from_raw(2);
    const NEWCOMER: Snowflake = Snowflake::from_raw(3);
    const MENU: Snowflake = Snowflake::from_raw(30);
    const SINGLE_MENU: Snowflake = Snowflake::from_raw(31);
    /// Carries `STREAM`, at position 1.
    const STREAMERS: Snowflake = Snowflake::from_raw(12);
    /// Nothing of its own, at position 2, with an overwrite that moderates #general.
    const MODERATES_A_CHANNEL: Snowflake = Snowflake::from_raw(13);
    /// Nothing of its own, at position 3, below the staff role.
    const PLAIN: Snowflake = Snowflake::from_raw(15);
    /// Nothing of its own, at position 5, above the staff role (position 4).
    const ABOVE_STAFF: Snowflake = Snowflake::from_raw(14);

    /// A guild with a staff role (`MANAGE_MESSAGES`, position 4), the roles above, a member, an
    /// invite and two open menus offering every role.
    async fn guild() -> (tempfile::TempDir, Database) {
        let (directory, database) = migrated_database().await;
        sqlx::raw_sql(
            "INSERT INTO users (id, username, display_name, email, password_hash, \
             created_at_unix_milliseconds) VALUES (1, 'ada', 'Ada', 'ada@example.org', 'x', 0), \
             (2, 'bob', 'Bob', 'bob@example.org', 'x', 0), \
             (3, 'cy', 'Cy', 'cy@example.org', 'x', 0); \
             INSERT INTO guilds (id, name, owner_id, created_at_unix_milliseconds) \
             VALUES (10, 'Club', 2, 0); \
             INSERT INTO roles (id, guild_id, name, permissions, position) VALUES \
             (10, 10, '@everyone', 0, 0), (12, 10, 'Streamers', 2097152, 1), \
             (13, 10, 'Channel mods', 0, 2), (15, 10, 'Plain', 0, 3), \
             (11, 10, 'Staff', 64, 4), (14, 10, 'Above staff', 0, 5); \
             INSERT INTO guild_members (guild_id, user_id, joined_at_unix_milliseconds) \
             VALUES (10, 1, 0), (10, 2, 0); \
             INSERT INTO channels (id, guild_id, kind, name, position) \
             VALUES (20, 10, 'text', 'general', 0); \
             INSERT INTO channel_permission_overwrites (channel_id, target_id, target_kind, allow, deny) \
             VALUES (20, 13, 'role', 64, 0); \
             INSERT INTO invites (code, guild_id, creator_id, created_at_unix_milliseconds) \
             VALUES ('join', 10, 2, 0); \
             INSERT INTO messages (id, channel_id, author_id, content) \
             VALUES (30, 20, 2, ''), (31, 20, 2, ''); \
             INSERT INTO role_menus (message_id, title, description, mode, is_closed, \
             granter_user_id, revision) VALUES (30, 'All', '', 0, 0, 2, 0), \
             (31, 'One', '', 1, 0, 2, 0); \
             INSERT INTO role_menu_options (message_id, role_id, position, label) VALUES \
             (30, 12, 0, 'a'), (30, 13, 1, 'b'), (30, 15, 2, 'c'), (30, 14, 3, 'd'), \
             (31, 12, 0, 'a'), (31, 15, 1, 'c');              INSERT INTO guild_join_roles (guild_id, role_id, granter_user_id)              VALUES (10, 12, 2), (10, 13, 2), (10, 14, 2), (10, 15, 2);",
        )
        .execute(database.writer())
        .await
        .unwrap();
        (directory, database)
    }

    fn grant(role_id: Snowflake, assignable_permissions: Permissions) -> JoinRoleGrant {
        JoinRoleGrant {
            role_id,
            granter_id: GRANTER,
            assignable_permissions,
        }
    }

    fn without_stream() -> Permissions {
        Permissions::SELF_ASSIGNABLE.difference(Permissions::STREAM)
    }

    #[tokio::test]
    async fn every_statement_that_gives_a_role_checks_bits_overwrites_and_rank_again() {
        let (_directory, database) = guild().await;
        let take = |role_id, assignable| {
            take_menu_role(&database, GUILD, MEMBER, MENU, role_id, GRANTER, assignable)
        };
        let lacking_the_bit = take(STREAMERS, without_stream()).await.unwrap();
        let moderating_overwrite = take(MODERATES_A_CHANNEL, Permissions::SELF_ASSIGNABLE)
            .await
            .unwrap();
        let above_staff = take(ABOVE_STAFF, Permissions::SELF_ASSIGNABLE)
            .await
            .unwrap();
        let plain = take(PLAIN, Permissions::SELF_ASSIGNABLE).await.unwrap();
        // Held from before (a moderator gave it): neither given back nor taken by a single-choice
        // take, since the granter may no longer hand it out.
        sqlx::query("INSERT INTO member_roles (guild_id, user_id, role_id) VALUES (10, 1, 12)")
            .execute(database.writer())
            .await
            .unwrap();
        let give_back = give_back_menu_role(
            &database,
            GUILD,
            MEMBER,
            MENU,
            STREAMERS,
            GRANTER,
            without_stream(),
        )
        .await
        .unwrap();
        let single = take_menu_role(
            &database,
            GUILD,
            MEMBER,
            SINGLE_MENU,
            PLAIN,
            GRANTER,
            without_stream(),
        )
        .await
        .unwrap();
        let joined = join_with_invite(
            &database,
            "join",
            NEWCOMER,
            &[
                grant(STREAMERS, without_stream()),
                grant(MODERATES_A_CHANNEL, Permissions::SELF_ASSIGNABLE),
                grant(ABOVE_STAFF, Permissions::SELF_ASSIGNABLE),
                grant(PLAIN, Permissions::SELF_ASSIGNABLE),
            ],
            0,
        )
        .await
        .unwrap();
        let newcomer_roles = member_role_ids(&database, GUILD, NEWCOMER).await.unwrap();
        database.close().await;

        assert_eq!(lacking_the_bit, MenuRoleOutcome::Refused);
        assert_eq!(moderating_overwrite, MenuRoleOutcome::Refused);
        assert_eq!(above_staff, MenuRoleOutcome::Refused, "rank is power");
        assert_eq!(plain, MenuRoleOutcome::Changed(vec![PLAIN]));
        assert_eq!(
            give_back,
            MenuRoleOutcome::Unchanged(vec![STREAMERS, PLAIN])
        );
        assert_eq!(single, MenuRoleOutcome::Unchanged(vec![STREAMERS, PLAIN]));
        assert!(matches!(
            joined,
            JoinOutcome::Joined {
                is_new_member: true,
                ..
            }
        ));
        assert_eq!(newcomer_roles, [PLAIN]);
    }

    #[tokio::test]
    async fn when_everyone_may_kick_no_statement_gives_a_role_of_any_rank() {
        let (_directory, database) = guild().await;
        sqlx::query("UPDATE roles SET permissions = 2048 WHERE id = 10")
            .execute(database.writer())
            .await
            .unwrap();
        let take = take_menu_role(
            &database,
            GUILD,
            MEMBER,
            MENU,
            PLAIN,
            GRANTER,
            Permissions::SELF_ASSIGNABLE,
        )
        .await
        .unwrap();
        join_with_invite(
            &database,
            "join",
            NEWCOMER,
            &[grant(PLAIN, Permissions::SELF_ASSIGNABLE)],
            0,
        )
        .await
        .unwrap();
        let newcomer_roles = member_role_ids(&database, GUILD, NEWCOMER).await.unwrap();
        // Mass mentions compare no rank: @everyone holding them leaves self-service alone.
        sqlx::query("UPDATE roles SET permissions = 32 WHERE id = 10")
            .execute(database.writer())
            .await
            .unwrap();
        let with_mentions = take_menu_role(
            &database,
            GUILD,
            MEMBER,
            MENU,
            PLAIN,
            GRANTER,
            Permissions::SELF_ASSIGNABLE,
        )
        .await
        .unwrap();
        database.close().await;

        assert_eq!(
            take,
            MenuRoleOutcome::Refused,
            "rank 3 would outrank rank 0"
        );
        assert_eq!(newcomer_roles, []);
        assert_eq!(with_mentions, MenuRoleOutcome::Changed(vec![PLAIN]));
    }

    #[tokio::test]
    async fn every_statement_checks_the_granter_is_still_the_menus_and_a_member() {
        let (_directory, database) = guild().await;
        let someone_else = take_menu_role(
            &database,
            GUILD,
            MEMBER,
            MENU,
            PLAIN,
            MEMBER,
            Permissions::SELF_ASSIGNABLE,
        )
        .await
        .unwrap();
        sqlx::query("DELETE FROM guild_members WHERE guild_id = 10 AND user_id = 2")
            .execute(database.writer())
            .await
            .unwrap();
        let granter_left = take_menu_role(
            &database,
            GUILD,
            MEMBER,
            MENU,
            PLAIN,
            GRANTER,
            Permissions::SELF_ASSIGNABLE,
        )
        .await
        .unwrap();
        join_with_invite(
            &database,
            "join",
            NEWCOMER,
            &[grant(PLAIN, Permissions::SELF_ASSIGNABLE)],
            0,
        )
        .await
        .unwrap();
        let newcomer_roles = member_role_ids(&database, GUILD, NEWCOMER).await.unwrap();
        database.close().await;

        assert_eq!(someone_else, MenuRoleOutcome::Refused, "re-saved meanwhile");
        assert_eq!(granter_left, MenuRoleOutcome::Refused);
        assert_eq!(newcomer_roles, []);
    }

    #[tokio::test]
    async fn a_menu_naming_a_role_deleted_meanwhile_is_refused_without_an_internal_error() {
        let (_directory, database) = guild().await;
        sqlx::query(
            "INSERT INTO messages (id, channel_id, author_id, content) VALUES (32, 20, 2, '')",
        )
        .execute(database.writer())
        .await
        .unwrap();
        let mut connection = database.writer().acquire().await.unwrap();
        let stored = insert_role_menu(
            &mut connection,
            Snowflake::from_raw(32),
            &NewStoredRoleMenu {
                menu: NewRoleMenu {
                    title: "Gone".into(),
                    description: String::new(),
                    mode: RoleMenuMode::Multiple,
                    options: vec![RoleMenuOption {
                        role_id: Snowflake::from_raw(99),
                        label: "Gone".into(),
                        emoji: None,
                    }],
                },
                granter_id: Snowflake::from_raw(2),
                audit: NewAuditEntry {
                    id: Snowflake::from_raw(500),
                    guild_id: GUILD,
                    actor_id: Snowflake::from_raw(2),
                    action: mellow_protocol::AuditAction::RoleMenuCreate,
                    target_id: None,
                    context_id: None,
                    channel_id: None,
                    reason: String::new(),
                    changes: Vec::new(),
                },
            },
        )
        .await;
        drop(connection);
        database.close().await;

        assert!(
            matches!(stored, Err(MessageStorageError::RoleMenuRoleGone)),
            "{stored:?}"
        );
    }
}

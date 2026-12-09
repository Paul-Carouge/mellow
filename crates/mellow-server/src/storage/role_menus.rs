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
        sqlx::query(
            "INSERT INTO role_menu_options (message_id, role_id, position, label, emoji) \
             VALUES (?, ?, ?, ?, ?)",
        )
        .bind(message)
        .bind(to_sqlite_integer(option.role_id.raw())?)
        .bind(convert_integer::<_, i64>(position)?)
        .bind(&option.label)
        .bind(option.emoji.as_deref())
        .execute(&mut *connection)
        .await?;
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

/// Closes (`is_closed`) or opens the message's menu again. `Some((menu, true))` when it changed,
/// with a new revision and the audit entry; `Some((menu, false))` when it already was so; `None`
/// when the message has no menu.
///
/// # Errors
/// Fails on database errors. Nothing is written then.
pub(crate) async fn set_role_menu_closed(
    database: &Database,
    message_id: Snowflake,
    is_closed: bool,
    audit: &NewAuditEntry,
) -> Result<Option<(RoleMenu, bool)>, MessageStorageError> {
    let message = to_sqlite_integer(message_id.raw())?;
    let mut transaction = database
        .writer()
        .begin_with(BEGIN_WRITE_TRANSACTION)
        .await?;
    let has_changed = sqlx::query(
        "UPDATE role_menus SET is_closed = ?, revision = revision + 1 \
         WHERE message_id = ? AND is_closed != ?",
    )
    .bind(is_closed)
    .bind(message)
    .bind(is_closed)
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
/// open and offers the role, and that each role given or taken back carries only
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
    assignable_permissions: Permissions,
) -> Result<MenuRoleOutcome, MessageStorageError> {
    let (Some(guild), Some(user), Some(message), Some(role)) = (
        lookup_integer(guild_id),
        lookup_integer(user_id),
        lookup_integer(message_id),
        lookup_integer(role_id),
    ) else {
        return Ok(MenuRoleOutcome::Refused);
    };
    let assignable = permissions_to_integer(assignable_permissions);
    let mut transaction = database
        .writer()
        .begin_with(BEGIN_WRITE_TRANSACTION)
        .await?;
    let inserted = sqlx::query(
        "INSERT OR IGNORE INTO member_roles (guild_id, user_id, role_id) \
         SELECT guild_members.guild_id, guild_members.user_id, roles.id \
         FROM guild_members JOIN roles ON roles.guild_id = guild_members.guild_id \
         WHERE guild_members.guild_id = ?1 AND guild_members.user_id = ?2 AND roles.id = ?4 \
         AND roles.id != roles.guild_id AND (roles.permissions & ~?5) = 0 \
         AND EXISTS (SELECT 1 FROM role_menu_options JOIN role_menus \
         ON role_menus.message_id = role_menu_options.message_id \
         WHERE role_menu_options.message_id = ?3 AND role_menu_options.role_id = ?4 \
         AND role_menus.is_closed = 0)",
    )
    .bind(guild)
    .bind(user)
    .bind(message)
    .bind(role)
    .bind(assignable)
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
    let removed = sqlx::query(
        "DELETE FROM member_roles WHERE guild_id = ?1 AND user_id = ?2 AND role_id != ?4 \
         AND role_id IN (SELECT role_menu_options.role_id FROM role_menu_options \
         JOIN role_menus ON role_menus.message_id = role_menu_options.message_id \
         JOIN roles ON roles.id = role_menu_options.role_id \
         WHERE role_menu_options.message_id = ?3 AND role_menus.mode = 1 \
         AND role_menus.is_closed = 0 AND (roles.permissions & ~?5) = 0)",
    )
    .bind(guild)
    .bind(user)
    .bind(message)
    .bind(role)
    .bind(assignable)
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
    assignable_permissions: Permissions,
) -> Result<MenuRoleOutcome, MessageStorageError> {
    let (Some(guild), Some(user), Some(message), Some(role)) = (
        lookup_integer(guild_id),
        lookup_integer(user_id),
        lookup_integer(message_id),
        lookup_integer(role_id),
    ) else {
        return Ok(MenuRoleOutcome::Refused);
    };
    let removed = sqlx::query(
        "DELETE FROM member_roles WHERE guild_id = ?1 AND user_id = ?2 AND role_id = ?4 \
         AND EXISTS (SELECT 1 FROM role_menu_options JOIN role_menus \
         ON role_menus.message_id = role_menu_options.message_id \
         JOIN roles ON roles.id = role_menu_options.role_id \
         WHERE role_menu_options.message_id = ?3 AND role_menu_options.role_id = ?4 \
         AND role_menus.is_closed = 0 AND role_menus.mode != 2 \
         AND (roles.permissions & ~?5) = 0)",
    )
    .bind(guild)
    .bind(user)
    .bind(message)
    .bind(role)
    .bind(permissions_to_integer(assignable_permissions))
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

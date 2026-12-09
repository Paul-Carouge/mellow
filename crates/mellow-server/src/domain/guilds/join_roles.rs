//! Roles given without a moderator (ADR-0069): the roles every new member gets, and the checks a
//! role menu's roles go through. Who may give what is decided by
//! `RoleManager::can_grant_without_moderation`.

use std::collections::{HashMap, HashSet};

use mellow_protocol::{AuditAction, JoinRoles, MAXIMUM_JOIN_ROLES, Permissions, Role, Snowflake};

use super::audience::AffectedMembers;
use super::{GuildError, Guilds};
use crate::domain::guild_rules::GuildRuleViolation;
use crate::domain::permissions::RoleManager;
use crate::storage::guild_roles as role_storage;
use crate::storage::guilds as guild_storage;

impl Guilds {
    /// The member as a role manager, with the guild's roles; `None` once they left.
    async fn role_manager_with_roles(
        &self,
        user_id: Snowflake,
        guild_id: Snowflake,
    ) -> Result<Option<(RoleManager, Vec<Role>)>, GuildError> {
        let Some(membership) =
            guild_storage::find_membership(&self.database, guild_id, user_id).await?
        else {
            return Ok(None);
        };
        let manager = RoleManager::new(user_id, membership.owner_id, &membership.member_roles);
        let roles = role_storage::list_roles(&self.database, guild_id).await?;
        Ok(Some((manager, roles)))
    }

    /// Checks `user_id` may let members take each of `role_ids` without a moderator: `NotFound`
    /// for non-members and roles of other guilds, `MissingPermissions` for a role they may not
    /// hand out (`RoleManager::can_grant_without_moderation`).
    pub(crate) async fn require_grantable_roles(
        &self,
        user_id: Snowflake,
        guild_id: Snowflake,
        role_ids: &[Snowflake],
    ) -> Result<(), GuildError> {
        let (manager, roles) = self
            .role_manager_with_roles(user_id, guild_id)
            .await?
            .ok_or(GuildError::NotFound)?;
        if !manager.permissions.contains(Permissions::MANAGE_ROLES) {
            return Err(GuildError::MissingPermissions);
        }
        for role_id in role_ids {
            let role = roles
                .iter()
                .find(|role| role.id == *role_id)
                .ok_or(GuildError::NotFound)?;
            if !manager.can_grant_without_moderation(role, guild_id) {
                return Err(GuildError::MissingPermissions);
            }
        }
        Ok(())
    }

    /// What a role given on `granter_id`'s authority may carry, if they may still hand `role_id`
    /// out without a moderator (they may have left, lost a permission or rank, or the role may
    /// have changed); `None` otherwise.
    pub(crate) async fn self_assignable_permissions(
        &self,
        granter_id: Snowflake,
        guild_id: Snowflake,
        role_id: Snowflake,
    ) -> Result<Option<Permissions>, GuildError> {
        let Some((manager, roles)) = self.role_manager_with_roles(granter_id, guild_id).await?
        else {
            return Ok(None);
        };
        Ok(roles
            .iter()
            .find(|role| role.id == role_id)
            .filter(|role| manager.can_grant_without_moderation(role, guild_id))
            .map(|_| manager.self_assignable_permissions()))
    }

    /// Tells the guild a member's roles changed, and updates what they may see.
    pub(crate) async fn announce_member_roles(
        &self,
        guild_id: Snowflake,
        user_id: Snowflake,
        role_ids: Vec<Snowflake>,
    ) {
        self.publish_member_roles(guild_id, user_id, role_ids);
        self.resynchronize(guild_id, AffectedMembers::Some(HashSet::from([user_id])))
            .await;
    }

    /// Needs `MANAGE_ROLES`.
    pub(crate) async fn join_roles(
        &self,
        user_id: Snowflake,
        guild_id: Snowflake,
    ) -> Result<JoinRoles, GuildError> {
        let manager = self.role_manager(user_id, guild_id).await?;
        if !manager.permissions.contains(Permissions::MANAGE_ROLES) {
            return Err(GuildError::MissingPermissions);
        }
        Ok(JoinRoles {
            role_ids: role_storage::join_roles(&self.database, guild_id)
                .await?
                .into_iter()
                .map(|(role_id, _)| role_id)
                .collect(),
        })
    }

    /// Replaces the roles new members get; needs `MANAGE_ROLES` and each role must be one the
    /// manager may hand out without a moderator. They are then given on this manager's authority.
    pub(crate) async fn set_join_roles(
        &self,
        user_id: Snowflake,
        guild_id: Snowflake,
        request: JoinRoles,
    ) -> Result<JoinRoles, GuildError> {
        let distinct: HashSet<Snowflake> = request.role_ids.iter().copied().collect();
        if request.role_ids.len() > MAXIMUM_JOIN_ROLES
            || distinct.len() != request.role_ids.len()
            || distinct.contains(&guild_id)
        {
            return Err(GuildRuleViolation::JoinRoles.into());
        }
        self.require_grantable_roles(user_id, guild_id, &request.role_ids)
            .await?;
        let audit =
            self.audit_entry(guild_id, user_id, AuditAction::JoinRolesUpdate, None, None)?;
        role_storage::replace_join_roles(
            &self.database,
            guild_id,
            &request.role_ids,
            user_id,
            &audit,
        )
        .await?;
        self.join_roles(user_id, guild_id).await
    }

    /// The roles a member joining now gets, each with what it may carry: those whose granter may
    /// still hand them out (`self_assignable_permissions`).
    pub(super) async fn join_roles_for_new_member(
        &self,
        guild_id: Snowflake,
    ) -> Result<Vec<(Snowflake, Permissions)>, GuildError> {
        let join_roles = role_storage::join_roles(&self.database, guild_id).await?;
        if join_roles.is_empty() {
            return Ok(Vec::new());
        }
        let roles = role_storage::list_roles(&self.database, guild_id).await?;
        let mut managers: HashMap<Snowflake, Option<RoleManager>> = HashMap::new();
        let mut granted = Vec::with_capacity(join_roles.len());
        for (role_id, granter_id) in join_roles {
            let manager = if let Some(manager) = managers.get(&granter_id) {
                *manager
            } else {
                let manager = guild_storage::find_membership(&self.database, guild_id, granter_id)
                    .await?
                    .map(|membership| {
                        RoleManager::new(granter_id, membership.owner_id, &membership.member_roles)
                    });
                managers.insert(granter_id, manager);
                manager
            };
            let Some(manager) = manager else {
                continue;
            };
            if roles.iter().any(|role| {
                role.id == role_id && manager.can_grant_without_moderation(role, guild_id)
            }) {
                granted.push((role_id, manager.self_assignable_permissions()));
            }
        }
        Ok(granted)
    }
}

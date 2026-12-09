//! Role menus in messages (ADR-0069): sending one, editing, closing and opening it again, and
//! members taking and giving back its roles. Who may do what is decided in `permissions`
//! (`may_manage_role_menu`, `RoleManager::can_grant_without_moderation`).

use mellow_protocol::{
    AuditAction, AuditChange, AuditChangeKey, GatewayEvent, MemberRoles, NewRoleMenu, Permissions,
    RoleMenu, RoleMenuMode, RoleMenuOption, SendMessageRequest, Snowflake,
};

use super::{MessageAudience, MessageChannel, MessageError, Messages, publish};
use crate::domain::guilds::{GuildError, audited_role_ids};
use crate::domain::message_rules::{MessageRuleViolation, validated_role_menu};
use crate::domain::permissions::may_manage_role_menu;
use crate::storage::checklists::NewTracker;
use crate::storage::guild_channels::StoredChannel;
use crate::storage::messages::StoredMessage;
use crate::storage::role_menus::{self as storage, MenuRoleOutcome, NewStoredRoleMenu};

/// The request's role menu once valid: such a message carries nothing else of its own, as a
/// poll. Whether its roles may be offered is checked once the channel is known.
pub(super) fn checked_role_menu(
    request: &SendMessageRequest,
) -> Result<Option<NewRoleMenu>, MessageError> {
    let Some(menu) = &request.role_menu else {
        return Ok(None);
    };
    let carries_something_else = !request.content.trim().is_empty()
        || !request.attachment_ids.is_empty()
        || request.reply_to_id.is_some()
        || request.forwarded_from.is_some()
        || request.poll.is_some()
        || request.checklist.is_some()
        || request.progress_bar.is_some();
    if carries_something_else {
        return Err(MessageRuleViolation::RoleMenu.into());
    }
    Ok(Some(validated_role_menu(menu)?))
}

fn option_role_ids(options: &[RoleMenuOption]) -> Vec<Snowflake> {
    options.iter().map(|option| option.role_id).collect()
}

impl Messages {
    /// A role menu the sender may send here: a server's text channel, every role one they may
    /// hand out without a moderator. It is stored with its `RoleMenuCreate` entry.
    pub(super) async fn allowed_role_menu(
        &self,
        user_id: Snowflake,
        channel: &MessageChannel,
        menu: NewRoleMenu,
    ) -> Result<NewTracker, MessageError> {
        let MessageChannel::Guild(guild_channel) = channel else {
            return Err(MessageRuleViolation::RoleMenu.into());
        };
        let role_ids: Vec<Snowflake> = menu.options.iter().map(|option| option.role_id).collect();
        self.guilds
            .require_grantable_roles(user_id, guild_channel.guild_id, &role_ids)
            .await?;
        // The message's id is the entry's target, filled in when it is stored.
        let audit = self.guilds.audit_entry(
            guild_channel.guild_id,
            user_id,
            AuditAction::RoleMenuCreate,
            None,
            Some(guild_channel.id),
        )?;
        Ok(NewTracker::RoleMenu(Box::new(NewStoredRoleMenu {
            menu,
            granter_id: user_id,
            audit,
        })))
    }

    /// The server channel, the reader's permissions there, the message and its menu, for a user
    /// who reads it; a message without a menu is not found.
    async fn role_menu_target(
        &self,
        user_id: Snowflake,
        channel_id: Snowflake,
        message_id: Snowflake,
    ) -> Result<
        (
            StoredChannel,
            Permissions,
            StoredMessage,
            storage::StoredRoleMenu,
        ),
        MessageError,
    > {
        let (channel, permissions) = self
            .text_channel_and_permissions_requiring(
                user_id,
                channel_id,
                Permissions::VIEW_CHANNEL | Permissions::READ_MESSAGE_HISTORY,
            )
            .await?;
        let MessageChannel::Guild(channel) = channel else {
            return Err(MessageError::MessageNotFound);
        };
        let message = self.message_in_channel(channel.id, message_id).await?;
        let menu = storage::find_role_menu(&self.database, message.id)
            .await?
            .ok_or(MessageError::MessageNotFound)?;
        Ok((channel, permissions, message, menu))
    }

    /// The channel, message and menu of a menu the user manages (`may_manage_role_menu`).
    async fn managed_role_menu(
        &self,
        user_id: Snowflake,
        channel_id: Snowflake,
        message_id: Snowflake,
    ) -> Result<(StoredChannel, StoredMessage, storage::StoredRoleMenu), MessageError> {
        let (channel, permissions, message, stored) = self
            .role_menu_target(user_id, channel_id, message_id)
            .await?;
        let manager = self.guilds.role_manager(user_id, channel.guild_id).await?;
        if !may_manage_role_menu(permissions, &manager) {
            return Err(GuildError::MissingPermissions.into());
        }
        Ok((channel, message, stored))
    }

    /// Who sees the channel's events, decided before a write so nothing can fail between the
    /// commit and the event.
    async fn channel_audience(
        &self,
        channel: &StoredChannel,
    ) -> Result<MessageAudience, MessageError> {
        self.audience(&MessageChannel::Guild(channel.clone())).await
    }

    fn publish_role_menu(
        &self,
        audience: &MessageAudience,
        channel: &StoredChannel,
        message_id: Snowflake,
        menu: &RoleMenu,
    ) {
        publish(
            &self.guilds,
            audience,
            &GatewayEvent::MessageRoleMenuUpdate {
                guild_id: channel.guild_id,
                channel_id: channel.id,
                message_id,
                role_menu: menu.clone(),
            },
        );
    }

    /// Replaces the menu's texts, mode and roles, each one the editor may hand out; its roles
    /// are then given on the editor's authority. Answers the menu as it is now.
    pub(crate) async fn replace_role_menu(
        &self,
        user_id: Snowflake,
        channel_id: Snowflake,
        message_id: Snowflake,
        request: &NewRoleMenu,
    ) -> Result<RoleMenu, MessageError> {
        let menu = validated_role_menu(request)?;
        let (channel, message, before) = self
            .managed_role_menu(user_id, channel_id, message_id)
            .await?;
        let role_ids = option_role_ids(&menu.options);
        self.guilds
            .require_grantable_roles(user_id, channel.guild_id, &role_ids)
            .await?;
        let old_role_ids = option_role_ids(&before.menu.options);
        let mut audit = self.guilds.audit_entry(
            channel.guild_id,
            user_id,
            AuditAction::RoleMenuUpdate,
            Some(message.id),
            Some(channel.id),
        )?;
        if old_role_ids != role_ids {
            audit.changes.push(AuditChange {
                key: AuditChangeKey::Roles,
                old_value: audited_role_ids(&old_role_ids),
                new_value: audited_role_ids(&role_ids),
            });
        }
        let audience = self.channel_audience(&channel).await?;
        let menu = storage::replace_role_menu(&self.database, message.id, &menu, user_id, &audit)
            .await?
            .ok_or(MessageError::MessageNotFound)?;
        self.publish_role_menu(&audience, &channel, message.id, &menu);
        Ok(menu)
    }

    /// Closes (`is_closed`) the menu, or opens it again; again is a no-op. Opening it again needs
    /// every role it offers to be one the opener may hand out, and makes them its granter: a
    /// junior manager cannot revive a senior's menu to hand out what they could not.
    pub(crate) async fn set_role_menu_closed(
        &self,
        user_id: Snowflake,
        channel_id: Snowflake,
        message_id: Snowflake,
        is_closed: bool,
    ) -> Result<RoleMenu, MessageError> {
        let (channel, message, stored) = self
            .managed_role_menu(user_id, channel_id, message_id)
            .await?;
        let new_granter = if is_closed {
            None
        } else {
            self.guilds
                .require_grantable_roles(
                    user_id,
                    channel.guild_id,
                    &option_role_ids(&stored.menu.options),
                )
                .await?;
            Some(user_id)
        };
        let audit = self.guilds.audit_entry(
            channel.guild_id,
            user_id,
            AuditAction::RoleMenuUpdate,
            Some(message.id),
            Some(channel.id),
        )?;
        let audience = self.channel_audience(&channel).await?;
        let (menu, has_changed) = storage::set_role_menu_closed(
            &self.database,
            message.id,
            is_closed,
            new_granter,
            &audit,
        )
        .await?
        .ok_or(MessageError::MessageNotFound)?;
        if has_changed {
            self.publish_role_menu(&audience, &channel, message.id, &menu);
        }
        Ok(menu)
    }

    /// Takes (`is_taking`) one of the menu's roles, or gives it back, for the reader: the menu
    /// must be open, give-backs are refused in a verification menu, and the menu's granter must
    /// still be allowed to hand the role out (it, they or the role may have changed since).
    /// Self-service changes are not in the audit log, as authors deleting their own messages.
    pub(crate) async fn choose_menu_role(
        &self,
        user_id: Snowflake,
        channel_id: Snowflake,
        message_id: Snowflake,
        role_id: Snowflake,
        is_taking: bool,
    ) -> Result<MemberRoles, MessageError> {
        let (channel, _, message, stored) = self
            .role_menu_target(user_id, channel_id, message_id)
            .await?;
        if stored.menu.is_closed {
            return Err(MessageRuleViolation::RoleMenuClosed.into());
        }
        if !is_taking && stored.menu.mode == RoleMenuMode::Verification {
            return Err(MessageRuleViolation::RoleMenuVerification.into());
        }
        if !stored
            .menu
            .options
            .iter()
            .any(|option| option.role_id == role_id)
        {
            return Err(MessageError::MessageNotFound);
        }
        let assignable = self
            .guilds
            .self_assignable_permissions(stored.granter_id, channel.guild_id, role_id)
            .await?
            .ok_or(GuildError::MissingPermissions)?;
        let outcome = if is_taking {
            storage::take_menu_role(
                &self.database,
                channel.guild_id,
                user_id,
                message.id,
                role_id,
                stored.granter_id,
                assignable,
            )
            .await?
        } else {
            storage::give_back_menu_role(
                &self.database,
                channel.guild_id,
                user_id,
                message.id,
                role_id,
                stored.granter_id,
                assignable,
            )
            .await?
        };
        match outcome {
            MenuRoleOutcome::Changed(role_ids) => {
                self.guilds
                    .announce_member_roles(channel.guild_id, user_id, role_ids.clone())
                    .await;
                Ok(MemberRoles { role_ids })
            }
            MenuRoleOutcome::Unchanged(role_ids) => Ok(MemberRoles { role_ids }),
            MenuRoleOutcome::Refused => Err(GuildError::MissingPermissions.into()),
        }
    }
}

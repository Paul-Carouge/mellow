//! The only place permissions are decided (ADR-0007, CLAUDE.md). The computation itself is shared
//! with clients through `mellow-protocol` (ADR-0014).

use mellow_protocol::ranks_below_every_staff_role;
use mellow_protocol::{
    PermissionOverwrite, Permissions, Role, Snowflake, compute_channel_permissions,
    compute_guild_permissions, highest_role_position,
};
pub use mellow_protocol::{SelfServiceCandidate, is_self_service_role};

/// A member's permissions in a guild: the owner and administrators get everything; everyone else
/// gets the union of their roles (`member_roles` includes `@everyone`).
/// shortcut: channel overwrites (ADR-0007 step 4) arrive with the next M2 step.
#[must_use]
pub fn guild_permissions(
    member_id: Snowflake,
    owner_id: Snowflake,
    member_roles: &[Role],
) -> Permissions {
    compute_guild_permissions(member_id, owner_id, member_roles)
}

/// A member's permissions in one channel: their guild permissions, then the channel's
/// overwrites (ADR-0007 step 4). `member_roles` includes `@everyone`, whose id is `guild_id`.
#[must_use]
pub fn channel_permissions(
    member_id: Snowflake,
    owner_id: Snowflake,
    guild_id: Snowflake,
    member_roles: &[Role],
    overwrites: &[PermissionOverwrite],
) -> Permissions {
    let member_role_ids: Vec<Snowflake> = member_roles
        .iter()
        .map(|role| role.id)
        .filter(|role_id| *role_id != guild_id)
        .collect();
    compute_channel_permissions(
        guild_permissions(member_id, owner_id, member_roles),
        guild_id,
        member_id,
        &member_role_ids,
        overwrites,
    )
}

/// `channel_permissions` of a member given by the ids of their roles (`@everyone` left out) among
/// every role of the guild, borrowed: deciding for each member of a large guild copies no role.
#[must_use]
pub(crate) fn channel_permissions_with_role_ids(
    member_id: Snowflake,
    owner_id: Snowflake,
    guild_id: Snowflake,
    guild_roles: &[Role],
    member_role_ids: &[Snowflake],
    overwrites: &[PermissionOverwrite],
) -> Permissions {
    let member_roles = guild_roles
        .iter()
        .filter(|role| role.id == guild_id || member_role_ids.contains(&role.id));
    compute_channel_permissions(
        compute_guild_permissions(member_id, owner_id, member_roles),
        guild_id,
        member_id,
        member_role_ids,
        overwrites,
    )
}

/// What a member may do in a voice channel (ADR-0030), from their permissions there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum VoiceEntitlement {
    /// `VIEW_CHANNEL` or `CONNECT` is missing: they may not join, or must leave.
    Refused,
    /// Connected but not heard: `SPEAK` is missing, so their audio is not forwarded.
    ListenOnly,
    Speak,
}

/// `channel_permissions` are the member's permissions in the voice channel, overwrites applied.
#[must_use]
pub(crate) fn voice_entitlement(channel_permissions: Permissions) -> VoiceEntitlement {
    if !channel_permissions.contains(Permissions::VIEW_CHANNEL | Permissions::CONNECT) {
        VoiceEntitlement::Refused
    } else if channel_permissions.contains(Permissions::SPEAK) {
        VoiceEntitlement::Speak
    } else {
        VoiceEntitlement::ListenOnly
    }
}

/// Whether a member may play soundboard sounds in a voice channel, and be announced there with
/// their join sound (ADR-0032): they must be heard there (`SPEAK`) and hold `USE_SOUNDBOARD`.
/// `channel_permissions` are the member's permissions in the voice channel, overwrites applied.
#[must_use]
pub(crate) fn may_use_soundboard(channel_permissions: Permissions) -> bool {
    voice_entitlement(channel_permissions) == VoiceEntitlement::Speak
        && channel_permissions.contains(Permissions::USE_SOUNDBOARD)
}

/// Whether a member may turn their camera on in a voice channel (ADR-0035): they may be connected
/// there and hold `STREAM`. `SPEAK` is not needed: as on Discord, a member who may not speak may
/// still show their camera. `channel_permissions` are the member's permissions in the voice
/// channel, overwrites applied.
#[must_use]
pub(crate) fn may_send_video(channel_permissions: Permissions) -> bool {
    voice_entitlement(channel_permissions) != VoiceEntitlement::Refused
        && channel_permissions.contains(Permissions::STREAM)
}

/// What someone may do in a direct-message conversation: participants view and read it. In a
/// one-to-one conversation they write only while they may reach the other person (a shared guild
/// or a friendship, and no block either way, ADR-0025), so a member kicked from the only shared
/// guild, or blocked, can no longer message them (nor react); in a group every participant writes
/// whatever their relationships (ADR-0026). Anyone else gets nothing. No one manages messages
/// there, so each author deletes only their own.
#[must_use]
pub fn direct_message_permissions(
    is_participant: bool,
    is_group: bool,
    may_reach_each_other: bool,
) -> Permissions {
    match (is_participant, is_group || may_reach_each_other) {
        (false, _) => Permissions::empty(),
        (true, false) => Permissions::VIEW_CHANNEL | Permissions::READ_MESSAGE_HISTORY,
        (true, true) => {
            Permissions::VIEW_CHANNEL
                | Permissions::SEND_MESSAGES
                | Permissions::READ_MESSAGE_HISTORY
                | Permissions::ATTACH_FILES
                | Permissions::ADD_REACTIONS
                | Permissions::SEND_POLLS
                | Permissions::SEND_CHECKLISTS
        }
    }
}

/// Whether someone may start, answer or join a conversation's call (ADR-0062): a participant who
/// may write there (`direct_message_permissions`), so a block or the loss of the only shared guild
/// ends a one-to-one call as it ends writing, while every participant of a group takes part.
/// `conversation_permissions` are theirs in the conversation.
#[must_use]
pub(crate) fn may_take_part_in_call(conversation_permissions: Permissions) -> bool {
    conversation_permissions.contains(Permissions::VIEW_CHANNEL | Permissions::SEND_MESSAGES)
}

/// Whether a call started by someone else rings this participant (ADR-0062): never across a
/// block, either way (ADR-0025), even in a group where both may still take part.
#[must_use]
pub(crate) const fn rings_in_call(is_caller: bool, has_block_with_caller: bool) -> bool {
    !is_caller && !has_block_with_caller
}

/// Something done with reactions on a message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReactionAction {
    /// Seeing who reacted with an emoji.
    List,
    /// Adding oneself to an emoji someone already reacted with.
    JoinExisting,
    /// Reacting with an emoji no one used on the message yet.
    AddNew,
    /// Taking one's own reaction back.
    RemoveOwn,
    /// Removing someone else's reaction, every reaction with one emoji, or all of a message's.
    RemoveOthers,
}

/// In a guild channel, as on Discord: whoever sees the message (`VIEW_CHANNEL` and
/// `READ_MESSAGE_HISTORY`) may list and join existing reactions, a new emoji also needs
/// `ADD_REACTIONS`, and anyone who can view the channel may take their own reaction back. In a
/// conversation every reaction added needs `ADD_REACTIONS`, which only participants who may still
/// write hold (`direct_message_permissions`), so someone cut off from the only shared guild cannot
/// keep notifying the others. Removing other people's reactions needs `MANAGE_MESSAGES` in a guild
/// channel; no one moderates a conversation, so there each removes only their own.
#[must_use]
pub fn may_react(
    channel_permissions: Permissions,
    is_direct_message: bool,
    action: ReactionAction,
) -> bool {
    let sees_messages = Permissions::VIEW_CHANNEL | Permissions::READ_MESSAGE_HISTORY;
    let needed = match action {
        ReactionAction::RemoveOwn => Permissions::VIEW_CHANNEL,
        ReactionAction::List => sees_messages,
        ReactionAction::JoinExisting if !is_direct_message => sees_messages,
        ReactionAction::JoinExisting | ReactionAction::AddNew => {
            sees_messages | Permissions::ADD_REACTIONS
        }
        ReactionAction::RemoveOthers if is_direct_message => return false,
        ReactionAction::RemoveOthers => sees_messages | Permissions::MANAGE_MESSAGES,
    };
    channel_permissions.contains(needed)
}

/// Whether a custom emoji of `emoji_guild_id` may be added as a reaction in a channel of
/// `channel_guild_id` (`None` for a conversation): only in its own guild's channels, so everyone
/// who sees the reaction is a member who can load its picture (ADR-0028). The other reaction
/// rights still apply (`may_react`).
#[must_use]
pub fn may_react_with_custom_emoji(
    emoji_guild_id: Snowflake,
    channel_guild_id: Option<Snowflake>,
) -> bool {
    channel_guild_id == Some(emoji_guild_id)
}

/// Voting on a poll (ADR-0043): whoever reads a guild channel; in a conversation, only a
/// participant who may still write there, so someone blocked cannot keep notifying the other
/// with votes (ADR-0025), as with reactions.
#[must_use]
pub fn may_vote_in_poll(channel_permissions: Permissions, is_direct_message: bool) -> bool {
    let reads = Permissions::VIEW_CHANNEL | Permissions::READ_MESSAGE_HISTORY;
    let needed = if is_direct_message {
        reads | Permissions::SEND_MESSAGES
    } else {
        reads
    };
    channel_permissions.contains(needed)
}

/// Ticking and unticking a checklist's items (ADR-0047): whoever may write where it was sent, so
/// a read-only channel's checklists stay its writers' and someone blocked in a conversation
/// cannot keep notifying the other (ADR-0025).
#[must_use]
pub fn may_tick_checklist_items(channel_permissions: Permissions) -> bool {
    channel_permissions.contains(
        Permissions::VIEW_CHANNEL | Permissions::READ_MESSAGE_HISTORY | Permissions::SEND_MESSAGES,
    )
}

/// Adding, renaming and removing a checklist's items, and updating a progress bar (ADR-0047):
/// their author while still allowed to write there, as for an edit, or whoever manages messages
/// in a guild channel (no one does in a conversation, `direct_message_permissions`).
#[must_use]
pub fn may_edit_tracker(channel_permissions: Permissions, is_author: bool) -> bool {
    let reads = Permissions::VIEW_CHANNEL | Permissions::READ_MESSAGE_HISTORY;
    (is_author && channel_permissions.contains(reads | Permissions::SEND_MESSAGES))
        || channel_permissions.contains(reads | Permissions::MANAGE_MESSAGES)
}

/// Pinning and unpinning: `MANAGE_MESSAGES` in a guild channel; in a conversation, where no one
/// moderates, any participant who may still write there.
#[must_use]
pub fn may_manage_pins(channel_permissions: Permissions, is_direct_message: bool) -> bool {
    let needed = if is_direct_message {
        Permissions::VIEW_CHANNEL | Permissions::SEND_MESSAGES
    } else {
        Permissions::VIEW_CHANNEL | Permissions::MANAGE_MESSAGES
    };
    channel_permissions.contains(needed)
}

/// What a participant's "delete the conversation" does (ADR-0070).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConversationRemoval {
    /// The conversation goes for everyone, with its messages and files.
    DeleteForEveryone,
    /// A group the user does not own: they may only leave it (ADR-0026).
    LeaveGroup,
}

/// Either participant of a one-to-one conversation deletes it for both; in a group only its owner
/// does, and anyone else leaves instead. `owner_id` is the group's (`None` for one-to-one), and
/// `user_id` a participant: callers answer `NOT_FOUND` to anyone else before asking.
#[must_use]
pub fn conversation_removal(
    user_id: Snowflake,
    owner_id: Option<Snowflake>,
) -> ConversationRemoval {
    match owner_id {
        Some(owner_id) if owner_id != user_id => ConversationRemoval::LeaveGroup,
        _ => ConversationRemoval::DeleteForEveryone,
    }
}

/// Purging a channel's messages (ADR-0068, `/clear`): `MANAGE_MESSAGES` with the history in
/// view. No one holds it in a conversation (`direct_message_permissions`).
#[must_use]
pub fn may_purge_messages(channel_permissions: Permissions) -> bool {
    channel_permissions.contains(
        Permissions::VIEW_CHANNEL
            | Permissions::READ_MESSAGE_HISTORY
            | Permissions::MANAGE_MESSAGES,
    )
}

/// Whether every member of the guild can view a channel, without looking at members: everyone's
/// permissions are a superset of `@everyone`'s, and overwrites can only take `VIEW_CHANNEL` away
/// through a deny (ADR-0015 fast path).
#[must_use]
pub fn is_visible_to_every_member(
    everyone_permissions: Permissions,
    overwrites: &[PermissionOverwrite],
) -> bool {
    everyone_permissions.contains(Permissions::ADMINISTRATOR)
        || (everyone_permissions.contains(Permissions::VIEW_CHANNEL)
            && !overwrites
                .iter()
                .any(|overwrite| overwrite.deny.contains(Permissions::VIEW_CHANNEL)))
}

/// Someone acting on roles: what the role hierarchy lets them touch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RoleManager {
    pub is_owner: bool,
    pub permissions: Permissions,
    pub highest_role_position: u32,
}

impl RoleManager {
    #[must_use]
    pub fn new(member_id: Snowflake, owner_id: Snowflake, member_roles: &[Role]) -> Self {
        Self {
            is_owner: member_id == owner_id,
            permissions: guild_permissions(member_id, owner_id, member_roles),
            highest_role_position: highest_role_position(member_roles),
        }
    }

    /// `MANAGE_ROLES` is needed for any role. The owner manages every role; anyone else manages
    /// `@everyone` (position 0, every member holds it) and the roles strictly below their highest,
    /// so nobody can edit, give or take away a role at or above their own rank, as on Discord.
    /// Unlike Discord, they must also hold every permission of the role: new roles start at
    /// position 1, so a role holding `ADMINISTRATOR` can sit below a moderator, who must not be
    /// able to give it to themselves.
    #[must_use]
    pub fn can_manage_role(&self, role: &Role, everyone_role_id: Snowflake) -> bool {
        self.permissions.contains(Permissions::MANAGE_ROLES)
            && (self.is_owner
                || ((role.id == everyone_role_id || role.position < self.highest_role_position)
                    && self.permissions.contains(role.permissions)))
    }

    /// Whether the moderator may kick or ban a member holding `target_roles`: the owner over
    /// anyone else; others only over members whose highest role is strictly below theirs, never
    /// the owner.
    #[must_use]
    pub fn outranks(&self, target_is_owner: bool, target_roles: &[Role]) -> bool {
        self.is_owner
            || (!target_is_owner
                && highest_role_position(target_roles) < self.highest_role_position)
    }

    /// Who may set a channel overwrite for `role`: the owner for any role, anyone else for
    /// `@everyone` and roles strictly below their highest. The permission bits are checked
    /// against the channel separately.
    #[must_use]
    pub fn can_target_role_in_overwrites(&self, role: &Role, everyone_role_id: Snowflake) -> bool {
        self.is_owner || role.id == everyone_role_id || role.position < self.highest_role_position
    }

    /// `named_roles_by_position` holds the roles without `@everyone`, at positions 1, 2, …, and `new_order` the same ids in their
    /// new order. The owner may reorder freely; anyone else may move only roles they manage
    /// (`can_manage_role`), so their own role and everything above it stay where they are.
    #[must_use]
    pub fn can_reorder_roles(
        &self,
        named_roles_by_position: &[Role],
        new_order: &[Snowflake],
        everyone_role_id: Snowflake,
    ) -> bool {
        // Every role that moves leaves a changed slot; if all of those are manageable, so are
        // the roles moving in, and every changed slot lies below the manager's highest role.
        self.permissions.contains(Permissions::MANAGE_ROLES)
            && (self.is_owner
                || named_roles_by_position
                    .iter()
                    .zip(new_order)
                    .all(|(role, new_id)| {
                        role.id == *new_id || self.can_manage_role(role, everyone_role_id)
                    }))
    }

    /// Nobody grants or removes a permission they do not hold themselves: administrators and the
    /// owner hold them all.
    #[must_use]
    pub fn can_change_permissions(&self, from: Permissions, to: Permissions) -> bool {
        self.permissions.contains(from.symmetric_difference(to))
    }

    /// Whether members may take `role` on this manager's authority, without a moderator: through
    /// a role menu or on joining (ADR-0069). The manager must manage it (`can_manage_role`: rank
    /// and every permission of the role), and it must be self-service (`is_self_service_role`),
    /// whoever the manager is, the owner included. Checked when the menu or the join roles are
    /// saved and again at every take, since the role, the guild or the manager may have changed.
    #[must_use]
    pub fn can_grant_without_moderation(&self, role: &SelfServiceCandidate<'_>) -> bool {
        is_self_service_role(role) && self.can_manage_role(role.role, role.everyone_role_id)
    }

    /// The permissions a role given on this manager's authority may carry, for the storage's
    /// check in the very write that gives it (`can_grant_without_moderation`).
    #[must_use]
    pub fn self_assignable_permissions(&self) -> Permissions {
        self.permissions.intersection(Permissions::SELF_ASSIGNABLE)
    }
}

/// Whether every role a role menu (open or closed) or the roles on joining offer
/// (`offered_role_ids`) stays below every staff role in `roles_after`, the guild's roles as a
/// change would leave them (ADR-0069): members already holding one must never gain a rank someone
/// could be kicked, banned or managed from. A role no longer in `roles_after` is no concern.
#[must_use]
pub fn offered_roles_stay_below_staff(
    offered_role_ids: &std::collections::HashSet<Snowflake>,
    roles_after: &[Role],
    everyone_role_id: Snowflake,
) -> bool {
    roles_after
        .iter()
        .filter(|role| offered_role_ids.contains(&role.id))
        .all(|role| ranks_below_every_staff_role(role, everyone_role_id, roles_after))
}

/// Whether a channel overwrite may allow `allow` to a role: anything to a role no role menu or
/// join role offers, only `Permissions::SELF_ASSIGNABLE` to one that is (ADR-0069), whose holders
/// took it without a moderator.
#[must_use]
pub fn may_allow_in_overwrite(is_offered_role: bool, allow: Permissions) -> bool {
    !is_offered_role || Permissions::SELF_ASSIGNABLE.contains(allow)
}

/// Editing, closing and opening a role menu again (ADR-0069): whoever manages roles in the guild
/// and still reads the channel. Each role the menu then offers is checked on its own
/// (`RoleManager::can_grant_without_moderation`).
#[must_use]
pub fn may_manage_role_menu(channel_permissions: Permissions, manager: &RoleManager) -> bool {
    channel_permissions.contains(Permissions::VIEW_CHANNEL | Permissions::READ_MESSAGE_HISTORY)
        && manager.permissions.contains(Permissions::MANAGE_ROLES)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn either_person_deletes_a_one_to_one_conversation_and_only_the_owner_a_group() {
        let (ana, bob) = (Snowflake::from_raw(1), Snowflake::from_raw(2));
        assert_eq!(
            conversation_removal(ana, None),
            ConversationRemoval::DeleteForEveryone
        );
        assert_eq!(
            conversation_removal(bob, None),
            ConversationRemoval::DeleteForEveryone
        );
        assert_eq!(
            conversation_removal(ana, Some(ana)),
            ConversationRemoval::DeleteForEveryone
        );
        assert_eq!(
            conversation_removal(bob, Some(ana)),
            ConversationRemoval::LeaveGroup
        );
    }

    const GUILD: Snowflake = Snowflake::from_raw(100);
    const OWNER: Snowflake = Snowflake::from_raw(1);
    const MEMBER: Snowflake = Snowflake::from_raw(2);

    fn role(id: u64, position: u32, permissions: Permissions) -> Role {
        Role {
            id: Snowflake::from_raw(id),
            name: format!("role {id}"),
            color: 0,
            position,
            permissions,
            is_displayed_separately: false,
            is_mentionable: false,
            icon: None,
            unicode_emoji: None,
        }
    }

    fn everyone() -> Role {
        role(GUILD.raw(), 0, Permissions::DEFAULT_EVERYONE)
    }

    #[test]
    fn the_soundboard_needs_its_bit_and_being_heard_in_the_channel() {
        assert!(may_use_soundboard(Permissions::DEFAULT_EVERYONE));
        assert!(may_use_soundboard(Permissions::all()));
        for missing in [
            Permissions::USE_SOUNDBOARD,
            Permissions::SPEAK,
            Permissions::CONNECT,
            Permissions::VIEW_CHANNEL,
        ] {
            assert!(
                !may_use_soundboard(Permissions::DEFAULT_EVERYONE - missing),
                "{missing:?}"
            );
        }
    }

    #[test]
    fn a_camera_needs_stream_and_being_connected_but_not_speak() {
        assert!(may_send_video(Permissions::DEFAULT_EVERYONE));
        assert!(may_send_video(Permissions::all()));
        assert!(
            may_send_video(Permissions::DEFAULT_EVERYONE - Permissions::SPEAK),
            "a member who may not speak may still show their camera"
        );
        for missing in [
            Permissions::STREAM,
            Permissions::CONNECT,
            Permissions::VIEW_CHANNEL,
        ] {
            assert!(
                !may_send_video(Permissions::DEFAULT_EVERYONE - missing),
                "{missing:?}"
            );
        }
    }

    #[test]
    fn voice_needs_view_and_connect_and_speak_decides_who_is_heard_after_overwrites() {
        use mellow_protocol::{OverwriteKind, PermissionOverwrite};
        let listener_role = role(10, 1, Permissions::empty());
        let overwrite = |id: Snowflake, kind, allow, deny| PermissionOverwrite {
            id,
            kind,
            allow,
            deny,
        };
        let entitlement =
            |member: Snowflake, roles: &[Role], overwrites: &[PermissionOverwrite]| {
                voice_entitlement(channel_permissions(member, OWNER, GUILD, roles, overwrites))
            };
        let member_roles = [everyone(), listener_role.clone()];
        assert_eq!(
            entitlement(MEMBER, &[everyone()], &[]),
            VoiceEntitlement::Speak,
            "@everyone connects and speaks by default"
        );
        let no_speak_for_role = [overwrite(
            listener_role.id,
            OverwriteKind::Role,
            Permissions::empty(),
            Permissions::SPEAK,
        )];
        assert_eq!(
            entitlement(MEMBER, &member_roles, &no_speak_for_role),
            VoiceEntitlement::ListenOnly
        );
        let but_the_member_may = [
            no_speak_for_role[0].clone(),
            overwrite(
                MEMBER,
                OverwriteKind::Member,
                Permissions::SPEAK,
                Permissions::empty(),
            ),
        ];
        assert_eq!(
            entitlement(MEMBER, &member_roles, &but_the_member_may),
            VoiceEntitlement::Speak
        );
        for denied in [Permissions::CONNECT, Permissions::VIEW_CHANNEL] {
            let closed = [overwrite(
                GUILD,
                OverwriteKind::Role,
                Permissions::empty(),
                denied,
            )];
            assert_eq!(
                entitlement(MEMBER, &[everyone()], &closed),
                VoiceEntitlement::Refused,
                "{denied:?}"
            );
            assert_eq!(
                entitlement(OWNER, &[everyone()], &closed),
                VoiceEntitlement::Speak,
                "the owner ignores overwrites"
            );
        }
        assert_eq!(
            voice_entitlement(Permissions::CONNECT | Permissions::SPEAK),
            VoiceEntitlement::Refused,
            "connecting needs viewing"
        );
    }

    #[test]
    fn permissions_from_role_ids_match_permissions_from_roles() {
        use mellow_protocol::{OverwriteKind, PermissionOverwrite};
        let reader = role(10, 1, Permissions::VIEW_CHANNEL);
        let administrator = role(11, 2, Permissions::ADMINISTRATOR);
        let guild_roles = [everyone(), reader.clone(), administrator.clone()];
        let hidden_but_for_readers = [
            PermissionOverwrite {
                id: GUILD,
                kind: OverwriteKind::Role,
                allow: Permissions::empty(),
                deny: Permissions::VIEW_CHANNEL | Permissions::SEND_MESSAGES,
            },
            PermissionOverwrite {
                id: reader.id,
                kind: OverwriteKind::Role,
                allow: Permissions::VIEW_CHANNEL,
                deny: Permissions::empty(),
            },
        ];
        for (member, roles_of_member) in [
            (MEMBER, vec![everyone()]),
            (MEMBER, vec![everyone(), reader.clone()]),
            (MEMBER, vec![everyone(), administrator.clone()]),
            (OWNER, vec![everyone()]),
        ] {
            let role_ids: Vec<Snowflake> = roles_of_member
                .iter()
                .map(|role| role.id)
                .filter(|id| *id != GUILD)
                .collect();
            for overwrites in [&[][..], &hidden_but_for_readers[..]] {
                assert_eq!(
                    channel_permissions_with_role_ids(
                        member,
                        OWNER,
                        GUILD,
                        &guild_roles,
                        &role_ids,
                        overwrites
                    ),
                    channel_permissions(member, OWNER, GUILD, &roles_of_member, overwrites),
                    "{member:?} {role_ids:?} {overwrites:?}"
                );
            }
        }
    }

    #[test]
    fn owner_and_administrators_get_everything_others_get_their_roles() {
        assert_eq!(guild_permissions(OWNER, OWNER, &[]), Permissions::all());
        assert_eq!(
            guild_permissions(
                MEMBER,
                OWNER,
                &[role(GUILD.raw(), 0, Permissions::ADMINISTRATOR)]
            ),
            Permissions::all()
        );
        assert_eq!(
            guild_permissions(MEMBER, OWNER, &[everyone()]),
            Permissions::DEFAULT_EVERYONE
        );
    }

    #[test]
    fn managers_touch_only_everyone_and_roles_below_their_highest() {
        let moderator = role(10, 2, Permissions::MANAGE_ROLES);
        let below = role(11, 1, Permissions::empty());
        let above = role(12, 3, Permissions::empty());
        let manager = RoleManager::new(MEMBER, OWNER, &[everyone(), moderator.clone()]);
        assert!(manager.can_manage_role(&below, GUILD));
        assert!(manager.can_manage_role(&everyone(), GUILD));
        assert!(
            !manager.can_manage_role(&moderator, GUILD),
            "their own role"
        );
        assert!(!manager.can_manage_role(&above, GUILD));

        let owner = RoleManager::new(OWNER, OWNER, &[everyone()]);
        assert!(owner.can_manage_role(&above, GUILD));
    }

    #[test]
    fn roles_holding_permissions_the_manager_lacks_are_out_of_reach() {
        let manager = RoleManager::new(
            MEMBER,
            OWNER,
            &[everyone(), role(10, 3, Permissions::MANAGE_ROLES)],
        );
        assert!(!manager.can_manage_role(&role(11, 1, Permissions::ADMINISTRATOR), GUILD));
        assert!(!manager.can_manage_role(&role(12, 2, Permissions::BAN_MEMBERS), GUILD));
        assert!(manager.can_manage_role(&role(13, 2, Permissions::MANAGE_ROLES), GUILD));
        let owner = RoleManager::new(OWNER, OWNER, &[everyone()]);
        assert!(owner.can_manage_role(&role(11, 1, Permissions::ADMINISTRATOR), GUILD));
    }

    #[test]
    fn managers_reorder_only_roles_below_their_highest_that_they_manage() {
        let low = role(10, 1, Permissions::empty());
        let banners = role(11, 2, Permissions::BAN_MEMBERS);
        let other_low = role(12, 3, Permissions::empty());
        let moderator = role(13, 4, Permissions::MANAGE_ROLES);
        let admin = role(14, 5, Permissions::ADMINISTRATOR);
        let current = [&low, &banners, &other_low, &moderator, &admin].map(Role::clone);
        let order = |roles: [&Role; 5]| roles.map(|role| role.id);
        let manager = RoleManager::new(MEMBER, OWNER, &[everyone(), moderator.clone()]);
        let can_reorder = |roles| manager.can_reorder_roles(&current, &order(roles), GUILD);

        assert!(can_reorder([
            &low, &banners, &other_low, &moderator, &admin
        ]));
        assert!(
            can_reorder([&other_low, &banners, &low, &moderator, &admin]),
            "two manageable roles swap around a fixed one"
        );
        assert!(
            !can_reorder([&other_low, &low, &banners, &moderator, &admin]),
            "a role holding a permission the manager lacks cannot move"
        );
        assert!(
            !can_reorder([&low, &banners, &other_low, &admin, &moderator]),
            "their own role and the ones above stay"
        );
        assert!(!can_reorder([
            &moderator, &banners, &other_low, &low, &admin
        ]));

        let owner = RoleManager::new(OWNER, OWNER, &[everyone()]);
        assert!(owner.can_reorder_roles(
            &current,
            &order([&admin, &moderator, &other_low, &banners, &low]),
            GUILD
        ));
    }

    #[test]
    fn channels_are_visible_to_every_member_only_without_a_view_deny() {
        use mellow_protocol::OverwriteKind;
        let deny_view = |id: u64| PermissionOverwrite {
            id: Snowflake::from_raw(id),
            kind: OverwriteKind::Member,
            allow: Permissions::empty(),
            deny: Permissions::VIEW_CHANNEL,
        };
        let allow_send = PermissionOverwrite {
            deny: Permissions::empty(),
            allow: Permissions::SEND_MESSAGES,
            ..deny_view(5)
        };
        assert!(is_visible_to_every_member(
            Permissions::DEFAULT_EVERYONE,
            &[]
        ));
        assert!(is_visible_to_every_member(
            Permissions::DEFAULT_EVERYONE,
            &[allow_send]
        ));
        assert!(!is_visible_to_every_member(
            Permissions::DEFAULT_EVERYONE,
            &[deny_view(5)]
        ));
        assert!(!is_visible_to_every_member(Permissions::SEND_MESSAGES, &[]));
        assert!(is_visible_to_every_member(
            Permissions::ADMINISTRATOR,
            &[deny_view(5)]
        ));

        let member_roles = [everyone()];
        assert!(
            !channel_permissions(
                MEMBER,
                OWNER,
                GUILD,
                &member_roles,
                &[deny_view(MEMBER.raw())]
            )
            .contains(Permissions::VIEW_CHANNEL)
        );
        assert!(
            channel_permissions(
                OWNER,
                OWNER,
                GUILD,
                &member_roles,
                &[deny_view(OWNER.raw())]
            )
            .contains(Permissions::VIEW_CHANNEL),
            "the owner sees every channel"
        );
    }

    #[test]
    fn moderators_act_only_on_members_ranked_strictly_below_them() {
        let moderator = RoleManager::new(
            MEMBER,
            OWNER,
            &[everyone(), role(10, 2, Permissions::KICK_MEMBERS)],
        );
        assert!(moderator.outranks(false, &[everyone()]));
        assert!(moderator.outranks(false, &[everyone(), role(11, 1, Permissions::empty())]));
        assert!(!moderator.outranks(false, &[everyone(), role(12, 2, Permissions::empty())]));
        assert!(!moderator.outranks(true, &[everyone()]), "never the owner");
        let owner = RoleManager::new(OWNER, OWNER, &[everyone()]);
        assert!(owner.outranks(
            false,
            &[everyone(), role(13, 9, Permissions::ADMINISTRATOR)]
        ));
        let plain = RoleManager::new(MEMBER, OWNER, &[everyone()]);
        assert!(
            !plain.outranks(false, &[everyone()]),
            "equal ranks do not outrank"
        );
    }

    #[test]
    fn without_manage_roles_nothing_is_manageable() {
        let high = role(10, 5, Permissions::KICK_MEMBERS);
        let manager = RoleManager::new(MEMBER, OWNER, &[everyone(), high]);
        assert!(!manager.can_manage_role(&role(11, 1, Permissions::empty()), GUILD));
        assert!(!manager.can_manage_role(&everyone(), GUILD));
    }

    #[test]
    fn only_held_permissions_can_be_granted_or_removed() {
        let manager = RoleManager::new(
            MEMBER,
            OWNER,
            &[
                everyone(),
                role(10, 2, Permissions::MANAGE_ROLES | Permissions::KICK_MEMBERS),
            ],
        );
        let kick = Permissions::KICK_MEMBERS;
        let ban = Permissions::BAN_MEMBERS;
        assert!(manager.can_change_permissions(Permissions::empty(), kick));
        assert!(manager.can_change_permissions(kick, Permissions::empty()));
        assert!(!manager.can_change_permissions(Permissions::empty(), ban));
        assert!(!manager.can_change_permissions(ban, Permissions::empty()));
        assert!(
            manager.can_change_permissions(ban, ban | kick),
            "untouched bits do not count"
        );
        let administrator = RoleManager::new(
            MEMBER,
            OWNER,
            &[everyone(), role(10, 2, Permissions::ADMINISTRATOR)],
        );
        assert!(administrator.can_change_permissions(Permissions::empty(), Permissions::all()));
    }

    /// Which of list, join, add new and remove own `permissions` allow.
    fn reaction_actions(permissions: Permissions, is_direct_message: bool) -> [bool; 4] {
        [
            ReactionAction::List,
            ReactionAction::JoinExisting,
            ReactionAction::AddNew,
            ReactionAction::RemoveOwn,
        ]
        .map(|action| may_react(permissions, is_direct_message, action))
    }

    #[test]
    fn new_emoji_need_add_reactions_and_joining_only_needs_to_see_the_message() {
        let everyone = Permissions::DEFAULT_EVERYONE;
        assert_eq!(reaction_actions(everyone, false), [true; 4]);
        assert_eq!(
            reaction_actions(everyone - Permissions::ADD_REACTIONS, false),
            [true, true, false, true]
        );
        assert_eq!(
            reaction_actions(everyone - Permissions::READ_MESSAGE_HISTORY, false),
            [false, false, false, true],
            "taking one's own back only needs the channel"
        );
        assert_eq!(
            reaction_actions(everyone - Permissions::VIEW_CHANNEL, false),
            [false; 4]
        );
        assert_eq!(reaction_actions(Permissions::all(), false), [true; 4]);
    }

    #[test]
    fn only_message_managers_remove_other_peoples_reactions_and_never_in_conversations() {
        let others = ReactionAction::RemoveOthers;
        let everyone = Permissions::DEFAULT_EVERYONE;
        assert!(!may_react(everyone, false, others));
        assert!(may_react(
            everyone | Permissions::MANAGE_MESSAGES,
            false,
            others
        ));
        assert!(
            !may_react(
                (everyone | Permissions::MANAGE_MESSAGES) - Permissions::READ_MESSAGE_HISTORY,
                false,
                others
            ),
            "they must see the message"
        );
        assert!(may_react(Permissions::all(), false, others));
        assert!(!may_react(Permissions::all(), true, others));
        assert!(!may_react(
            direct_message_permissions(true, false, true),
            true,
            others
        ));
    }

    #[test]
    fn in_conversations_only_participants_who_may_write_react() {
        assert_eq!(
            reaction_actions(direct_message_permissions(true, false, true), true),
            [true; 4]
        );
        assert_eq!(
            reaction_actions(direct_message_permissions(true, false, false), true),
            [true, false, false, true]
        );
        assert_eq!(
            reaction_actions(direct_message_permissions(false, false, true), true),
            [false; 4]
        );
    }

    #[test]
    fn pins_need_manage_messages_in_guilds_and_write_access_in_conversations() {
        assert!(!may_manage_pins(Permissions::DEFAULT_EVERYONE, false));
        assert!(may_manage_pins(
            Permissions::DEFAULT_EVERYONE | Permissions::MANAGE_MESSAGES,
            false
        ));
        assert!(
            !may_manage_pins(Permissions::MANAGE_MESSAGES, false),
            "must view the channel"
        );
        assert!(may_manage_pins(
            direct_message_permissions(true, false, true),
            true
        ));
        assert!(!may_manage_pins(
            direct_message_permissions(true, false, false),
            true
        ));
        assert!(!may_manage_pins(
            direct_message_permissions(false, false, true),
            true
        ));
    }

    #[test]
    fn purges_need_manage_messages_with_the_history_and_never_happen_in_conversations() {
        assert!(!may_purge_messages(Permissions::DEFAULT_EVERYONE));
        assert!(may_purge_messages(
            Permissions::DEFAULT_EVERYONE | Permissions::MANAGE_MESSAGES
        ));
        assert!(
            !may_purge_messages(Permissions::VIEW_CHANNEL | Permissions::MANAGE_MESSAGES),
            "must read the history it deletes"
        );
        for (is_group, may_reach_each_other) in [(false, true), (true, false), (false, false)] {
            assert!(!may_purge_messages(direct_message_permissions(
                true,
                is_group,
                may_reach_each_other
            )));
        }
    }

    #[test]
    fn polls_are_created_and_voted_on_by_readers_and_only_by_reachable_participants() {
        let sends_polls = Permissions::SEND_MESSAGES | Permissions::SEND_POLLS;
        assert!(direct_message_permissions(true, true, false).contains(sends_polls));
        assert!(direct_message_permissions(true, false, true).contains(sends_polls));
        assert!(
            !direct_message_permissions(true, false, false).contains(Permissions::SEND_POLLS),
            "a blocked conversation"
        );
        assert!(may_vote_in_poll(Permissions::DEFAULT_EVERYONE, false));
        assert!(!may_vote_in_poll(Permissions::VIEW_CHANNEL, false));
        assert!(may_vote_in_poll(
            direct_message_permissions(true, false, true),
            true
        ));
        assert!(!may_vote_in_poll(
            direct_message_permissions(true, false, false),
            true
        ));
        assert!(!may_vote_in_poll(
            direct_message_permissions(false, true, true),
            true
        ));
    }

    #[test]
    fn checklists_are_ticked_by_writers_and_edited_by_their_author_or_moderators() {
        let sends = Permissions::SEND_MESSAGES | Permissions::SEND_CHECKLISTS;
        assert!(direct_message_permissions(true, true, false).contains(sends));
        assert!(direct_message_permissions(true, false, true).contains(sends));
        let blocked = direct_message_permissions(true, false, false);
        assert!(!blocked.contains(Permissions::SEND_CHECKLISTS));
        assert!(Permissions::DEFAULT_EVERYONE.contains(Permissions::SEND_CHECKLISTS));

        assert!(may_tick_checklist_items(Permissions::DEFAULT_EVERYONE));
        assert!(!may_tick_checklist_items(
            Permissions::VIEW_CHANNEL | Permissions::READ_MESSAGE_HISTORY
        ));
        assert!(!may_tick_checklist_items(blocked), "a blocked conversation");

        let reads = Permissions::VIEW_CHANNEL | Permissions::READ_MESSAGE_HISTORY;
        assert!(may_edit_tracker(Permissions::DEFAULT_EVERYONE, true));
        assert!(!may_edit_tracker(Permissions::DEFAULT_EVERYONE, false));
        assert!(!may_edit_tracker(reads, true), "a muted author");
        assert!(may_edit_tracker(
            reads | Permissions::MANAGE_MESSAGES,
            false
        ));
        assert!(!may_edit_tracker(blocked, true));
        assert!(!may_edit_tracker(
            direct_message_permissions(true, true, true),
            false
        ));
    }

    #[test]
    fn group_participants_write_whatever_their_relationships_and_outsiders_get_nothing() {
        let writes = Permissions::SEND_MESSAGES | Permissions::ADD_REACTIONS;
        assert!(direct_message_permissions(true, true, false).contains(writes));
        assert!(!direct_message_permissions(true, false, false).contains(writes));
        assert_eq!(
            direct_message_permissions(false, true, true),
            Permissions::empty()
        );
    }

    #[test]
    fn calls_follow_writing_and_never_ring_across_a_block() {
        let reachable = direct_message_permissions(true, false, true);
        let blocked = direct_message_permissions(true, false, false);
        let group = direct_message_permissions(true, true, false);
        let outsider = direct_message_permissions(false, true, true);
        assert!(may_take_part_in_call(reachable));
        assert!(
            !may_take_part_in_call(blocked),
            "a block ends one-to-one calls"
        );
        assert!(
            may_take_part_in_call(group),
            "a group calls whatever its blocks"
        );
        assert!(!may_take_part_in_call(outsider));
        assert!(rings_in_call(false, false));
        assert!(!rings_in_call(true, false), "the caller never rings");
        assert!(!rings_in_call(false, true), "never across a block");
    }

    #[test]
    #[allow(clippy::too_many_lines)] // Every way a role can hand out power, side by side.
    fn self_service_roles_carry_no_power_and_stay_below_their_granter_and_every_staff_role() {
        fn candidate<'a>(role: &'a Role, guild_roles: &'a [Role]) -> SelfServiceCandidate<'a> {
            SelfServiceCandidate {
                role,
                everyone_role_id: GUILD,
                guild_roles,
                overwrite_allows: Permissions::empty(),
            }
        }
        let moderator = RoleManager {
            is_owner: false,
            permissions: Permissions::DEFAULT_EVERYONE.difference(Permissions::STREAM)
                | Permissions::MANAGE_ROLES
                | Permissions::KICK_MEMBERS,
            highest_role_position: 5,
        };
        let owner = RoleManager {
            is_owner: true,
            permissions: Permissions::all(),
            highest_role_position: 0,
        };
        // Staff: the moderator's role at 5, kickers at 4.
        let guild_roles = [
            role(GUILD.raw(), 0, Permissions::DEFAULT_EVERYONE),
            role(40, 4, Permissions::KICK_MEMBERS),
            role(50, 5, Permissions::MANAGE_ROLES),
        ];
        let can = |manager: &RoleManager, role: &Role| {
            manager.can_grant_without_moderation(&candidate(role, &guild_roles))
        };
        let cosmetic = role(10, 3, Permissions::empty());
        let opens_channels = role(
            11,
            2,
            Permissions::VIEW_CHANNEL | Permissions::SEND_MESSAGES,
        );
        assert!(can(&moderator, &cosmetic));
        assert!(can(&moderator, &opens_channels));
        assert!(
            !can(&owner, &role(12, 4, Permissions::empty())),
            "at a staff role's rank, even from the owner"
        );
        assert!(
            !can(&owner, &role(13, 7, Permissions::empty())),
            "a colour above staff would let its holder kick or manage them"
        );
        assert!(
            !can(&moderator, &role(14, 1, Permissions::STREAM)),
            "a permission the granter lacks"
        );
        assert!(
            !can(&moderator, &role(GUILD.raw(), 0, Permissions::empty())),
            "@everyone"
        );
        for dangerous in Permissions::NOT_SELF_ASSIGNABLE.iter() {
            assert!(
                !can(&owner, &role(15, 1, dangerous)),
                "not even the owner hands out {dangerous:?}"
            );
            let moderating_overwrite = SelfServiceCandidate {
                overwrite_allows: dangerous,
                ..candidate(&cosmetic, &guild_roles)
            };
            assert!(
                !owner.can_grant_without_moderation(&moderating_overwrite),
                "nor a role whose overwrite allows {dangerous:?} in a channel"
            );
        }
        let opening_overwrite = SelfServiceCandidate {
            overwrite_allows: Permissions::VIEW_CHANNEL | Permissions::SEND_MESSAGES,
            ..candidate(&cosmetic, &guild_roles)
        };
        assert!(moderator.can_grant_without_moderation(&opening_overwrite));
        assert!(
            !can(
                &moderator,
                &role(16, 1, Permissions::from_bits_retain(1 << 63))
            ),
            "an unknown bit is not self-assignable"
        );
        assert!(can(&owner, &role(17, 3, Permissions::STREAM)));
        let without_manage_roles = RoleManager {
            permissions: Permissions::DEFAULT_EVERYONE,
            ..moderator
        };
        assert!(!can(&without_manage_roles, &cosmetic));
        assert!(
            Permissions::SELF_ASSIGNABLE.contains(moderator.self_assignable_permissions()),
            "the storage's check never lets more through"
        );
        // When everyone may kick, every rank is a power: nothing is self-service any more.
        let everyone_kicks = [
            role(
                GUILD.raw(),
                0,
                Permissions::DEFAULT_EVERYONE | Permissions::KICK_MEMBERS,
            ),
            role(50, 5, Permissions::MANAGE_ROLES),
        ];
        assert!(!owner.can_grant_without_moderation(&SelfServiceCandidate {
            guild_roles: &everyone_kicks,
            ..candidate(&cosmetic, &guild_roles)
        }));
        // Bits that compare no rank leave @everyone out of the staff: mass mentions stay allowed.
        let everyone_mentions = [
            role(
                GUILD.raw(),
                0,
                Permissions::DEFAULT_EVERYONE | Permissions::MENTION_EVERYONE,
            ),
            role(50, 5, Permissions::MANAGE_ROLES),
        ];
        assert!(owner.can_grant_without_moderation(&SelfServiceCandidate {
            guild_roles: &everyone_mentions,
            ..candidate(&cosmetic, &guild_roles)
        }));
        let no_staff = [role(GUILD.raw(), 0, Permissions::DEFAULT_EVERYONE)];
        assert!(owner.can_grant_without_moderation(&SelfServiceCandidate {
            guild_roles: &no_staff,
            ..candidate(&role(18, 9, Permissions::empty()), &guild_roles)
        }));
    }

    #[test]
    fn role_menus_are_managed_by_role_managers_who_read_the_channel() {
        let manager = RoleManager {
            is_owner: false,
            permissions: Permissions::DEFAULT_EVERYONE | Permissions::MANAGE_ROLES,
            highest_role_position: 2,
        };
        let member = RoleManager {
            permissions: Permissions::DEFAULT_EVERYONE,
            ..manager
        };
        assert!(may_manage_role_menu(
            Permissions::DEFAULT_EVERYONE,
            &manager
        ));
        assert!(!may_manage_role_menu(
            Permissions::DEFAULT_EVERYONE,
            &member
        ));
        assert!(
            !may_manage_role_menu(Permissions::SEND_MESSAGES, &manager),
            "a hidden channel"
        );
    }
}

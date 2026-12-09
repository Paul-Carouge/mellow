//! Role menus and roles given on joining (ADR-0069): who may offer which role, the three modes,
//! and the checks a take repeats.

use mellow_protocol::{
    AuditAction, AuditLogQuery, CreateInviteRequest, CreateRoleRequest, JoinRoles,
    MessageHistoryQuery, NewRoleMenu, Permissions, RoleMenuMode, RoleMenuOption,
    SendMessageRequest, Snowflake, UpdateRoleRequest,
};

use super::{Fixture, NOW, event_types, fixture, live_sessions, text};
use crate::domain::guild_rules::GuildRuleViolation;
use crate::domain::guilds::GuildError;
use crate::domain::message_rules::MessageRuleViolation;
use crate::domain::messages::MessageError;
use crate::storage::guild_roles::member_role_ids;

/// The fixture's guild with, from highest to lowest: `Mods` (manages roles), `Kickers` (kicks,
/// a moderation power), `Blue` and `Red` (nothing of their own).
struct Roles {
    mods: Snowflake,
    kickers: Snowflake,
    blue: Snowflake,
    red: Snowflake,
}

async fn roles(fixture: &Fixture) -> Roles {
    let mut ids = Vec::new();
    // Each new role starts just above @everyone: the first created ends highest.
    for (name, permissions) in [
        ("Mods", Permissions::MANAGE_ROLES),
        ("Kickers", Permissions::KICK_MEMBERS),
        ("Blue", Permissions::empty()),
        ("Red", Permissions::empty()),
    ] {
        let role = fixture
            .guilds
            .create_role(
                fixture.owner,
                fixture.guild.id,
                CreateRoleRequest {
                    name: name.into(),
                    color: 0,
                    permissions,
                    is_displayed_separately: false,
                    is_mentionable: false,
                },
                NOW,
            )
            .await
            .unwrap();
        ids.push(role.id);
    }
    Roles {
        mods: ids[0],
        kickers: ids[1],
        blue: ids[2],
        red: ids[3],
    }
}

/// Sets a role's permissions behind the domain's back, as a write racing past its checks would.
async fn force_role_permissions(fixture: &Fixture, role_id: Snowflake, permissions: Permissions) {
    sqlx::query("UPDATE roles SET permissions = ? WHERE id = ?")
        .bind(i64::try_from(permissions.bits()).unwrap())
        .bind(i64::try_from(role_id.raw()).unwrap())
        .execute(fixture.database.writer())
        .await
        .unwrap();
}

fn menu(mode: RoleMenuMode, role_ids: &[Snowflake]) -> NewRoleMenu {
    NewRoleMenu {
        title: "Colours".into(),
        description: String::new(),
        mode,
        options: role_ids
            .iter()
            .map(|role_id| RoleMenuOption {
                role_id: *role_id,
                label: format!("Role {role_id}"),
                emoji: None,
            })
            .collect(),
    }
}

fn menu_request(mode: RoleMenuMode, role_ids: &[Snowflake]) -> SendMessageRequest {
    SendMessageRequest {
        role_menu: Some(menu(mode, role_ids)),
        ..text("")
    }
}

async fn roles_of(fixture: &Fixture, user_id: Snowflake) -> Vec<Snowflake> {
    member_role_ids(&fixture.database, fixture.guild.id, user_id)
        .await
        .unwrap()
}

fn is_missing_permissions<T>(result: &Result<T, MessageError>) -> bool {
    matches!(
        result,
        Err(MessageError::Guild(GuildError::MissingPermissions))
    )
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // One scenario: every refusal, then a menu sent.
async fn role_menus_offer_only_roles_without_power_below_their_sender() {
    let fixture = fixture().await;
    let roles = roles(&fixture).await;
    let (messages, owner, member, general) = (
        &fixture.messages,
        fixture.owner,
        fixture.member,
        fixture.general,
    );
    let without_manage_roles = messages
        .send(
            member,
            general,
            menu_request(RoleMenuMode::Multiple, &[roles.blue]),
            NOW,
        )
        .await;
    fixture
        .guilds
        .add_member_role(owner, fixture.guild.id, member, roles.mods)
        .await
        .unwrap();
    let own_rank = messages
        .send(
            member,
            general,
            menu_request(RoleMenuMode::Multiple, &[roles.blue, roles.mods]),
            NOW,
        )
        .await;
    let kickers_by_owner = messages
        .send(
            owner,
            general,
            menu_request(RoleMenuMode::Multiple, &[roles.kickers]),
            NOW,
        )
        .await;
    let everyone = messages
        .send(
            owner,
            general,
            menu_request(RoleMenuMode::Multiple, &[fixture.guild.id]),
            NOW,
        )
        .await;
    let with_text = messages
        .send(
            owner,
            general,
            SendMessageRequest {
                content: "Hello".into(),
                ..menu_request(RoleMenuMode::Multiple, &[roles.blue])
            },
            NOW,
        )
        .await;
    let sent = messages
        .send(
            member,
            general,
            menu_request(RoleMenuMode::Single, &[roles.blue, roles.red]),
            NOW,
        )
        .await
        .unwrap();
    let edit_as_text = messages
        .edit(
            member,
            general,
            sent.id,
            mellow_protocol::EditMessageRequest {
                content: "x".into(),
            },
            NOW,
        )
        .await;
    let audit = fixture
        .guilds
        .list_audit_log(owner, fixture.guild.id, AuditLogQuery::default())
        .await
        .unwrap();
    let history = messages
        .list_messages(member, general, MessageHistoryQuery::default())
        .await
        .unwrap();
    fixture.database.close().await;

    assert!(is_missing_permissions(&without_manage_roles));
    assert!(
        is_missing_permissions(&own_rank),
        "a role at the sender's rank"
    );
    assert!(
        is_missing_permissions(&kickers_by_owner),
        "not even the owner hands out moderation"
    );
    assert!(is_missing_permissions(&everyone));
    assert!(matches!(
        with_text,
        Err(MessageError::InvalidInput(MessageRuleViolation::RoleMenu))
    ));
    let shown = sent.role_menu.unwrap();
    assert_eq!(shown.mode, RoleMenuMode::Single);
    assert_eq!(shown.revision, 0);
    assert_eq!(sent.content, "");
    assert!(
        matches!(
            edit_as_text,
            Err(MessageError::InvalidInput(
                MessageRuleViolation::TrackerChange
            ))
        ),
        "{edit_as_text:?}"
    );
    assert_eq!(
        history.last().and_then(|message| message.role_menu.clone()),
        Some(shown)
    );
    let entry = audit
        .iter()
        .find(|entry| entry.action == AuditAction::RoleMenuCreate)
        .unwrap();
    assert_eq!(entry.target_id, Some(sent.id));
    assert_eq!(entry.context_id, Some(general));
    assert_eq!(entry.actor_id, Some(member));
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // One scenario: the three modes, closing and editing.
async fn members_take_and_give_back_roles_as_the_menu_mode_says() {
    let fixture = fixture().await;
    let roles = roles(&fixture).await;
    let (messages, owner, member, general) = (
        &fixture.messages,
        fixture.owner,
        fixture.member,
        fixture.general,
    );
    let single = messages
        .send(
            owner,
            general,
            menu_request(RoleMenuMode::Single, &[roles.blue, roles.red]),
            NOW,
        )
        .await
        .unwrap();
    let verification = messages
        .send(
            owner,
            general,
            menu_request(RoleMenuMode::Verification, &[roles.blue]),
            NOW,
        )
        .await
        .unwrap();
    let [mut owner_events, _member_events] = live_sessions(&fixture);
    let took_blue = messages
        .choose_menu_role(member, general, single.id, roles.blue, true)
        .await
        .unwrap();
    let took_red = messages
        .choose_menu_role(member, general, single.id, roles.red, true)
        .await
        .unwrap();
    let again = messages
        .choose_menu_role(member, general, single.id, roles.red, true)
        .await
        .unwrap();
    let take_events = event_types(&mut owner_events);
    let gave_back = messages
        .choose_menu_role(member, general, single.id, roles.red, false)
        .await
        .unwrap();
    let not_offered = messages
        .choose_menu_role(member, general, single.id, roles.mods, true)
        .await;
    messages
        .choose_menu_role(member, general, verification.id, roles.blue, true)
        .await
        .unwrap();
    let verification_give_back = messages
        .choose_menu_role(member, general, verification.id, roles.blue, false)
        .await;
    event_types(&mut owner_events);
    let close_by_member = messages
        .set_role_menu_closed(member, general, single.id, true)
        .await;
    let closed = messages
        .set_role_menu_closed(owner, general, single.id, true)
        .await
        .unwrap();
    let closed_again = messages
        .set_role_menu_closed(owner, general, single.id, true)
        .await
        .unwrap();
    let take_while_closed = messages
        .choose_menu_role(member, general, single.id, roles.red, true)
        .await;
    let close_events = event_types(&mut owner_events);
    messages
        .set_role_menu_closed(owner, general, single.id, false)
        .await
        .unwrap();
    let edited = messages
        .replace_role_menu(
            owner,
            general,
            single.id,
            &NewRoleMenu {
                description: "Now several".into(),
                ..menu(RoleMenuMode::Multiple, &[roles.red])
            },
        )
        .await
        .unwrap();
    let edit_with_moderation = messages
        .replace_role_menu(
            owner,
            general,
            single.id,
            &menu(RoleMenuMode::Multiple, &[roles.kickers]),
        )
        .await;
    let final_roles = roles_of(&fixture, member).await;
    fixture.database.close().await;

    assert_eq!(took_blue.role_ids, [roles.blue]);
    assert_eq!(took_red.role_ids, [roles.red], "one role at a time");
    assert_eq!(again.role_ids, [roles.red]);
    assert_eq!(
        take_events,
        ["GUILD_MEMBER_UPDATE", "GUILD_MEMBER_UPDATE"],
        "nothing for a take that changes nothing"
    );
    assert_eq!(gave_back.role_ids, []);
    assert!(matches!(not_offered, Err(MessageError::MessageNotFound)));
    assert!(matches!(
        verification_give_back,
        Err(MessageError::InvalidInput(
            MessageRuleViolation::RoleMenuVerification
        ))
    ));
    assert!(is_missing_permissions(&close_by_member));
    assert!(closed.is_closed);
    assert_eq!(closed.revision, 1);
    assert_eq!(closed_again.revision, 1, "closing again changes nothing");
    assert!(matches!(
        take_while_closed,
        Err(MessageError::InvalidInput(
            MessageRuleViolation::RoleMenuClosed
        ))
    ));
    assert_eq!(close_events, ["MESSAGE_ROLE_MENU_UPDATE"]);
    assert_eq!(edited.revision, 3);
    assert_eq!(edited.mode, RoleMenuMode::Multiple);
    assert_eq!(edited.description, "Now several");
    assert!(!edited.is_closed);
    assert!(is_missing_permissions(&edit_with_moderation));
    assert_eq!(final_roles, [roles.blue], "the verification menu's");
}

#[tokio::test]
async fn every_take_checks_the_role_and_the_menu_granter_again() {
    let fixture = fixture().await;
    let roles = roles(&fixture).await;
    let (messages, owner, member, outsider, general) = (
        &fixture.messages,
        fixture.owner,
        fixture.member,
        fixture.outsider,
        fixture.general,
    );
    let guild_id = fixture.guild.id;
    let invite = fixture
        .guilds
        .create_invite(owner, guild_id, CreateInviteRequest::default(), NOW)
        .await
        .unwrap();
    fixture
        .guilds
        .join_with_invite(outsider, &invite.code, NOW)
        .await
        .unwrap();
    fixture
        .guilds
        .add_member_role(owner, guild_id, member, roles.mods)
        .await
        .unwrap();
    let by_moderator = messages
        .send(
            member,
            general,
            menu_request(RoleMenuMode::Multiple, &[roles.red]),
            NOW,
        )
        .await
        .unwrap();
    let by_owner = messages
        .send(
            owner,
            general,
            menu_request(RoleMenuMode::Multiple, &[roles.blue, roles.red]),
            NOW,
        )
        .await
        .unwrap();
    fixture
        .guilds
        .remove_member_role(owner, guild_id, member, roles.mods)
        .await
        .unwrap();
    let granter_demoted = messages
        .choose_menu_role(outsider, general, by_moderator.id, roles.red, true)
        .await;
    // The domain now refuses this change (`no_role_change_lifts_an_offered_role_to_a_staff_rank`):
    // write it as a race past that check would, so the take's own checks are what is tested.
    force_role_permissions(&fixture, roles.blue, Permissions::MANAGE_MESSAGES).await;
    let role_gained_power = messages
        .choose_menu_role(outsider, general, by_owner.id, roles.blue, true)
        .await;
    fixture
        .guilds
        .delete_role(owner, guild_id, roles.red)
        .await
        .unwrap();
    let deleted_role = messages
        .choose_menu_role(outsider, general, by_owner.id, roles.red, true)
        .await;
    let history = messages
        .list_messages(outsider, general, MessageHistoryQuery::default())
        .await
        .unwrap();
    let outsider_roles = roles_of(&fixture, outsider).await;
    fixture.database.close().await;

    assert!(is_missing_permissions(&granter_demoted));
    assert!(is_missing_permissions(&role_gained_power));
    assert!(matches!(deleted_role, Err(MessageError::MessageNotFound)));
    let menu = history
        .iter()
        .find(|message| message.id == by_owner.id)
        .and_then(|message| message.role_menu.clone())
        .unwrap();
    assert_eq!(
        menu.options
            .iter()
            .map(|option| option.role_id)
            .collect::<Vec<_>>(),
        [roles.blue],
        "a deleted role's option goes with it"
    );
    assert_eq!(outsider_roles, []);
}

#[tokio::test]
async fn new_members_get_the_join_roles_their_granter_may_still_hand_out() {
    let fixture = fixture().await;
    let roles = roles(&fixture).await;
    let (guilds, owner, member, outsider) = (
        &fixture.guilds,
        fixture.owner,
        fixture.member,
        fixture.outsider,
    );
    let guild_id = fixture.guild.id;
    let set = |role_ids: Vec<Snowflake>| JoinRoles { role_ids };
    let read_by_member = guilds.join_roles(member, guild_id).await;
    let moderation = guilds
        .set_join_roles(owner, guild_id, set(vec![roles.kickers]))
        .await;
    let repeated = guilds
        .set_join_roles(owner, guild_id, set(vec![roles.blue, roles.blue]))
        .await;
    let everyone = guilds
        .set_join_roles(owner, guild_id, set(vec![guild_id]))
        .await;
    let saved = guilds
        .set_join_roles(owner, guild_id, set(vec![roles.red, roles.blue]))
        .await
        .unwrap();
    let invite = guilds
        .create_invite(owner, guild_id, CreateInviteRequest::default(), NOW)
        .await
        .unwrap();
    guilds
        .join_with_invite(outsider, &invite.code, NOW)
        .await
        .unwrap();
    let first_join = roles_of(&fixture, outsider).await;
    guilds.leave_guild(outsider, guild_id).await.unwrap();
    let refused_update = guilds
        .update_role(
            owner,
            guild_id,
            roles.blue,
            UpdateRoleRequest {
                permissions: Some(Permissions::BAN_MEMBERS),
                ..UpdateRoleRequest::default()
            },
        )
        .await;
    // As a race past that refusal would: the join's own checks are what is tested.
    force_role_permissions(&fixture, roles.blue, Permissions::BAN_MEMBERS).await;
    guilds
        .join_with_invite(outsider, &invite.code, NOW)
        .await
        .unwrap();
    let second_join = roles_of(&fixture, outsider).await;
    let audit = guilds
        .list_audit_log(owner, guild_id, AuditLogQuery::default())
        .await
        .unwrap();
    fixture.database.close().await;

    assert!(matches!(
        read_by_member,
        Err(GuildError::MissingPermissions)
    ));
    assert!(matches!(moderation, Err(GuildError::MissingPermissions)));
    for refused in [repeated, everyone] {
        assert!(matches!(
            refused,
            Err(GuildError::InvalidInput(GuildRuleViolation::JoinRoles))
        ));
    }
    assert_eq!(saved.role_ids, [roles.red, roles.blue], "by position");
    assert_eq!(first_join, [roles.red, roles.blue]);
    assert!(matches!(
        refused_update,
        Err(GuildError::OfferedRoleAboveStaff)
    ));
    assert_eq!(second_join, [roles.red], "Blue now bans");
    assert!(
        audit
            .iter()
            .any(|entry| entry.action == AuditAction::JoinRolesUpdate)
    );
}

/// A role with no power of its own, created last so it sits just above @everyone, then moved to
/// the top of the guild: above `Mods` and `Kickers`.
async fn cosmetic_role_above_staff(fixture: &Fixture, roles: &Roles) -> Snowflake {
    let rainbow = fixture
        .guilds
        .create_role(
            fixture.owner,
            fixture.guild.id,
            CreateRoleRequest {
                name: "Rainbow".into(),
                color: 0x00ff_00ff,
                permissions: Permissions::empty(),
                is_displayed_separately: false,
                is_mentionable: false,
            },
            NOW,
        )
        .await
        .unwrap();
    fixture
        .guilds
        .reorder_roles(
            fixture.owner,
            fixture.guild.id,
            mellow_protocol::ReorderRolesRequest {
                role_ids: vec![roles.red, roles.blue, roles.kickers, roles.mods, rainbow.id],
            },
        )
        .await
        .unwrap();
    rainbow.id
}

#[tokio::test]
async fn a_self_service_role_never_ranks_at_or_above_a_staff_role() {
    let fixture = fixture().await;
    let roles = roles(&fixture).await;
    let rainbow = cosmetic_role_above_staff(&fixture, &roles).await;
    let (messages, owner, general) = (&fixture.messages, fixture.owner, fixture.general);
    let menu_by_owner = messages
        .send(
            owner,
            general,
            menu_request(RoleMenuMode::Multiple, &[rainbow]),
            NOW,
        )
        .await;
    let join_roles_by_owner = fixture
        .guilds
        .set_join_roles(
            owner,
            fixture.guild.id,
            JoinRoles {
                role_ids: vec![rainbow],
            },
        )
        .await;
    fixture.database.close().await;

    assert!(
        is_missing_permissions(&menu_by_owner),
        "rank is power: a colour above Kickers would let a moderator kick them"
    );
    assert!(matches!(
        join_roles_by_owner,
        Err(GuildError::MissingPermissions)
    ));
}

#[tokio::test]
async fn a_role_whose_channel_overwrite_grants_power_is_never_self_service() {
    use mellow_protocol::{OverwriteKind, SetPermissionOverwriteRequest};

    let fixture = fixture().await;
    let roles = roles(&fixture).await;
    let (messages, owner, member, general) = (
        &fixture.messages,
        fixture.owner,
        fixture.member,
        fixture.general,
    );
    let menu = messages
        .send(
            owner,
            general,
            menu_request(RoleMenuMode::Multiple, &[roles.blue]),
            NOW,
        )
        .await
        .unwrap();
    let refused_overwrite = fixture
        .guilds
        .set_permission_overwrite(
            owner,
            general,
            roles.blue,
            SetPermissionOverwriteRequest {
                kind: OverwriteKind::Role,
                allow: Permissions::MANAGE_MESSAGES,
                deny: Permissions::empty(),
            },
        )
        .await;
    // As a race past that refusal would: the take's own checks are what is tested.
    sqlx::query(
        "INSERT INTO channel_permission_overwrites (channel_id, target_id, target_kind, allow, deny) \
         VALUES (?, ?, 'role', 64, 0)",
    )
    .bind(i64::try_from(general.raw()).unwrap())
    .bind(i64::try_from(roles.blue.raw()).unwrap())
    .execute(fixture.database.writer())
    .await
    .unwrap();
    let take = messages
        .choose_menu_role(member, general, menu.id, roles.blue, true)
        .await;
    let new_menu = messages
        .send(
            owner,
            general,
            menu_request(RoleMenuMode::Multiple, &[roles.blue]),
            NOW,
        )
        .await;
    fixture.database.close().await;

    assert!(matches!(
        refused_overwrite,
        Err(GuildError::OfferedRoleAboveStaff)
    ));
    assert!(is_missing_permissions(&take), "moderates #general");
    assert!(is_missing_permissions(&new_menu));
}

#[tokio::test]
async fn opening_a_menu_again_needs_its_roles_and_makes_the_opener_its_granter() {
    let fixture = fixture().await;
    let roles = roles(&fixture).await;
    let (messages, owner, member, general) = (
        &fixture.messages,
        fixture.owner,
        fixture.member,
        fixture.general,
    );
    let guild_id = fixture.guild.id;
    // The moderator lacks STREAM, so a role carrying it is the owner's alone to hand out.
    fixture
        .guilds
        .update_role(
            owner,
            guild_id,
            guild_id,
            UpdateRoleRequest {
                permissions: Some(Permissions::DEFAULT_EVERYONE.difference(Permissions::STREAM)),
                ..UpdateRoleRequest::default()
            },
        )
        .await
        .unwrap();
    fixture
        .guilds
        .update_role(
            owner,
            guild_id,
            roles.blue,
            UpdateRoleRequest {
                permissions: Some(Permissions::STREAM),
                ..UpdateRoleRequest::default()
            },
        )
        .await
        .unwrap();
    fixture
        .guilds
        .add_member_role(owner, guild_id, member, roles.mods)
        .await
        .unwrap();
    let menu = messages
        .send(
            owner,
            general,
            menu_request(RoleMenuMode::Multiple, &[roles.blue, roles.red]),
            NOW,
        )
        .await
        .unwrap();
    messages
        .set_role_menu_closed(owner, general, menu.id, true)
        .await
        .unwrap();
    let reopened_by_moderator = messages
        .set_role_menu_closed(member, general, menu.id, false)
        .await;
    let audit = fixture
        .guilds
        .list_audit_log(owner, guild_id, AuditLogQuery::default())
        .await
        .unwrap();
    fixture.database.close().await;

    assert!(
        is_missing_permissions(&reopened_by_moderator),
        "Blue streams, which the moderator cannot hand out"
    );
    assert_eq!(
        audit
            .iter()
            .filter(|entry| entry.action == AuditAction::RoleMenuUpdate)
            .count(),
        1,
        "only the owner's close"
    );
}

#[tokio::test]
async fn role_menu_and_join_role_updates_record_the_roles_before_and_after() {
    use mellow_protocol::AuditChangeKey;

    let fixture = fixture().await;
    let roles = roles(&fixture).await;
    let (messages, owner, general) = (&fixture.messages, fixture.owner, fixture.general);
    let guild_id = fixture.guild.id;
    let sent = messages
        .send(
            owner,
            general,
            menu_request(RoleMenuMode::Multiple, &[roles.blue]),
            NOW,
        )
        .await
        .unwrap();
    messages
        .replace_role_menu(
            owner,
            general,
            sent.id,
            &menu(RoleMenuMode::Multiple, &[roles.red, roles.blue]),
        )
        .await
        .unwrap();
    for role_ids in [vec![roles.blue], vec![roles.red]] {
        fixture
            .guilds
            .set_join_roles(owner, guild_id, JoinRoles { role_ids })
            .await
            .unwrap();
    }
    let audit = fixture
        .guilds
        .list_audit_log(owner, guild_id, AuditLogQuery::default())
        .await
        .unwrap();
    fixture.database.close().await;

    let roles_change = |action: AuditAction| {
        audit
            .iter()
            .filter(|entry| entry.action == action)
            .map(|entry| {
                entry
                    .changes
                    .iter()
                    .find(|change| change.key == AuditChangeKey::Roles)
                    .map(|change| (change.old_value.clone(), change.new_value.clone()))
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(
        roles_change(AuditAction::RoleMenuUpdate),
        [Some((
            roles.blue.to_string(),
            format!("{},{}", roles.red, roles.blue)
        ))]
    );
    // Newest first.
    assert_eq!(
        roles_change(AuditAction::JoinRolesUpdate),
        [
            Some((roles.blue.to_string(), roles.red.to_string())),
            Some((String::new(), roles.blue.to_string())),
        ]
    );
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // Every way a role change could lift an offered role, side by side.
async fn no_role_change_lifts_an_offered_role_to_a_staff_rank() {
    use mellow_protocol::{OverwriteKind, ReorderRolesRequest, SetPermissionOverwriteRequest};

    let fixture = fixture().await;
    let roles = roles(&fixture).await;
    let (messages, guilds, owner, general) = (
        &fixture.messages,
        &fixture.guilds,
        fixture.owner,
        fixture.general,
    );
    let guild_id = fixture.guild.id;
    // Blue (2) is offered by a menu, closed afterwards; Red (1) is given on joining.
    let menu = messages
        .send(
            owner,
            general,
            menu_request(RoleMenuMode::Multiple, &[roles.blue]),
            NOW,
        )
        .await
        .unwrap();
    messages
        .set_role_menu_closed(owner, general, menu.id, true)
        .await
        .unwrap();
    guilds
        .set_join_roles(
            owner,
            guild_id,
            JoinRoles {
                role_ids: vec![roles.red],
            },
        )
        .await
        .unwrap();
    let is_refused =
        |result: Result<_, GuildError>| matches!(result, Err(GuildError::OfferedRoleAboveStaff));
    let blue_above_kickers = guilds
        .reorder_roles(
            owner,
            guild_id,
            ReorderRolesRequest {
                role_ids: vec![roles.red, roles.kickers, roles.blue, roles.mods],
            },
        )
        .await;
    let red_kicks = guilds
        .update_role(
            owner,
            guild_id,
            roles.red,
            UpdateRoleRequest {
                permissions: Some(Permissions::KICK_MEMBERS),
                ..UpdateRoleRequest::default()
            },
        )
        .await;
    let everyone_bans = guilds
        .update_role(
            owner,
            guild_id,
            guild_id,
            UpdateRoleRequest {
                permissions: Some(Permissions::DEFAULT_EVERYONE | Permissions::BAN_MEMBERS),
                ..UpdateRoleRequest::default()
            },
        )
        .await;
    // A new staff role starts just above @everyone, below Red and Blue.
    let new_moderators = guilds
        .create_role(
            owner,
            guild_id,
            CreateRoleRequest {
                name: "Helpers".into(),
                color: 0,
                permissions: Permissions::MANAGE_MESSAGES,
                is_displayed_separately: false,
                is_mentionable: false,
            },
            NOW,
        )
        .await;
    let blue_moderates_general = guilds
        .set_permission_overwrite(
            owner,
            general,
            roles.blue,
            SetPermissionOverwriteRequest {
                kind: OverwriteKind::Role,
                allow: Permissions::MANAGE_MESSAGES,
                deny: Permissions::empty(),
            },
        )
        .await;
    // Changes that keep every offered role below the staff go through.
    let harmless_reorder = guilds
        .reorder_roles(
            owner,
            guild_id,
            ReorderRolesRequest {
                role_ids: vec![roles.blue, roles.red, roles.kickers, roles.mods],
            },
        )
        .await;
    let harmless_role = guilds
        .create_role(
            owner,
            guild_id,
            CreateRoleRequest {
                name: "Green".into(),
                color: 0,
                permissions: Permissions::STREAM,
                is_displayed_separately: false,
                is_mentionable: false,
            },
            NOW,
        )
        .await;
    let blue_opens_general = guilds
        .set_permission_overwrite(
            owner,
            general,
            roles.blue,
            SetPermissionOverwriteRequest {
                kind: OverwriteKind::Role,
                allow: Permissions::VIEW_CHANNEL,
                deny: Permissions::empty(),
            },
        )
        .await;
    fixture.database.close().await;

    assert!(
        is_refused(blue_above_kickers.map(|_| ())),
        "a menu's role moved above staff"
    );
    assert!(
        is_refused(red_kicks.map(|_| ())),
        "a join role becomes staff"
    );
    assert!(
        is_refused(everyone_bans.map(|_| ())),
        "every rank would be a power"
    );
    assert!(
        is_refused(new_moderators.map(|_| ())),
        "staff created below offered roles"
    );
    assert!(
        is_refused(blue_moderates_general.map(|_| ())),
        "an offered role moderates a channel"
    );
    assert!(harmless_reorder.is_ok());
    assert!(harmless_role.is_ok());
    assert!(blue_opens_general.is_ok());
}

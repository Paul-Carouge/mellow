//! The member side sheet (`MemberList.svelte`, DESIGN.md §5.7, ADR-0022 §1): roles displayed
//! separately first, then Online and Offline, by name; offline avatars dimmed while names keep
//! full contrast. Docked beside the conversation where it fits, over it otherwise. Choosing a
//! member opens their profile modal; resting the pointer or keyboard focus on them shows their
//! hover card beside the sheet (`profile_surfaces`, DESIGN.md §5.7.1 to §5.7.3). The sheet always
//! stays the list.

use gpui::{
    AnyElement, Context, ElementId, FontWeight, InteractiveElement as _, IntoElement, KeyDownEvent,
    MouseButton, ParentElement as _, Role, SharedString, StatefulInteractiveElement as _,
    Styled as _, Window, div, prelude::FluentBuilder as _,
};
use mellow_client_core::shared_logic::format::display_name;
use mellow_client_core::shared_logic::member_order::{
    MemberListGroupKind, can_member_view_channel, member_list_groups,
    members_sorted_by_display_name,
};
use mellow_client_core::shared_logic::role_colors::{highest_coloured_role, readable_role_colour};
use mellow_client_core::shared_logic::role_icons::highest_role_with_icon;
use mellow_protocol::{PresenceStatus, PublicUser, Role as GuildRole};

use super::{DuskShell, profile_picture};
use crate::components::{
    Avatar, AvatarPerson, Button, IconButton, LiveRegion as _, Tooltip, bounds_recorder, icon,
    inset_focus_ring, is_context_menu_keystroke, is_focus_visible, lip_shadow,
    menu_origin_at_pointer, menu_origin_beside_remembered, remembered_bounds,
    remembered_focus_handle, remembered_hover, role_icon, settings_rule, with_type,
};
use crate::home::group_sheet::group_sheet_rows;
use crate::home::{PersonMenuRequest, conversation_display_name, presence_name, shown_presence};
use crate::i18n::strings;
use crate::profile_surfaces::{
    HoverCardPlacement, ProfileHoverTrigger, close_profile_hover_card, enter_profile_trigger,
    follow_keyboard_focus, leave_profile_trigger, open_profile_modal,
};
use crate::session::MembersLoad;
use crate::theme::icons::IconName;
use crate::theme::tokens::{
    COMPONENT_CHAT_HEADER_BUTTON_SIZE, COMPONENT_CHAT_HEADER_HEIGHT,
    COMPONENT_CHAT_HEADER_ICON_SIZE, COMPONENT_MEMBER_CARD_AVATAR_SIZE,
    COMPONENT_MEMBER_CARD_CROWN_SIZE, COMPONENT_MEMBER_CARD_GAP,
    COMPONENT_MEMBER_CARD_GROUP_COUNT_HEIGHT, COMPONENT_MEMBER_CARD_GROUP_DOT_SIZE,
    COMPONENT_MEMBER_CARD_GROUP_GAP, COMPONENT_MEMBER_CARD_GROUP_MARGIN_BOTTOM,
    COMPONENT_MEMBER_CARD_GROUP_MARGIN_TOP, COMPONENT_MEMBER_CARD_GROUP_PILL_GAP,
    COMPONENT_MEMBER_CARD_GROUP_PILL_PADDING_BLOCK, COMPONENT_MEMBER_CARD_GROUP_PILL_PADDING_END,
    COMPONENT_MEMBER_CARD_GROUP_PILL_PADDING_START, COMPONENT_MEMBER_CARD_LIP_HEIGHT,
    COMPONENT_MEMBER_CARD_MARGIN_INLINE, COMPONENT_MEMBER_CARD_PADDING_BLOCK,
    COMPONENT_MEMBER_CARD_PADDING_END, COMPONENT_MEMBER_CARD_PADDING_START,
    COMPONENT_MEMBER_CARD_RADIUS, COMPONENT_MEMBER_CARD_SPACING, COMPONENT_ROLE_ICON_GAP,
    COMPONENT_ROLE_ICON_GROUP_SIZE, COMPONENT_ROLE_ICON_MEMBER_SIZE,
    COMPONENT_SERVER_SETTINGS_COUNT_PADDING_INLINE, COMPONENT_SERVER_SETTINGS_RULE_DOT_SIZE,
    COMPONENT_SIDE_SHEET_RADIUS, SPACE_2XS, SPACE_MD, SPACE_SM, SPACE_XS, TYPE_BODY, TYPE_BODY_SM,
    TYPE_CATEGORY, TYPE_HEADING_MD, TYPE_MEMBER_NAME,
};
use crate::theme::{color, length, theme};

/// What a member row shows, read out of the state before drawing (which needs the context
/// mutably).
struct MemberRowFacts<'g> {
    user: PublicUser,
    presence: PresenceStatus,
    custom_status: Option<String>,
    /// `0xRRGGBB`, readable on a hovered row; `None` keeps the text colour.
    name_colour: Option<u32>,
    /// The member's highest role with an icon, from the open server's roles.
    icon_role: Option<&'g GuildRole>,
    /// The server's owner: a crown after their name, and "owner" in their label.
    is_owner: bool,
}

impl DuskShell {
    /// "Members of Rust", or of the open group.
    pub(super) fn member_sheet_label(&self, cx: &gpui::App) -> String {
        let strings = strings(cx);
        let state = self.session.read(cx).state();
        let Some(place_id) = self.member_sheet_place_id(cx) else {
            return String::new();
        };
        if let Some(guild) = state.guild(place_id) {
            return strings.shell().members_of(&guild.name);
        }
        state
            .direct_message_channel(place_id)
            .map(|group| {
                let current_user_id = state.current_user().map(|user| user.id);
                strings.shell().members_of(&conversation_display_name(
                    group,
                    current_user_id,
                    strings,
                ))
            })
            .unwrap_or_default()
    }

    /// `width` is the docked width; `None` is the overlay, at the token width or (`is_full_window`)
    /// across the window.
    #[allow(clippy::too_many_lines)] // One element tree, in the order it is drawn.
    pub(super) fn render_member_sheet(
        &mut self,
        width: Option<f32>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let tokens = theme(cx);
        let strings = strings(cx);
        // The column a member's hover card keeps clear of.
        let sheet_bounds = remembered_bounds(&ElementId::from("side-sheet"), window, cx);
        let state = self.session.read(cx).state();
        let guild = self
            .member_sheet_place_id(cx)
            .and_then(|guild_id| state.guild(guild_id))
            .cloned();
        let group = self
            .member_sheet_place_id(cx)
            .and_then(|group_id| state.direct_message_channel(group_id))
            .filter(|_| guild.is_none())
            .cloned();
        let sheet_label = self.member_sheet_label(cx);
        let heading = if group.is_some() {
            strings.groups().members()
        } else {
            strings.members().members()
        };
        let entity = cx.entity();
        let has_call_view = self.call_view.is_some();
        let body: Vec<AnyElement> = match &guild {
            None => group
                .map(|group| group_sheet_rows(&self.home, &self.session, &group, window, cx))
                .unwrap_or_default(),
            Some(guild) => {
                let members = state.members(guild.id);
                let load = self.session.read(cx).members_load(guild.id);
                if members.is_empty() && load == Some(MembersLoad::Failed) {
                    let guild_id = guild.id;
                    let session = self.session.clone();
                    vec![
                        div()
                            .id("members-failed")
                            .live_assertive(strings.members().load_failed())
                            .px(length(SPACE_MD))
                            .pt(length(SPACE_XS))
                            .flex()
                            .flex_col()
                            .items_start()
                            .gap(length(SPACE_SM))
                            .child(
                                with_type(div(), TYPE_BODY)
                                    .text_color(color(tokens.color_text_muted))
                                    .child(strings.members().load_failed()),
                            )
                            .child(
                                Button::new("members-try-again", strings.common().try_again())
                                    .on_click(move |_, cx| {
                                        session.update(cx, |session, cx| {
                                            session.load_members(guild_id, true, cx);
                                        });
                                    }),
                            )
                            .into_any_element(),
                    ]
                } else if members.is_empty() {
                    vec![
                        with_type(div(), TYPE_BODY)
                            .id("members-loading")
                            .live_polite(strings.members().loading())
                            .px(length(SPACE_MD))
                            .pt(length(SPACE_XS))
                            .text_color(color(tokens.color_text_muted))
                            .child(strings.members().loading())
                            .into_any_element(),
                    ]
                } else {
                    // A private channel lists only the people who see it, as on Discord. A channel
                    // without overwrites shows everyone, with no permission sums per member.
                    // shortcut: a guild whose @everyone cannot view channels still lists everyone
                    // in its public ones; filter those too if such guilds appear.
                    let open_channel = match self.navigation.place() {
                        Some(crate::navigation::Place::Server {
                            channel_id: Some(channel_id),
                            ..
                        }) => state
                            .guild_channel(channel_id)
                            .filter(|channel| !channel.permission_overwrites.is_empty()),
                        _ => None,
                    };
                    let seeing: Vec<_> = members
                        .iter()
                        .filter(|member| {
                            open_channel.is_none_or(|channel| {
                                can_member_view_channel(
                                    member,
                                    guild.id,
                                    guild.owner_id,
                                    &guild.roles,
                                    &channel.permission_overwrites,
                                )
                            })
                        })
                        .cloned()
                        .collect();
                    let sorted = members_sorted_by_display_name(&seeing);
                    let is_online = |user_id| state.presence_of(user_id) != PresenceStatus::Offline;
                    // Role colours on names, readable on a hovered card, the sheet's least
                    // contrasting background, in this theme (DESIGN.md §2.3).
                    let surface = tokens.component_member_card_background_hover >> 8;
                    let readable_role_colours = &mut self.readable_role_colours;
                    // Read out of the state first: drawing a row needs the context mutably.
                    let groups: Vec<_> = member_list_groups(&sorted, &guild.roles, is_online)
                        .into_iter()
                        .map(|group| {
                            let people: Vec<_> = group
                                .members
                                .iter()
                                .map(|member| {
                                    let user_id = member.user.id;
                                    MemberRowFacts {
                                        user: member.user.clone(),
                                        presence: state.presence_of(user_id),
                                        custom_status: state
                                            .custom_status_of(user_id)
                                            .map(str::to_owned),
                                        name_colour: highest_coloured_role(
                                            &guild.roles,
                                            &member.role_ids,
                                        )
                                        .map(|role| {
                                            *readable_role_colours
                                                .entry((role.color, surface))
                                                .or_insert_with(|| {
                                                    readable_role_colour(role.color, surface)
                                                })
                                        }),
                                        // Beside the name (ADR-0050).
                                        icon_role: highest_role_with_icon(
                                            &guild.roles,
                                            &member.role_ids,
                                        ),
                                        is_owner: user_id == guild.owner_id,
                                    }
                                })
                                .collect();
                            (group.kind, people)
                        })
                        .collect();
                    // shortcut: every row is built and its pictures loaded, off-screen ones too,
                    // so an animated role icon or avatar keeps redrawing the shell; move to a
                    // virtualised `list` (rows and headings differ in height) when large servers
                    // or animated icons show in profiling.
                    let mut rows = Vec::new();
                    for (kind, people) in groups {
                        // The id follows the group, not its heading: two roles may share a name.
                        let (heading, id) = match kind {
                            MemberListGroupKind::Role(role) => (
                                role.name.clone(),
                                ElementId::NamedInteger("member-group-role".into(), role.id.raw()),
                            ),
                            MemberListGroupKind::Online => (
                                strings.common().online().to_owned(),
                                ElementId::from("member-group-online"),
                            ),
                            MemberListGroupKind::Offline => (
                                strings.common().offline().to_owned(),
                                ElementId::from("member-group-offline"),
                            ),
                        };
                        let count = people.len();
                        // The role's colour, else the status colour of Online and Offline.
                        let dot_colour = match kind {
                            MemberListGroupKind::Role(role) if role.color != 0 => {
                                color((role.color << 8) | 0xFF)
                            }
                            MemberListGroupKind::Role(_) => {
                                color(tokens.component_roles_neutral_color)
                            }
                            MemberListGroupKind::Online => color(tokens.color_status_online),
                            MemberListGroupKind::Offline => color(tokens.color_status_offline),
                        };
                        // A pill with the group's colour and name, a dotted rule, then the count
                        // in its own pill (owner's mockup 8B, 2026-12-08); sentence case
                        // (ADR-0022 §3).
                        rows.push(
                            with_type(div(), TYPE_CATEGORY)
                                .id(id)
                                .role(Role::Heading)
                                .aria_level(3)
                                .aria_label(strings.members().group_label(
                                    &heading,
                                    i64::try_from(count).unwrap_or(i64::MAX),
                                ))
                                .mx(length(COMPONENT_MEMBER_CARD_MARGIN_INLINE))
                                .mt(length(COMPONENT_MEMBER_CARD_GROUP_MARGIN_TOP))
                                .mb(length(COMPONENT_MEMBER_CARD_GROUP_MARGIN_BOTTOM))
                                .flex()
                                .items_center()
                                .gap(length(COMPONENT_MEMBER_CARD_GROUP_GAP))
                                .font_weight(FontWeight::BOLD)
                                .child(
                                    // "[dot] [icon] Administrateur": the role's icon before its
                                    // name, at the heading's text size; nothing when it has none.
                                    div()
                                        .min_w_0()
                                        .flex()
                                        .items_center()
                                        .gap(length(COMPONENT_MEMBER_CARD_GROUP_PILL_GAP))
                                        .rounded_full()
                                        .bg(color(
                                            tokens.component_member_card_group_pill_background,
                                        ))
                                        .pl(length(COMPONENT_MEMBER_CARD_GROUP_PILL_PADDING_START))
                                        .pr(length(COMPONENT_MEMBER_CARD_GROUP_PILL_PADDING_END))
                                        .py(length(COMPONENT_MEMBER_CARD_GROUP_PILL_PADDING_BLOCK))
                                        .text_color(color(
                                            tokens.component_member_card_group_pill_text,
                                        ))
                                        .child(
                                            div()
                                                .flex_none()
                                                .size(length(COMPONENT_MEMBER_CARD_GROUP_DOT_SIZE))
                                                .rounded_full()
                                                .bg(dot_colour),
                                        )
                                        .children(match kind {
                                            MemberListGroupKind::Role(role) => role_icon(
                                                role,
                                                COMPONENT_ROLE_ICON_GROUP_SIZE,
                                                window,
                                                cx,
                                            ),
                                            _ => None,
                                        })
                                        .child(div().min_w_0().child(heading)),
                                )
                                .child(
                                    settings_rule(cx)
                                        .flex_1()
                                        .min_w(length(SPACE_XS))
                                        .h(length(COMPONENT_SERVER_SETTINGS_RULE_DOT_SIZE)),
                                )
                                .child(
                                    div()
                                        .flex_none()
                                        .h(length(COMPONENT_MEMBER_CARD_GROUP_COUNT_HEIGHT))
                                        .min_w(length(COMPONENT_MEMBER_CARD_GROUP_COUNT_HEIGHT))
                                        .px(length(COMPONENT_SERVER_SETTINGS_COUNT_PADDING_INLINE))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .rounded_full()
                                        .bg(color(
                                            tokens.component_server_settings_count_background,
                                        ))
                                        .text_color(color(
                                            tokens.component_server_settings_count_text,
                                        ))
                                        .child(count.to_string()),
                                )
                                .into_any_element(),
                        );
                        for MemberRowFacts {
                            user,
                            presence,
                            custom_status,
                            name_colour,
                            icon_role,
                            is_owner,
                        } in people
                        {
                            let user = &user;
                            let name = display_name(user).to_owned();
                            let mut label = strings.members().member_label(
                                &name,
                                presence_name(strings, presence),
                                is_owner,
                                custom_status.as_deref(),
                            );
                            if let Some(role) = icon_role {
                                label = format!("{label}, {}", role.name);
                            }
                            let row_id = ElementId::from(("member-row", user.id.raw()));
                            let focus_handle = remembered_focus_handle(&row_id, window, cx);
                            let hover = remembered_hover(&row_id, window, cx);
                            let is_hovered = *hover.read(cx);
                            let is_ring_shown = is_focus_visible(&focus_handle, window);
                            let picture = user.avatar.map(|image| {
                                profile_picture(
                                    image,
                                    COMPONENT_MEMBER_CARD_AVATAR_SIZE,
                                    is_hovered || focus_handle.contains_focused(window, cx),
                                    window,
                                    cx,
                                )
                            });
                            let user_id = user.id;
                            let row_bounds = remembered_bounds(&row_id, window, cx);
                            let hover_trigger = ProfileHoverTrigger {
                                user: user.clone(),
                                placement: HoverCardPlacement::Beside,
                                anchor: row_bounds.downgrade(),
                                column: Some(sheet_bounds.downgrade()),
                                opener: Some(focus_handle.clone()),
                            };
                            follow_keyboard_focus(
                                &row_id,
                                &focus_handle,
                                hover_trigger.clone(),
                                window,
                                cx,
                            );
                            let open_menu = {
                                let entity = entity.clone();
                                let user = user.clone();
                                let opener = focus_handle.clone();
                                let row_bounds = row_bounds.clone();
                                // At the pointer, else beside the row (Shift+F10, the Menu key).
                                move |at: Option<gpui::Point<gpui::Pixels>>,
                                      window: &mut Window,
                                      cx: &mut gpui::App| {
                                    let origin = match at {
                                        Some(position) => Some(menu_origin_at_pointer(position)),
                                        None => menu_origin_beside_remembered(&row_bounds, cx),
                                    };
                                    let Some(origin) = origin else {
                                        return false;
                                    };
                                    close_profile_hover_card(cx);
                                    let request = PersonMenuRequest {
                                        opener: Some(opener.clone()),
                                        ..PersonMenuRequest::new(user.clone(), origin)
                                    };
                                    entity.update(cx, |shell, cx| {
                                        shell.home.update(cx, |home, cx| {
                                            home.open_person_menu(request, window, cx);
                                        });
                                    });
                                    true
                                }
                            };
                            let open_menu_by_key = open_menu.clone();
                            // Online: a raised card on its lip; offline: a hollow without one, the
                            // face dimmed while the names keep their contrast (owner's mockup 8B).
                            let is_offline = presence == PresenceStatus::Offline;
                            let surface = color(if is_hovered {
                                tokens.component_member_card_background_hover
                            } else if is_offline {
                                tokens.component_member_card_background_offline
                            } else {
                                tokens.component_member_card_background
                            });
                            let row = div()
                                .debug_selector(move || format!("member-row-{}", user_id.raw()))
                                .id(row_id)
                                .role(Role::Button)
                                .aria_label(label)
                                .track_focus(&focus_handle)
                                .relative()
                                .py(length(COMPONENT_MEMBER_CARD_PADDING_BLOCK))
                                .pl(length(COMPONENT_MEMBER_CARD_PADDING_START))
                                .pr(length(COMPONENT_MEMBER_CARD_PADDING_END))
                                .flex()
                                .items_center()
                                .gap(length(COMPONENT_MEMBER_CARD_GAP))
                                .rounded(length(COMPONENT_MEMBER_CARD_RADIUS))
                                .bg(surface)
                                .when(!is_offline, |row| {
                                    row.shadow(lip_shadow(
                                        color(tokens.component_member_card_lip),
                                        COMPONENT_MEMBER_CARD_LIP_HEIGHT,
                                        window.rem_size(),
                                    ))
                                })
                                .cursor_pointer()
                                .on_hover({
                                    let hover_trigger = hover_trigger.clone();
                                    move |is_hovered, _, cx| {
                                        hover.update(cx, |remembered, cx| {
                                            *remembered = *is_hovered;
                                            cx.notify();
                                        });
                                        if *is_hovered {
                                            enter_profile_trigger(hover_trigger.clone(), cx);
                                        } else {
                                            leave_profile_trigger(&hover_trigger, cx);
                                        }
                                    }
                                })
                                .on_click({
                                    let user = user.clone();
                                    let opener = focus_handle.clone();
                                    move |_, window, cx| {
                                        open_profile_modal(
                                            user.clone(),
                                            Some(opener.clone()),
                                            window,
                                            cx,
                                        );
                                    }
                                })
                                .on_mouse_down(MouseButton::Right, move |event, window, cx| {
                                    cx.stop_propagation();
                                    open_menu(Some(event.position), window, cx);
                                })
                                .on_key_down(move |event: &KeyDownEvent, window, cx| {
                                    if is_context_menu_keystroke(&event.keystroke)
                                        && open_menu_by_key(None, window, cx)
                                    {
                                        cx.stop_propagation();
                                    }
                                })
                                .child(bounds_recorder(row_bounds))
                                .child({
                                    let avatar = Avatar::new(
                                        AvatarPerson::from_user(user, picture),
                                        COMPONENT_MEMBER_CARD_AVATAR_SIZE,
                                    )
                                    .dimmed(is_offline);
                                    // Offline rows show no shape (DESIGN.md §5.7): the dimmed
                                    // avatar and the Offline group say it.
                                    if is_offline {
                                        avatar
                                    } else {
                                        avatar.presence(shown_presence(presence), surface)
                                    }
                                })
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .flex()
                                        .flex_col()
                                        .child(
                                            div()
                                                .min_w_0()
                                                .flex()
                                                .flex_wrap()
                                                .items_center()
                                                .gap(length(COMPONENT_ROLE_ICON_GAP))
                                                .child(
                                                    with_type(div(), TYPE_MEMBER_NAME)
                                                        .min_w_0()
                                                        .font_weight(FontWeight::BOLD)
                                                        // A role colour stays on hover, as on
                                                        // the web.
                                                        .text_color(match name_colour {
                                                            Some(rgb) => color((rgb << 8) | 0xFF),
                                                            None => color(if is_hovered {
                                                                tokens
                                                                    .component_member_row_name_text_hover
                                                            } else {
                                                                tokens.component_member_row_name_text
                                                            }),
                                                        })
                                                        .child(name),
                                                )
                                                .when(is_owner, |names| {
                                                    names.child(icon(
                                                        IconName::Crown,
                                                        COMPONENT_MEMBER_CARD_CROWN_SIZE,
                                                        color(tokens.component_member_card_crown),
                                                    ))
                                                })
                                                .children(icon_role.and_then(|role| {
                                                    let name: SharedString =
                                                        role.name.clone().into();
                                                    // The row's label names the role; the
                                                    // tooltip names it to the pointer.
                                                    role_icon(
                                                        role,
                                                        COMPONENT_ROLE_ICON_MEMBER_SIZE,
                                                        window,
                                                        cx,
                                                    )
                                                    .map(|icon| {
                                                        div()
                                                            .id((
                                                                "member-role-icon",
                                                                user_id.raw(),
                                                            ))
                                                            .tooltip(move |_, cx| {
                                                                Tooltip::view(name.clone(), cx)
                                                            })
                                                            .tooltip_show_delay(
                                                                Tooltip::show_delay(),
                                                            )
                                                            .child(icon)
                                                    })
                                                })),
                                        )
                                        .when_some(custom_status, |lines, status| {
                                            lines.child(
                                                with_type(div(), TYPE_BODY_SM)
                                                    .min_w_0()
                                                    .text_color(color(
                                                        tokens.component_member_card_status_text,
                                                    ))
                                                    .child(status),
                                            )
                                        }),
                                )
                                .when(is_ring_shown, |row| {
                                    row.child(inset_focus_ring(COMPONENT_MEMBER_CARD_RADIUS, cx))
                                });
                            // A list item holding its button, as the web's `<li><button>`.
                            rows.push(
                                div()
                                    .id(("member-item", user_id.raw()))
                                    .role(Role::ListItem)
                                    .mx(length(COMPONENT_MEMBER_CARD_MARGIN_INLINE))
                                    .mb(length(COMPONENT_MEMBER_CARD_SPACING))
                                    .child(row)
                                    .into_any_element(),
                            );
                        }
                    }
                    rows
                }
            }
        };

        div()
            .debug_selector(|| "side-sheet".to_owned())
            .id("side-sheet")
            .role(Role::Complementary)
            .aria_label(sheet_label)
            .track_focus(&self.member_sheet_focus)
            .relative()
            .child(bounds_recorder(sheet_bounds))
            .h_full()
            .flex_none()
            .map(|sheet| match width {
                Some(width) => sheet.w(length(width)),
                None => sheet.w_full(),
            })
            .flex()
            .flex_col()
            .overflow_hidden()
            .bg(color(tokens.component_side_sheet_background))
            .rounded(length(COMPONENT_SIDE_SHEET_RADIUS))
            .child(
                div()
                    .flex_none()
                    .h(length(COMPONENT_CHAT_HEADER_HEIGHT))
                    .pl(length(SPACE_MD))
                    .pr(length(SPACE_2XS))
                    .flex()
                    .items_center()
                    .gap(length(SPACE_2XS))
                    .text_color(color(tokens.color_text_heading))
                    .child(
                        with_type(div(), TYPE_HEADING_MD)
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(heading),
                    )
                    // Docked, the header's members key (lit while open) closes the list: no
                    // second cross beside the window's own (owner, 2026-12-09). Over the
                    // conversation, that key may be under the sheet, and a call or a watched
                    // screen replaces the header that holds it: the cross stays then.
                    .when(width.is_none() || has_call_view, |head| {
                        head.child(
                            div()
                                .debug_selector(|| "member-sheet-close".to_owned())
                                .child(
                                    IconButton::close(
                                        "close-member-sheet",
                                        strings.common().close(),
                                    )
                                    .sizes(
                                        COMPONENT_CHAT_HEADER_BUTTON_SIZE,
                                        COMPONENT_CHAT_HEADER_ICON_SIZE,
                                    )
                                    .on_click(
                                        move |window, cx| {
                                            entity.update(cx, |shell, cx| {
                                                shell.close_member_sheet(window, cx);
                                            });
                                        },
                                    ),
                                ),
                        )
                    }),
            )
            .child(
                div()
                    .id("member-list")
                    .role(Role::List)
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .pb(length(SPACE_MD))
                    .children(body),
            )
    }
}

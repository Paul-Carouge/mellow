//! "Roles on join" in the Roles section (ADR-0069): the roles every member who joins through an
//! invite gets, as removable pills, and "Add a role" listing only those the reader may hand out
//! without a moderator, at most `MAXIMUM_JOIN_ROLES`. Read when the page opens; each change saves
//! at once, as moving a role does, and the instance checks every role again.
//!
//! shortcut: "Add a role" opens an inline list of role pills rather than the web's pop-over menu.

use gpui::{
    App, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _, Render,
    Role as AccessRole, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
    prelude::FluentBuilder as _,
};
use mellow_client_core::shared_logic::role_menu_form::roles_not_chosen;
use mellow_client_core::shared_logic::server_settings::{grantable_roles, role_manager_of};
use mellow_protocol::{JoinRoles, MAXIMUM_JOIN_ROLES, Role, Snowflake};

use super::list_rows::list_status;
use super::roles::role_dot;
use crate::components::{Button, ButtonVariant, IconButton, settings_card, with_type};
use crate::i18n::strings;
use crate::session::Session;
use crate::settings::{error_alert, saved_notice};
use crate::sign_in_form::describe_error;
use crate::theme::icons::IconName;
use crate::theme::tokens::{
    COMPONENT_BUTTON_ICON_SIZE_SMALL, COMPONENT_BUTTON_PADDING_INLINE,
    COMPONENT_ROLE_MENU_OPTIONS_GAP, COMPONENT_ROLES_ROW_DOT_SIZE,
    COMPONENT_SERVER_SETTINGS_CARD_PADDING, COMPONENT_SERVER_SETTINGS_CARD_PADDING_INLINE,
    COMPONENT_SERVER_SETTINGS_ROLE_ROW_HEIGHT, COMPONENT_TEXT_FIELD_ICON_SIZE, SPACE_SM, SPACE_XS,
    TYPE_BODY, TYPE_BODY_SM, TYPE_CHANNEL_NAME, TYPE_HEADING_MD,
};
use crate::theme::{color, length, theme};

#[derive(Debug, Clone, PartialEq, Eq)]
enum JoinRolesLoad {
    Loading,
    Failed,
    Loaded(Vec<Snowflake>),
}

pub struct JoinRolesSection {
    session: Entity<Session>,
    guild_id: Snowflake,
    load: JoinRolesLoad,
    is_saving: bool,
    is_picking_role: bool,
    error_message: Option<SharedString>,
    notice: Option<SharedString>,
}

impl std::fmt::Debug for JoinRolesSection {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("JoinRolesSection")
            .field("guild_id", &self.guild_id)
            .field("load", &self.load)
            .finish_non_exhaustive()
    }
}

impl JoinRolesSection {
    pub fn new(session: Entity<Session>, guild_id: Snowflake, cx: &mut Context<Self>) -> Self {
        let mut section = Self {
            session,
            guild_id,
            load: JoinRolesLoad::Loading,
            is_saving: false,
            is_picking_role: false,
            error_message: None,
            notice: None,
        };
        section.load(cx);
        section
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        self.load = JoinRolesLoad::Loading;
        cx.notify();
        let guild_id = self.guild_id;
        let section = cx.entity().downgrade();
        self.session.update(cx, |session, cx| {
            session.send_settings_request(
                "load join roles",
                move |rest| async move { rest.join_roles(guild_id).await },
                cx,
                move |answer, cx| {
                    let _ = section.update(cx, |section, cx| {
                        section.load = match answer {
                            Ok(JoinRoles { role_ids }) => JoinRolesLoad::Loaded(role_ids),
                            Err(_) => JoinRolesLoad::Failed,
                        };
                        cx.notify();
                    });
                },
            );
        });
    }

    /// Saves `role_ids` at once; the instance's answer is what shows.
    fn save(&mut self, role_ids: Vec<Snowflake>, cx: &mut Context<Self>) {
        if self.is_saving || role_ids.len() > MAXIMUM_JOIN_ROLES {
            return;
        }
        self.is_saving = true;
        self.error_message = None;
        self.notice = None;
        cx.notify();
        let guild_id = self.guild_id;
        let section = cx.entity().downgrade();
        self.session.update(cx, |session, cx| {
            session.send_settings_request(
                "save join roles",
                move |rest| async move { rest.set_join_roles(guild_id, role_ids).await },
                cx,
                move |answer, cx| {
                    let words = strings(cx).server_settings().roles().join_roles();
                    let pending = crate::strings_pending_i18n::strings(cx);
                    let _ = section.update(cx, |section, cx| {
                        section.is_saving = false;
                        match answer {
                            Ok(JoinRoles { role_ids }) => {
                                section.load = JoinRolesLoad::Loaded(role_ids);
                                section.notice = Some(words.saved().into());
                            }
                            Err(error) => {
                                section.error_message = Some(
                                    describe_error(&error, words.save_failed(), pending).into(),
                                );
                            }
                        }
                        cx.notify();
                    });
                },
            );
        });
    }

    fn chosen(&self) -> Vec<Snowflake> {
        match &self.load {
            JoinRolesLoad::Loaded(role_ids) => role_ids.clone(),
            _ => Vec::new(),
        }
    }

    fn add(&mut self, role_id: Snowflake, cx: &mut Context<Self>) {
        let mut role_ids = self.chosen();
        if !role_ids.contains(&role_id) {
            role_ids.push(role_id);
            self.is_picking_role = false;
            self.save(role_ids, cx);
        }
    }

    fn remove(&mut self, role_id: Snowflake, cx: &mut Context<Self>) {
        let role_ids = self
            .chosen()
            .into_iter()
            .filter(|chosen| *chosen != role_id)
            .collect();
        self.save(role_ids, cx);
    }
}

/// A chosen role: its colour, its whole name and its remove button, on a pill.
fn chosen_pill(
    role: &Role,
    is_busy: bool,
    section: gpui::WeakEntity<JoinRolesSection>,
    cx: &App,
) -> gpui::AnyElement {
    let tokens = theme(cx);
    let words = strings(cx).server_settings().roles().join_roles();
    let role_id = role.id;
    div()
        .flex()
        .items_center()
        .max_w_full()
        .gap(length(SPACE_XS))
        .min_h(length(COMPONENT_SERVER_SETTINGS_ROLE_ROW_HEIGHT))
        .pl(length(COMPONENT_SERVER_SETTINGS_CARD_PADDING_INLINE))
        .rounded_full()
        .bg(color(tokens.component_server_settings_pill_background))
        .child(role_dot(role.color, COMPONENT_ROLES_ROW_DOT_SIZE, cx))
        .child(
            with_type(div(), TYPE_CHANNEL_NAME)
                .min_w_0()
                .text_color(color(tokens.color_text_normal))
                .child(role.name.clone()),
        )
        .child(
            IconButton::close(
                ("join-role-remove", role_id.raw()),
                words.remove(&role.name),
            )
            .sizes(
                COMPONENT_SERVER_SETTINGS_ROLE_ROW_HEIGHT,
                COMPONENT_TEXT_FIELD_ICON_SIZE,
            )
            .disabled(is_busy)
            .on_click(move |_, cx| {
                let _ = section.update(cx, |section, cx| section.remove(role_id, cx));
            }),
        )
        .into_any_element()
}

impl Render for JoinRolesSection {
    #[allow(clippy::too_many_lines)] // One element tree, in the order it is drawn.
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tokens = theme(cx);
        let catalogue = strings(cx);
        let words = catalogue.server_settings().roles().join_roles();
        let state = self.session.read(cx).state();
        let Some(guild) = state.guild(self.guild_id) else {
            return div().into_any_element();
        };
        let manager = role_manager_of(guild, state.current_user().map(|user| user.id));
        let offered = grantable_roles(guild, &manager);
        let section = cx.entity().downgrade();
        let body = match &self.load {
            JoinRolesLoad::Loading | JoinRolesLoad::Failed => {
                let retry = section.clone();
                list_status(
                    "join-roles-status",
                    self.load == JoinRolesLoad::Failed,
                    words.load_failed(),
                    move |_, cx| {
                        let _ = retry.update(cx, JoinRolesSection::load);
                    },
                    cx,
                )
                .into_any_element()
            }
            JoinRolesLoad::Loaded(role_ids) => {
                // Roles deleted meanwhile went with their place (ADR-0069).
                let chosen: Vec<&Role> = role_ids
                    .iter()
                    .filter_map(|role_id| guild.roles.iter().find(|role| role.id == *role_id))
                    .collect();
                let left_to_add = roles_not_chosen(&offered, role_ids);
                let is_full = chosen.len() >= MAXIMUM_JOIN_ROLES;
                let is_busy = self.is_saving;
                let toggle = section.clone();
                let picker = (self.is_picking_role && !is_full).then(|| {
                    if left_to_add.is_empty() {
                        return with_type(div(), TYPE_BODY_SM)
                            .text_color(color(tokens.component_settings_body_text))
                            .child(words.no_role_to_add())
                            .into_any_element();
                    }
                    div()
                        .id("join-roles-offered")
                        .role(AccessRole::Group)
                        .aria_label(SharedString::from(words.add()))
                        .flex()
                        .flex_wrap()
                        .gap(length(COMPONENT_ROLE_MENU_OPTIONS_GAP))
                        .children(left_to_add.iter().map(|role| {
                            let role_id = role.id;
                            let add = section.clone();
                            Button::new(("join-role-offer", role_id.raw()), role.name.clone())
                                .variant(ButtonVariant::Secondary)
                                .leading_icon(IconName::Plus, COMPONENT_BUTTON_ICON_SIZE_SMALL)
                                .disabled(is_busy)
                                .on_click(move |_, cx| {
                                    let _ = add.update(cx, |section, cx| section.add(role_id, cx));
                                })
                        }))
                        .into_any_element()
                });
                div()
                    .flex()
                    .flex_col()
                    .gap(length(SPACE_SM))
                    .map(|column| {
                        if chosen.is_empty() {
                            column.child(
                                with_type(div(), TYPE_BODY)
                                    .debug_selector(|| "join-roles-empty".to_owned())
                                    .text_color(color(tokens.component_settings_body_text))
                                    .child(words.empty()),
                            )
                        } else {
                            column.child(
                                div()
                                    .id("join-roles-chosen")
                                    .role(AccessRole::List)
                                    .aria_label(SharedString::from(words.chosen()))
                                    .flex()
                                    .flex_wrap()
                                    .gap(length(COMPONENT_ROLE_MENU_OPTIONS_GAP))
                                    .children(chosen.iter().map(|role| {
                                        chosen_pill(role, is_busy, section.clone(), cx)
                                    })),
                            )
                        }
                    })
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap_x(length(SPACE_SM))
                            .map(|footer| {
                                if is_full {
                                    let maximum = i64::try_from(MAXIMUM_JOIN_ROLES).unwrap_or(0);
                                    footer.child(
                                        with_type(div(), TYPE_BODY_SM)
                                            .text_color(color(tokens.component_settings_body_text))
                                            .child(words.limit_reached(maximum)),
                                    )
                                } else {
                                    // Its label lines up with the pills' edge; the wash reaches
                                    // past it.
                                    footer.child(
                                        div().ml(-length(COMPONENT_BUTTON_PADDING_INLINE)).child(
                                            Button::new("join-roles-add", words.add())
                                                .leading_icon(
                                                    IconName::Plus,
                                                    COMPONENT_BUTTON_ICON_SIZE_SMALL,
                                                )
                                                .variant(ButtonVariant::Ghost)
                                                .expanded(self.is_picking_role)
                                                .disabled(is_busy)
                                                .on_click(move |_, cx| {
                                                    let _ = toggle.update(cx, |section, cx| {
                                                        section.is_picking_role =
                                                            !section.is_picking_role;
                                                        cx.notify();
                                                    });
                                                }),
                                        ),
                                    )
                                }
                            }),
                    )
                    .children(picker)
                    .into_any_element()
            }
        };
        settings_card(window, cx)
            .id("join-roles")
            .role(AccessRole::Group)
            .aria_label(SharedString::from(words.title()))
            .flex()
            .flex_col()
            .gap(length(SPACE_SM))
            .px(length(COMPONENT_SERVER_SETTINGS_CARD_PADDING_INLINE))
            .py(length(COMPONENT_SERVER_SETTINGS_CARD_PADDING))
            .child(
                with_type(div(), TYPE_HEADING_MD)
                    .text_color(color(tokens.component_roles_permission_label_text))
                    .child(words.title()),
            )
            .child(
                with_type(div(), TYPE_BODY)
                    .text_color(color(tokens.component_settings_body_text))
                    .child(words.description()),
            )
            .child(error_alert(
                "join-roles-error",
                self.error_message.clone(),
                cx,
            ))
            .child(body)
            .child(saved_notice("join-roles-notice", self.notice.clone(), cx))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use gpui::TestAppContext;

    use super::*;
    use crate::shell_fixtures::{GUILD_RUST, MODERATORS, sample_state, session_for_shell};

    #[gpui::test]
    fn a_failed_load_offers_to_try_again_then_the_choice_shows_or_says_none(
        cx: &mut TestAppContext,
    ) {
        let session = session_for_shell(cx, sample_state());
        let (section, cx) =
            cx.add_window_view(|_, cx| JoinRolesSection::new(session, GUILD_RUST, cx));
        cx.run_until_parked();
        // Signed out in tests: the read fails, as a lost instance would.
        assert_eq!(
            section.read_with(cx, |section, _| section.load.clone()),
            JoinRolesLoad::Failed
        );
        section.update(cx, |section, cx| {
            section.load = JoinRolesLoad::Loaded(Vec::new());
            cx.notify();
        });
        cx.run_until_parked();
        assert!(cx.debug_bounds("join-roles-empty").is_some());
        section.update(cx, |section, cx| {
            section.load = JoinRolesLoad::Loaded(vec![MODERATORS, Snowflake::from_raw(999)]);
            cx.notify();
        });
        cx.run_until_parked();
        assert!(cx.debug_bounds("join-roles-empty").is_none());
        // A save that cannot reach the instance keeps the choice and says why.
        section.update(cx, |section, cx| section.remove(MODERATORS, cx));
        cx.run_until_parked();
        let (load, error) = section.read_with(cx, |section, _| {
            (section.load.clone(), section.error_message.clone())
        });
        assert_eq!(
            load,
            JoinRolesLoad::Loaded(vec![MODERATORS, Snowflake::from_raw(999)])
        );
        assert!(error.is_some());
    }
}

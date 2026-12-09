//! A role menu's dialog rules, its outbox look and what its pills show (ADR-0069): what the
//! instance would refuse, said before sending and counted as it counts (Unicode scalar values,
//! trimmed), the roles still to offer, and whether the reader holds each role while a click is on
//! its way. The instance decides every role; these rules only hide what it would refuse.

use mellow_protocol::{
    MAXIMUM_ROLE_MENU_DESCRIPTION_LENGTH, MAXIMUM_ROLE_MENU_OPTION_LABEL_LENGTH,
    MAXIMUM_ROLE_MENU_OPTIONS, MAXIMUM_ROLE_MENU_TITLE_LENGTH, NewRoleMenu, Role, RoleMenu,
    RoleMenuMode, RoleMenuOption, Snowflake,
};

use super::poll_form::{TextProblem, character_count, length_problem};
use super::unicode_classes::js_trim;

/// One role the menu offers, as typed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoleMenuOptionDraft {
    pub role_id: Snowflake,
    pub label: String,
    /// A reaction's key: one Unicode emoji, or a server emoji as `:id`.
    pub emoji: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoleMenuDraft {
    pub title: String,
    pub description: String,
    pub mode: RoleMenuMode,
    pub options: Vec<RoleMenuOptionDraft>,
}

impl Default for RoleMenuDraft {
    fn default() -> Self {
        Self {
            title: String::new(),
            description: String::new(),
            mode: RoleMenuMode::Multiple,
            options: Vec::new(),
        }
    }
}

/// A new menu starts empty; an edit from the menu as it is, without options whose role is gone.
#[must_use]
pub fn role_menu_draft_of(menu: Option<&RoleMenu>, roles: &[Role]) -> RoleMenuDraft {
    let Some(menu) = menu else {
        return RoleMenuDraft::default();
    };
    RoleMenuDraft {
        title: menu.title.clone(),
        description: menu.description.clone(),
        mode: menu.mode,
        options: shown_options(menu, roles)
            .map(|option| RoleMenuOptionDraft {
                role_id: option.role_id,
                label: option.label.clone(),
                emoji: option.emoji.clone(),
            })
            .collect(),
    }
}

/// A role chosen in the dialog: its name is the label until one is typed.
#[must_use]
pub fn option_draft_of(role: &Role) -> RoleMenuOptionDraft {
    RoleMenuOptionDraft {
        role_id: role.id,
        label: role.name.clone(),
        emoji: None,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoleMenuDraftProblems {
    pub title: Option<TextProblem>,
    pub is_description_too_long: bool,
    /// One per option.
    pub labels: Vec<Option<TextProblem>>,
    pub has_no_option: bool,
}

impl RoleMenuDraftProblems {
    #[must_use]
    pub fn has_any(&self) -> bool {
        self.title.is_some()
            || self.is_description_too_long
            || self.has_no_option
            || self.labels.iter().any(Option::is_some)
    }
}

#[must_use]
pub fn role_menu_draft_problems(draft: &RoleMenuDraft) -> RoleMenuDraftProblems {
    RoleMenuDraftProblems {
        title: length_problem(&draft.title, MAXIMUM_ROLE_MENU_TITLE_LENGTH),
        is_description_too_long: character_count(&draft.description)
            > MAXIMUM_ROLE_MENU_DESCRIPTION_LENGTH,
        labels: draft
            .options
            .iter()
            .map(|option| length_problem(&option.label, MAXIMUM_ROLE_MENU_OPTION_LABEL_LENGTH))
            .collect(),
        has_no_option: draft.options.is_empty(),
    }
}

/// What is sent, once the draft has no problem.
#[must_use]
pub fn new_role_menu_of(draft: &RoleMenuDraft) -> NewRoleMenu {
    NewRoleMenu {
        title: js_trim(&draft.title).to_owned(),
        description: js_trim(&draft.description).to_owned(),
        mode: draft.mode,
        options: draft
            .options
            .iter()
            .map(|option| RoleMenuOption {
                role_id: option.role_id,
                label: js_trim(&option.label).to_owned(),
                emoji: option.emoji.clone(),
            })
            .collect(),
    }
}

#[must_use]
pub fn can_add_role_menu_option(draft: &RoleMenuDraft) -> bool {
    draft.options.len() < MAXIMUM_ROLE_MENU_OPTIONS
}

/// The `offered` roles not chosen yet, in their order: what "Add a role" lists.
#[must_use]
pub fn roles_not_chosen<'role>(offered: &[&'role Role], chosen: &[Snowflake]) -> Vec<&'role Role> {
    offered
        .iter()
        .filter(|role| !chosen.contains(&role.id))
        .copied()
        .collect()
}

/// How a menu still in the outbox looks: open, at its first revision.
#[must_use]
pub fn pending_role_menu_preview(menu: &NewRoleMenu) -> RoleMenu {
    RoleMenu {
        title: menu.title.clone(),
        description: menu.description.clone(),
        mode: menu.mode,
        options: menu.options.clone(),
        is_closed: false,
        revision: 0,
    }
}

/// The options whose role the reader still knows: a deleted role's goes without a new revision.
pub fn shown_options<'menu>(
    menu: &'menu RoleMenu,
    roles: &[Role],
) -> impl Iterator<Item = &'menu RoleMenuOption> {
    let known: Vec<Snowflake> = roles.iter().map(|role| role.id).collect();
    menu.options
        .iter()
        .filter(move |option| known.contains(&option.role_id))
}

/// A click on one of a menu's pills, on its way to the instance.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RoleMenuAsk {
    pub role_id: Snowflake,
    pub is_taking: bool,
}

/// Whether a pill shows its role as the reader's: what they asked while it is on its way (taking
/// one of a single menu's roles gives back the others), else their roles in the server.
#[must_use]
pub fn is_role_shown_taken(
    mode: RoleMenuMode,
    role_id: Snowflake,
    held_role_ids: &[Snowflake],
    ask: Option<RoleMenuAsk>,
) -> bool {
    match ask {
        Some(ask) if ask.role_id == role_id => ask.is_taking,
        Some(ask) if ask.is_taking && mode == RoleMenuMode::Single => false,
        _ => held_role_ids.contains(&role_id),
    }
}

/// Whether a pill can be pressed: never in a closed menu or one of a mode this version does not
/// know (a newer server's), nor to give back a verification role.
#[must_use]
pub fn can_press_role_option(menu: &RoleMenu, is_taken: bool) -> bool {
    let is_kept_for_good = menu.mode == RoleMenuMode::Verification && is_taken;
    !menu.is_closed && menu.mode != RoleMenuMode::Unknown && !is_kept_for_good
}

/// Whether managers may edit, close or open the menu here: not one of a mode this version does
/// not know, which it could only save back wrong.
#[must_use]
pub fn can_manage_role_menu_here(menu: &RoleMenu) -> bool {
    menu.mode != RoleMenuMode::Unknown
}

#[cfg(test)]
mod tests {
    use mellow_protocol::Permissions;

    use super::*;

    fn role(raw: u64, name: &str) -> Role {
        Role {
            id: Snowflake::from_raw(raw),
            name: name.to_owned(),
            color: 0,
            position: 1,
            permissions: Permissions::empty(),
            is_displayed_separately: false,
            is_mentionable: false,
            icon: None,
            unicode_emoji: None,
        }
    }

    fn menu(mode: RoleMenuMode, role_ids: &[u64]) -> RoleMenu {
        RoleMenu {
            title: "Colours".into(),
            description: "Pick one".into(),
            mode,
            options: role_ids
                .iter()
                .map(|raw| RoleMenuOption {
                    role_id: Snowflake::from_raw(*raw),
                    label: format!("Role {raw}"),
                    emoji: Some("🎨".into()),
                })
                .collect(),
            is_closed: false,
            revision: 4,
        }
    }

    #[test]
    fn an_edit_starts_from_the_menu_without_the_options_of_deleted_roles() {
        let draft = role_menu_draft_of(
            Some(&menu(RoleMenuMode::Single, &[70, 71])),
            &[role(71, "Blue")],
        );
        assert_eq!(draft.mode, RoleMenuMode::Single);
        assert_eq!(draft.description, "Pick one");
        assert_eq!(
            draft.options,
            [RoleMenuOptionDraft {
                role_id: Snowflake::from_raw(71),
                label: "Role 71".into(),
                emoji: Some("🎨".into()),
            }]
        );
        assert_eq!(role_menu_draft_of(None, &[]), RoleMenuDraft::default());
    }

    #[test]
    fn a_draft_needs_a_title_and_a_role_and_keeps_every_text_within_its_length() {
        let empty = role_menu_draft_problems(&RoleMenuDraft::default());
        assert_eq!(empty.title, Some(TextProblem::Empty));
        assert!(empty.has_no_option);
        let mut draft = RoleMenuDraft {
            title: "Colours".into(),
            description: "d".repeat(MAXIMUM_ROLE_MENU_DESCRIPTION_LENGTH + 1),
            options: vec![
                option_draft_of(&role(70, "Blue")),
                option_draft_of(&role(71, " ")),
            ],
            ..RoleMenuDraft::default()
        };
        draft.options[0].label = "b".repeat(MAXIMUM_ROLE_MENU_OPTION_LABEL_LENGTH + 1);
        let problems = role_menu_draft_problems(&draft);
        assert!(problems.is_description_too_long);
        assert_eq!(
            problems.labels,
            [Some(TextProblem::TooLong), Some(TextProblem::Empty)]
        );
        assert!(problems.has_any());
        draft.description = "  Pick one\nor two ".into();
        draft.options[0].label = " Blue ".into();
        draft.options[1].label = "Red".into();
        draft.options[1].emoji = Some(":501".into());
        assert!(!role_menu_draft_problems(&draft).has_any());
        let sent = new_role_menu_of(&draft);
        assert_eq!(sent.description, "Pick one\nor two");
        assert_eq!(sent.options[0].label, "Blue");
        assert_eq!(sent.options[1].emoji.as_deref(), Some(":501"));
    }

    #[test]
    fn add_a_role_lists_the_offered_roles_not_chosen_up_to_the_maximum() {
        let (blue, red) = (role(70, "Blue"), role(71, "Red"));
        let left = roles_not_chosen(&[&blue, &red], &[Snowflake::from_raw(70)]);
        assert_eq!(left, [&red]);
        let mut draft = RoleMenuDraft {
            options: vec![option_draft_of(&blue); MAXIMUM_ROLE_MENU_OPTIONS - 1],
            ..RoleMenuDraft::default()
        };
        assert!(can_add_role_menu_option(&draft));
        draft.options.push(option_draft_of(&red));
        assert!(!can_add_role_menu_option(&draft));
    }

    #[test]
    fn a_pill_shows_the_click_on_its_way_and_a_single_take_gives_back_the_others() {
        let (blue, red) = (Snowflake::from_raw(70), Snowflake::from_raw(71));
        let held = [red];
        let take_blue = Some(RoleMenuAsk {
            role_id: blue,
            is_taking: true,
        });
        assert!(is_role_shown_taken(
            RoleMenuMode::Single,
            blue,
            &held,
            take_blue
        ));
        assert!(!is_role_shown_taken(
            RoleMenuMode::Single,
            red,
            &held,
            take_blue
        ));
        assert!(is_role_shown_taken(
            RoleMenuMode::Multiple,
            red,
            &held,
            take_blue
        ));
        let give_red = Some(RoleMenuAsk {
            role_id: red,
            is_taking: false,
        });
        assert!(!is_role_shown_taken(
            RoleMenuMode::Multiple,
            red,
            &held,
            give_red
        ));
        assert!(!is_role_shown_taken(
            RoleMenuMode::Multiple,
            blue,
            &held,
            None
        ));
    }

    #[test]
    fn closed_menus_and_kept_verification_roles_cannot_be_pressed() {
        let mut verification = menu(RoleMenuMode::Verification, &[70]);
        assert!(can_press_role_option(&verification, false));
        assert!(!can_press_role_option(&verification, true));
        assert!(can_press_role_option(
            &menu(RoleMenuMode::Multiple, &[70]),
            true
        ));
        verification.is_closed = true;
        assert!(!can_press_role_option(&verification, false));
        let newer = menu(RoleMenuMode::Unknown, &[70]);
        assert!(
            !can_press_role_option(&newer, false),
            "a newer server's mode"
        );
        assert!(!can_manage_role_menu_here(&newer));
        assert!(can_manage_role_menu_here(&verification));
    }

    #[test]
    fn a_pending_menu_shows_as_sent_open() {
        let preview = pending_role_menu_preview(&NewRoleMenu {
            title: "Colours".into(),
            description: String::new(),
            mode: RoleMenuMode::Multiple,
            options: menu(RoleMenuMode::Multiple, &[70]).options,
        });
        assert!(!preview.is_closed);
        assert_eq!(preview.options.len(), 1);
    }
}

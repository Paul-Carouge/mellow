//! The composer's "/" menu (`ComposerSuggestions.svelte`'s command rows, DESIGN.md §5.5,
//! docs/design/web-slash-menu.md): a "/" that starts a line lists the commands, narrowed by what
//! follows it in the reader's language or English; Up and Down wrap, Enter or Tab applies, Esc
//! hides the list until the word changes, and a click applies without taking focus from the
//! field. Each Markdown command writes what it shows in its chip; the poll, the checklist, the
//! progress bar and the role menu remove the "/query" and open their dialog. The rules live in client-core's
//! `slash_commands`.

use gpui::{
    App, Bounds, ElementId, InteractiveElement as _, IntoElement, ParentElement as _, RenderOnce,
    Role, ScrollHandle, SharedString, StatefulInteractiveElement as _, Styled as _, Window, canvas,
    div, fill, point, prelude::FluentBuilder as _, px, relative, size,
};
use mellow_client_core::shared_logic::slash_commands::{
    NamedSlashCommand, SlashCommandId, SlashCommandQuery, SlashCommandWords, TextEdit,
    apply_slash_command, named_slash_commands, slash_command_query, suggest_slash_commands,
};

use super::suggestions::{RowHandler, icon_plate, lip, pill_row, suggestion_bubble};
use crate::components::{next_menu_item_index, with_type};
use crate::i18n::{Language, Strings};
use crate::theme::icons::IconName;
use crate::theme::tokens::{
    COMPONENT_COMPOSER_SUGGESTIONS_COMMAND_LIST_WIDTH, COMPONENT_COMPOSER_SUGGESTIONS_KEY_HEIGHT,
    COMPONENT_COMPOSER_SUGGESTIONS_KEY_LIP_HEIGHT, COMPONENT_COMPOSER_SUGGESTIONS_KEY_MIN_WIDTH,
    COMPONENT_COMPOSER_SUGGESTIONS_KEY_PADDING_INLINE, COMPONENT_COMPOSER_SUGGESTIONS_KEY_RADIUS,
    COMPONENT_COMPOSER_SUGGESTIONS_SEPARATOR_DOT_SIZE,
    COMPONENT_COMPOSER_SUGGESTIONS_SEPARATOR_HEIGHT,
    COMPONENT_COMPOSER_SUGGESTIONS_SEPARATOR_MARGIN_INLINE,
    COMPONENT_COMPOSER_SUGGESTIONS_SEPARATOR_SPACING, SPACE_2XS, TYPE_BODY, TYPE_CODE,
    TYPE_MENU_ITEM,
};
use crate::theme::{color, length, theme};

/// A command's name and description in the catalogue's language.
fn words_of(id: SlashCommandId, catalogue: Strings) -> SlashCommandWords<'static> {
    use SlashCommandId as Id;
    let commands = catalogue.chat().slash_commands();
    let (name, description) = match id {
        Id::Heading1 => (
            commands.heading1().name(),
            commands.heading1().description(),
        ),
        Id::Heading2 => (
            commands.heading2().name(),
            commands.heading2().description(),
        ),
        Id::Heading3 => (
            commands.heading3().name(),
            commands.heading3().description(),
        ),
        Id::Bold => (commands.bold().name(), commands.bold().description()),
        Id::Italic => (commands.italic().name(), commands.italic().description()),
        Id::Underline => (
            commands.underline().name(),
            commands.underline().description(),
        ),
        Id::Strikethrough => (
            commands.strikethrough().name(),
            commands.strikethrough().description(),
        ),
        Id::Spoiler => (commands.spoiler().name(), commands.spoiler().description()),
        Id::InlineCode => (
            commands.inline_code().name(),
            commands.inline_code().description(),
        ),
        Id::CodeBlock => (
            commands.code_block().name(),
            commands.code_block().description(),
        ),
        Id::Quote => (commands.quote().name(), commands.quote().description()),
        Id::BulletedList => (
            commands.bulleted_list().name(),
            commands.bulleted_list().description(),
        ),
        Id::NumberedList => (
            commands.numbered_list().name(),
            commands.numbered_list().description(),
        ),
        Id::Link => (commands.link().name(), commands.link().description()),
        Id::Shrug => (commands.shrug().name(), commands.shrug().description()),
        Id::Tableflip => (
            commands.tableflip().name(),
            commands.tableflip().description(),
        ),
        Id::Poll => (commands.poll().name(), commands.poll().description()),
        Id::Checklist => (
            commands.checklist().name(),
            commands.checklist().description(),
        ),
        Id::ProgressBar => (
            commands.progress_bar().name(),
            commands.progress_bar().description(),
        ),
        Id::RoleMenu => (
            commands.role_menu().name(),
            commands.role_menu().description(),
        ),
        Id::Clear => (commands.clear().name(), commands.clear().description()),
    };
    SlashCommandWords { name, description }
}

/// The glyph of a command's row (Phosphor, as the web's).
fn icon_of(id: SlashCommandId) -> IconName {
    use SlashCommandId as Id;
    match id {
        Id::Heading1 => IconName::TextHOne,
        Id::Heading2 => IconName::TextHTwo,
        Id::Heading3 => IconName::TextHThree,
        Id::Bold => IconName::TextB,
        Id::Italic => IconName::TextItalic,
        Id::Underline => IconName::TextUnderline,
        Id::Strikethrough => IconName::TextStrikethrough,
        Id::Spoiler => IconName::EyeSlash,
        Id::InlineCode => IconName::Code,
        Id::CodeBlock => IconName::CodeBlock,
        Id::Quote => IconName::Quotes,
        Id::BulletedList => IconName::ListBullets,
        Id::NumberedList => IconName::ListNumbers,
        Id::Link => IconName::LinkSimple,
        Id::Shrug => IconName::SmileyMeh,
        Id::Tableflip => IconName::SmileyAngry,
        Id::Poll => IconName::ChartBarHorizontal,
        Id::Checklist => IconName::ListChecks,
        Id::ProgressBar => IconName::Gauge,
        Id::RoleMenu => IconName::Users,
        Id::Clear => IconName::Trash,
    }
}

/// The commands that open a dialog instead of writing Markdown.
#[must_use]
pub fn is_dialog_command(id: SlashCommandId) -> bool {
    matches!(
        id,
        SlashCommandId::Poll
            | SlashCommandId::Checklist
            | SlashCommandId::ProgressBar
            | SlashCommandId::RoleMenu
            | SlashCommandId::Clear
    )
}

/// Which dialog commands the open channel offers.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools)] // One flag per command family.
pub struct CardCommandRights {
    pub can_create_polls: bool,
    pub can_create_checklists: bool,
    pub can_create_role_menus: bool,
    pub can_purge_messages: bool,
}

/// What the menu shows and which row the arrows are on.
#[derive(Debug, Default)]
pub struct SlashMenuState {
    /// The commands named in the reader's language, built once per language.
    named: Option<(Language, Vec<NamedSlashCommand>)>,
    query: Option<SlashCommandQuery>,
    suggestions: Vec<NamedSlashCommand>,
    /// Esc hides the list until the word changes: where the "/" it was pressed on starts.
    dismissed_start: Option<usize>,
    active_index: usize,
    /// Keeps the active row in view: the list shows about eight of its rows.
    scroll: ScrollHandle,
    /// Which dialog commands the open channel offers: polls, checklists, role menus (ADR-0069)
    /// and "/clear" (ADR-0068).
    rights: CardCommandRights,
}

impl SlashMenuState {
    pub fn set_card_permissions(&mut self, rights: CardCommandRights) {
        self.rights = rights;
    }

    /// Reads the "/query" before the caret again; `caret` is `None` while text is selected or
    /// another list (":" or "@") has the word.
    pub fn refresh(&mut self, text: &str, caret: Option<usize>, catalogue: Strings) {
        let query = caret.and_then(|caret| slash_command_query(text, caret));
        if query.as_ref().map(|query| (query.start, &query.query))
            != self.query.as_ref().map(|query| (query.start, &query.query))
        {
            self.active_index = 0;
            self.scroll.scroll_to_item(0);
        }
        if query.as_ref().map(|query| query.start) != self.dismissed_start {
            self.dismissed_start = None;
        }
        self.suggestions = match &query {
            None => Vec::new(),
            Some(query) => {
                let language = catalogue.language();
                if self
                    .named
                    .as_ref()
                    .is_none_or(|(named_in, _)| *named_in != language)
                {
                    let english = Strings::new(Language::English);
                    let named = named_slash_commands(
                        |id| words_of(id, catalogue),
                        |id| words_of(id, english),
                    );
                    self.named = Some((language, named));
                }
                let offered: Vec<NamedSlashCommand> = self
                    .named
                    .as_ref()
                    .map(|(_, named)| named.as_slice())
                    .unwrap_or_default()
                    .iter()
                    .filter(|named| match named.command.id {
                        SlashCommandId::Poll => self.rights.can_create_polls,
                        SlashCommandId::Checklist | SlashCommandId::ProgressBar => {
                            self.rights.can_create_checklists
                        }
                        SlashCommandId::RoleMenu => self.rights.can_create_role_menus,
                        SlashCommandId::Clear => self.rights.can_purge_messages,
                        _ => true,
                    })
                    .cloned()
                    .collect();
                suggest_slash_commands(&query.query, &offered)
                    .into_iter()
                    .cloned()
                    .collect()
            }
        };
        self.query = query;
    }

    pub fn close(&mut self) {
        self.query = None;
        self.suggestions.clear();
    }

    pub fn dismiss(&mut self) {
        self.dismissed_start = self.query.as_ref().map(|query| query.start);
    }

    #[must_use]
    pub fn query(&self) -> Option<&SlashCommandQuery> {
        self.query.as_ref()
    }

    /// The rows shown: none once dismissed, or when no command matches ("/usr" is text).
    #[must_use]
    pub fn visible(&self) -> &[NamedSlashCommand] {
        match &self.query {
            Some(query) if Some(query.start) != self.dismissed_start => &self.suggestions,
            _ => &[],
        }
    }

    #[must_use]
    pub fn active_index(&self) -> usize {
        self.active_index
            .min(self.visible().len().saturating_sub(1))
    }

    /// `"up"` or `"down"`, wrapping; false when no list shows.
    pub fn move_active(&mut self, key: &str) -> bool {
        match next_menu_item_index(key, Some(self.active_index()), self.visible().len()) {
            Some(index) => {
                self.active_index = index;
                self.scroll.scroll_to_item(index);
                true
            }
            None => false,
        }
    }

    #[must_use]
    pub fn scroll_handle(&self) -> &ScrollHandle {
        &self.scroll
    }

    pub fn hover(&mut self, index: usize) {
        self.active_index = index;
    }

    /// The command at `index` applied to `text`: the field's text and selection after it, and the
    /// command, whose dialog opens when it has one.
    #[must_use]
    pub fn apply(
        &self,
        index: usize,
        text: &str,
        catalogue: Strings,
    ) -> Option<(TextEdit, SlashCommandId)> {
        let named = self.visible().get(index)?;
        let query = self.query.as_ref()?;
        let edit = apply_slash_command(
            text,
            query.start..query.end,
            &named.command,
            catalogue.chat().link_text_placeholder(),
        );
        Some((edit, named.command.id))
    }
}

/// The command list, drawn above the composer's top edge, wider than the ":" and "@" lists so
/// descriptions keep their words.
#[derive(IntoElement)]
pub struct SlashMenuList {
    pub title: SharedString,
    /// "16 commands. Up and Down to choose, Enter or Tab to apply."
    pub count_sentence: SharedString,
    pub commands: Vec<NamedSlashCommand>,
    pub active_index: usize,
    /// The listbox's scroll, moved by the arrows to the active row.
    pub scroll: ScrollHandle,
    pub on_choose: RowHandler,
    pub on_hover: RowHandler,
}

impl RenderOnce for SlashMenuList {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = theme(cx);
        let count = self.commands.len();
        let mut previous: Option<SlashCommandId> = None;
        let rows = self
            .commands
            .into_iter()
            .enumerate()
            .map(|(index, named)| {
                let is_active = index == self.active_index;
                let on_choose = self.on_choose.clone();
                let on_hover = self.on_hover.clone();
                let markup = named.command.markup;
                let spoken = if markup.is_empty() {
                    format!("{}, {}", named.name, named.description)
                } else {
                    format!("{}, {}, {markup}", named.name, named.description)
                };
                let starts_commands =
                    previous.is_some_and(|id| !is_command(id)) && is_command(named.command.id);
                previous = Some(named.command.id);
                let row = pill_row(
                    ElementId::NamedInteger("composer-command".into(), index as u64),
                    is_active,
                    window,
                    cx,
                )
                .role(Role::ListBoxOption)
                .aria_label(spoken)
                .aria_selected(is_active)
                .aria_position_in_set(index + 1)
                .on_mouse_move(move |_, window, cx| on_hover(index, window, cx))
                .on_click(move |_, window, cx| on_choose(index, window, cx))
                .child(icon_plate(icon_of(named.command.id), is_active, cx))
                .child(
                    with_type(div(), TYPE_MENU_ITEM)
                        .flex_none()
                        .max_w(relative(0.5))
                        .text_color(color(tokens.component_composer_suggestions_row_name_text))
                        .child(named.name),
                )
                .child(
                    with_type(div(), TYPE_BODY)
                        .min_w_0()
                        .flex_1()
                        .text_color(color(
                            tokens.component_composer_suggestions_row_description_text,
                        ))
                        .child(named.description),
                )
                .when(!markup.is_empty(), |row| {
                    // What the command writes, as a key to press: the menu teaches the Markdown.
                    row.child(
                        with_type(div(), TYPE_CODE)
                            .flex()
                            .flex_none()
                            .items_center()
                            .justify_center()
                            .whitespace_nowrap()
                            .h(length(COMPONENT_COMPOSER_SUGGESTIONS_KEY_HEIGHT))
                            .min_w(length(COMPONENT_COMPOSER_SUGGESTIONS_KEY_MIN_WIDTH))
                            .px(length(COMPONENT_COMPOSER_SUGGESTIONS_KEY_PADDING_INLINE))
                            .rounded(length(COMPONENT_COMPOSER_SUGGESTIONS_KEY_RADIUS))
                            .bg(color(tokens.component_composer_suggestions_key_background))
                            .shadow(vec![lip(
                                color(tokens.component_composer_suggestions_key_lip),
                                COMPONENT_COMPOSER_SUGGESTIONS_KEY_LIP_HEIGHT,
                            )])
                            .text_color(color(tokens.component_composer_suggestions_key_text))
                            .child(markup),
                    )
                });
                // The rule sits inside the row's slot, so the arrows still scroll to the row's index.
                div()
                    .flex()
                    .flex_none()
                    .flex_col()
                    .when(starts_commands, |slot| slot.child(dotted_rule(cx)))
                    .child(row)
            })
            .collect::<Vec<_>>();

        suggestion_bubble(
            "composer-commands",
            self.title.clone(),
            COMPONENT_COMPOSER_SUGGESTIONS_COMMAND_LIST_WIDTH,
            div()
                .id("composer-commands-listbox")
                .role(Role::ListBox)
                .aria_label(self.title)
                .aria_description(self.count_sentence)
                .aria_size_of_set(count)
                .track_scroll(&self.scroll)
                .overflow_y_scroll()
                .children(rows),
            cx,
        )
    }
}

/// The commands (text and dialogs), after the formatting: a dotted rule goes between them.
fn is_command(id: SlashCommandId) -> bool {
    matches!(id, SlashCommandId::Shrug | SlashCommandId::Tableflip) || is_dialog_command(id)
}

/// The dotted rule between the formatting and the commands.
fn dotted_rule(cx: &App) -> impl IntoElement {
    let dot = color(theme(cx).component_composer_suggestions_separator_dot);
    canvas(
        |_, _, _| {},
        move |bounds, (), window, _| {
            let diameter = COMPONENT_COMPOSER_SUGGESTIONS_SEPARATOR_DOT_SIZE;
            let top = bounds.origin.y + (bounds.size.height - px(diameter)) / 2.0;
            let width = f32::from(bounds.size.width);
            let mut x = COMPONENT_COMPOSER_SUGGESTIONS_SEPARATOR_SPACING / 2.0;
            while x + diameter <= width {
                window.paint_quad(
                    fill(
                        Bounds::new(
                            point(bounds.origin.x + px(x), top),
                            size(px(diameter), px(diameter)),
                        ),
                        dot,
                    )
                    .corner_radii(px(diameter / 2.0)),
                );
                x += COMPONENT_COMPOSER_SUGGESTIONS_SEPARATOR_SPACING;
            }
        },
    )
    .flex_none()
    .h(length(COMPONENT_COMPOSER_SUGGESTIONS_SEPARATOR_HEIGHT))
    .mx(length(
        COMPONENT_COMPOSER_SUGGESTIONS_SEPARATOR_MARGIN_INLINE,
    ))
    .my(length(SPACE_2XS))
}

impl std::fmt::Debug for SlashMenuList {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("SlashMenuList")
            .field("title", &self.title)
            .field("active_index", &self.active_index)
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn french() -> Strings {
        Strings::new(Language::French)
    }

    fn ids(state: &SlashMenuState) -> Vec<SlashCommandId> {
        state
            .visible()
            .iter()
            .map(|named| named.command.id)
            .collect()
    }

    #[test]
    fn lists_the_commands_in_the_reader_s_language_and_finds_english_names() {
        let mut state = SlashMenuState::default();
        state.set_card_permissions(rights([true, true, true, false]));
        state.refresh("/gr", Some(3), french());
        assert_eq!(ids(&state), [SlashCommandId::Bold]);
        assert_eq!(state.visible()[0].name, "Gras");
        state.refresh("/bold", Some(5), french());
        assert_eq!(ids(&state), [SlashCommandId::Bold]);
        state.refresh("Salut /gras", Some(11), french());
        assert_eq!(state.visible(), []);
    }

    #[test]
    fn offers_the_dialogs_only_with_their_permission() {
        let mut state = SlashMenuState::default();
        state.refresh("/", Some(1), french());
        assert!(!ids(&state).iter().any(|id| is_dialog_command(*id)));
        state.set_card_permissions(rights([true, false, false, false]));
        state.refresh("/", Some(1), french());
        assert_eq!(ids(&state).last(), Some(&SlashCommandId::Poll));
        state.set_card_permissions(rights([false, true, false, false]));
        state.refresh("/", Some(1), french());
        let all = ids(&state);
        assert_eq!(
            all[all.len() - 2..],
            [SlashCommandId::Checklist, SlashCommandId::ProgressBar]
        );
        state.set_card_permissions(rights([false, false, true, false]));
        state.refresh("/rolemenu", Some(9), french());
        assert_eq!(ids(&state), [SlashCommandId::RoleMenu]);
        assert_eq!(state.visible()[0].name, "Menu de rôles");
        state.set_card_permissions(rights([false, false, false, true]));
        state.refresh("/eff", Some(4), french());
        assert_eq!(ids(&state), [SlashCommandId::Clear]);
        state.set_card_permissions(rights([true, true, true, false]));
        state.refresh("/clear", Some(6), french());
        assert_eq!(ids(&state), [], "only moderators are offered /clear");
    }

    fn rights([polls, checklists, role_menus, purge]: [bool; 4]) -> CardCommandRights {
        CardCommandRights {
            can_create_polls: polls,
            can_create_checklists: checklists,
            can_create_role_menus: role_menus,
            can_purge_messages: purge,
        }
    }

    #[test]
    fn arrows_wrap_esc_hides_until_the_word_changes_and_a_choice_writes_its_markdown() {
        let mut state = SlashMenuState::default();
        state.refresh("/co", Some(3), french());
        assert_eq!(
            ids(&state),
            [SlashCommandId::InlineCode, SlashCommandId::CodeBlock]
        );
        assert!(state.move_active("up"));
        assert_eq!(state.active_index(), 1);
        let (edit, id) = state.apply(1, "/co", french()).expect("a command at row 1");
        assert_eq!(id, SlashCommandId::CodeBlock);
        assert_eq!(
            (edit.text.as_str(), edit.selection_start),
            ("```\n\n```", 4)
        );
        state.dismiss();
        assert_eq!(state.visible(), []);
        state.refresh("/cod", Some(4), french());
        assert_eq!(state.visible(), []);
        state.refresh("a\n/cod", Some(6), french());
        assert_eq!(state.visible().len(), 2);
    }

    #[test]
    fn up_from_the_first_command_reaches_the_last_of_the_full_list() {
        let mut state = SlashMenuState::default();
        state.refresh("/", Some(1), french());
        let last = state.visible().len() - 1;
        assert!(last > 8, "more commands than the list shows at once");
        assert!(state.move_active("up"));
        assert_eq!(state.active_index(), last);
        assert!(state.move_active("down"));
        assert_eq!(state.active_index(), 0);
    }
}

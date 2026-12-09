//! "Create a role menu" and "Edit the role menu" (ADR-0069), opened from the composer's
//! "/rolemenu" or a menu's "Edit": a title, an optional description, the mode, and 1 to 20 roles,
//! each with its label (the role's name until one is typed) and an optional emoji from the emoji
//! picker. "Add a role" lists only the roles the reader may hand out without a moderator; the
//! instance checks them again. A missing text is said once the action is pressed, which then
//! focuses the first field to fix. Sending goes through the outbox, so the dialog closes at once.
//!
//! shortcut: "Add a role" opens an inline list of role pills rather than the web's pop-over menu;
//! a select primitive would bring it closer.

use std::collections::HashMap;
use std::rc::Rc;

use gpui::{
    App, AppContext as _, Bounds, Context, Entity, Focusable as _, InteractiveElement as _,
    IntoElement, ParentElement as _, Pixels, Render, Role as AccessRole, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, WeakEntity, Window, div,
    prelude::FluentBuilder as _,
};
use gpui_component::input::{InputEvent, InputState, Textarea, TextareaState};
use mellow_client_core::shared_logic::custom_emoji::{ReactionAppearance, reaction_appearance};
use mellow_client_core::shared_logic::emoji_picker::PickerEmoji;
use mellow_client_core::shared_logic::poll_form::{TextProblem, character_count};
use mellow_client_core::shared_logic::role_menu_form::{
    RoleMenuDraft, RoleMenuOptionDraft, can_add_role_menu_option, new_role_menu_of,
    option_draft_of, role_menu_draft_of, role_menu_draft_problems, roles_not_chosen,
};
use mellow_client_core::state::{MessageCard, reaction_key};
use mellow_protocol::{
    CustomEmoji, MAXIMUM_ROLE_MENU_DESCRIPTION_LENGTH, MAXIMUM_ROLE_MENU_OPTION_LABEL_LENGTH,
    MAXIMUM_ROLE_MENU_OPTIONS, MAXIMUM_ROLE_MENU_TITLE_LENGTH, Role, RoleMenu, RoleMenuMode,
    Snowflake,
};

use super::ConversationView;
use super::cards::CardDialogDone;
use crate::components::{
    Button, ButtonVariant, ChoiceGroup, ChoiceLegend, ChoiceOption, IconButton, ModalDialog,
    ModalDialogEvent, OutsideClickDismissal, TextField, bounds_recorder, focus_ring,
    inset_focus_ring, is_focus_visible, remembered_focus_handle, with_type,
};
use crate::emoji_picker::{
    EmojiPicker, EmojiPickerEvent, EmojiPickerServer, note_emoji_used, recent_emoji,
};
use crate::i18n::strings;
use crate::messages::reaction_emoji;
use crate::settings::server::role_dot;
use crate::theme::icons::IconName;
use crate::theme::tokens::{
    COMPONENT_BUTTON_ICON_SIZE_SMALL, COMPONENT_BUTTON_PADDING_INLINE,
    COMPONENT_DIALOG_SECTION_GAP, COMPONENT_ROLE_MENU_EMOJI_SIZE, COMPONENT_ROLE_MENU_OPTIONS_GAP,
    COMPONENT_ROLES_ROW_DOT_SIZE, COMPONENT_TEXT_FIELD_BORDER_WIDTH,
    COMPONENT_TEXT_FIELD_HELPER_GAP, COMPONENT_TEXT_FIELD_ICON_SIZE,
    COMPONENT_TEXT_FIELD_LABEL_GAP, COMPONENT_TEXT_FIELD_PADDING_INLINE,
    COMPONENT_TEXT_FIELD_RADIUS, SIZE_HIT_WEB_MIN, SPACE_2XS, SPACE_SM, SPACE_XS, TYPE_BODY,
    TYPE_BODY_LG, TYPE_BODY_SM, TYPE_CATEGORY,
};
use crate::theme::{color, length, theme};

/// The description grows from two lines up to six, then scrolls.
const DESCRIPTION_ROWS: (usize, usize) = (2, 6);

type DoneHandler = Rc<dyn Fn(CardDialogDone, &mut App)>;

/// What the dialog knows of the server when it opens.
pub(super) struct RoleMenuServer {
    pub(super) name: SharedString,
    /// Every role, to name a menu's options; `offered` are those the reader may hand out.
    pub(super) roles: Vec<Role>,
    pub(super) offered: Vec<Role>,
    pub(super) emojis: Vec<CustomEmoji>,
    pub(super) reader_id: Option<Snowflake>,
}

/// One role of the menu being written, with its label's field.
struct OptionRow {
    role_id: Snowflake,
    role_name: String,
    colour: u32,
    label: Entity<InputState>,
    emoji: Option<String>,
    emoji_button_bounds: Entity<Option<Bounds<Pixels>>>,
    _subscription: Subscription,
}

pub(super) struct RoleMenuForm {
    /// `Some` edits that message's menu; `None` creates one.
    message_id: Option<Snowflake>,
    title: Entity<InputState>,
    description: Entity<TextareaState>,
    mode: RoleMenuMode,
    options: Vec<OptionRow>,
    server: RoleMenuServer,
    is_picking_role: bool,
    has_tried_sending: bool,
    /// The emoji picker and the role it chooses for.
    emoji_picker: Option<(Snowflake, Entity<EmojiPicker>, Subscription)>,
    picker_dismissal: OutsideClickDismissal<Snowflake>,
    dialog: Option<WeakEntity<ModalDialog>>,
    on_done: DoneHandler,
    subscriptions: Vec<Subscription>,
}

/// Opens the dialog over the window, focus in its title; `on_done` hears how it ended.
pub(super) fn open_role_menu_dialog(
    message_id: Option<Snowflake>,
    current: Option<&RoleMenu>,
    server: RoleMenuServer,
    window: &mut Window,
    cx: &mut Context<ConversationView>,
    on_done: impl Fn(CardDialogDone, &mut App) + 'static,
) -> (Entity<ModalDialog>, Subscription) {
    let words = strings(cx).role_menus();
    let on_done: DoneHandler = Rc::new(on_done);
    let draft = role_menu_draft_of(current, &server.roles);
    let form =
        cx.new(|cx| RoleMenuForm::new(message_id, &draft, server, on_done.clone(), window, cx));
    let (title, submit) = if message_id.is_some() {
        (words.edit_title(), words.save())
    } else {
        (words.create(), words.send())
    };
    let dialog = cx.new(|cx| {
        ModalDialog::new(title, strings(cx).common().cancel(), window, cx)
            .subtitle(words.create_subtitle())
            .submit(submit, submit, false)
            .body(form.clone().into())
    });
    form.update(cx, |form, cx| {
        let submitted = cx.subscribe_in(
            &dialog,
            window,
            |form: &mut RoleMenuForm, dialog, event: &ModalDialogEvent, window, cx| {
                if *event == ModalDialogEvent::Submitted {
                    form.send(dialog, window, cx);
                }
            },
        );
        form.subscriptions.push(submitted);
        form.dialog = Some(dialog.downgrade());
    });
    let title_focus = form.read(cx).title.read(cx).focus_handle(cx);
    window.focus(&title_focus, cx);
    let subscription = cx.subscribe(&dialog, move |_, _, event: &ModalDialogEvent, cx| {
        if *event == ModalDialogEvent::Closed {
            on_done(CardDialogDone::Closed, cx);
        }
    });
    (dialog, subscription)
}

impl RoleMenuForm {
    fn new(
        message_id: Option<Snowflake>,
        draft: &RoleMenuDraft,
        server: RoleMenuServer,
        on_done: DoneHandler,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let words = strings(cx).role_menus();
        let title = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(words.title_placeholder())
                .default_value(draft.title.clone())
        });
        let description = cx.new(|cx| {
            let mut input =
                TextareaState::new(window, cx).auto_grow(DESCRIPTION_ROWS.0, DESCRIPTION_ROWS.1);
            input.set_value(draft.description.clone(), window, cx);
            input
        });
        let subscriptions = vec![
            cx.subscribe_in(
                &title,
                window,
                |form: &mut Self, _, event: &InputEvent, window, cx| match event {
                    InputEvent::PressEnter { .. } => form.description_focus(window, cx),
                    InputEvent::Change => cx.notify(),
                    _ => {}
                },
            ),
            cx.subscribe(&description, |_, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            }),
        ];
        let mut form = Self {
            message_id,
            title,
            description,
            mode: draft.mode,
            options: Vec::new(),
            server,
            is_picking_role: false,
            has_tried_sending: false,
            emoji_picker: None,
            picker_dismissal: OutsideClickDismissal::default(),
            dialog: None,
            on_done,
            subscriptions,
        };
        for option in &draft.options {
            form.push_option(option, window, cx);
        }
        form
    }

    fn description_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let focus = self.description.read(cx).focus_handle(cx);
        window.focus(&focus, cx);
    }

    fn push_option(
        &mut self,
        option: &RoleMenuOptionDraft,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let role = self
            .server
            .roles
            .iter()
            .find(|role| role.id == option.role_id);
        let (role_name, colour) = role.map_or_else(
            || (option.label.clone(), 0),
            |role| (role.name.clone(), role.color),
        );
        let label = cx.new(|cx| InputState::new(window, cx).default_value(option.label.clone()));
        let subscription = cx.subscribe_in(
            &label,
            window,
            |form: &mut Self, _, event: &InputEvent, window, cx| match event {
                InputEvent::PressEnter { .. } => form.submit_from_field(window, cx),
                InputEvent::Change => cx.notify(),
                _ => {}
            },
        );
        self.options.push(OptionRow {
            role_id: option.role_id,
            role_name,
            colour,
            label,
            emoji: option.emoji.clone(),
            emoji_button_bounds: cx.new(|_| None),
            _subscription: subscription,
        });
    }

    fn submit_from_field(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        if let Some(dialog) = self.dialog.as_ref().and_then(WeakEntity::upgrade) {
            dialog.update(cx, ModalDialog::submit_now);
        }
    }

    fn draft(&self, cx: &App) -> RoleMenuDraft {
        RoleMenuDraft {
            title: self.title.read(cx).value().to_string(),
            description: self.description.read(cx).value().to_string(),
            mode: self.mode,
            options: self
                .options
                .iter()
                .map(|row| RoleMenuOptionDraft {
                    role_id: row.role_id,
                    label: row.label.read(cx).value().to_string(),
                    emoji: row.emoji.clone(),
                })
                .collect(),
        }
    }

    fn chosen_role_ids(&self) -> Vec<Snowflake> {
        self.options.iter().map(|row| row.role_id).collect()
    }

    fn add_role(&mut self, role_id: Snowflake, window: &mut Window, cx: &mut Context<Self>) {
        if !can_add_role_menu_option(&self.draft(cx)) || self.chosen_role_ids().contains(&role_id) {
            return;
        }
        let Some(role) = self.server.offered.iter().find(|role| role.id == role_id) else {
            return;
        };
        let option = option_draft_of(role);
        self.push_option(&option, window, cx);
        self.is_picking_role = false;
        if let Some(row) = self.options.last() {
            row.label.update(cx, |input, cx| input.focus(window, cx));
        }
        cx.notify();
    }

    fn remove_role(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if index >= self.options.len() {
            return;
        }
        drop(self.options.remove(index));
        if let Some(row) = self
            .options
            .get(index)
            .or_else(|| self.options.get(index.wrapping_sub(1)))
        {
            row.label.update(cx, |input, cx| input.focus(window, cx));
        } else {
            self.title.update(cx, |input, cx| input.focus(window, cx));
        }
        cx.notify();
    }

    /// What the action sends, or focuses the first field to fix.
    fn send(&mut self, dialog: &Entity<ModalDialog>, window: &mut Window, cx: &mut Context<Self>) {
        let draft = self.draft(cx);
        let problems = role_menu_draft_problems(&draft);
        if !problems.has_any() {
            let menu = new_role_menu_of(&draft);
            let done = match self.message_id {
                Some(message_id) => CardDialogDone::UpdateRoleMenu(message_id, menu),
                None => CardDialogDone::Send(MessageCard::RoleMenu(menu)),
            };
            dialog.update(cx, |dialog, cx| dialog.request_close(window, cx));
            (self.on_done)(done, cx);
            return;
        }
        self.has_tried_sending = true;
        if problems.title.is_some() {
            self.title.update(cx, |input, cx| input.focus(window, cx));
        } else if problems.is_description_too_long {
            self.description_focus(window, cx);
        } else if let Some(row) = problems
            .labels
            .iter()
            .position(Option::is_some)
            .and_then(|index| self.options.get(index))
        {
            row.label.update(cx, |input, cx| input.focus(window, cx));
        } else {
            self.is_picking_role = true;
        }
        cx.notify();
    }

    // ---- The emoji ----

    fn toggle_emoji_picker(
        &mut self,
        role_id: Snowflake,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self
            .picker_dismissal
            .is_closing_click(window.mouse_position(), &role_id)
        {
            return;
        }
        if let Some((open_for, _, _)) = self.emoji_picker.take() {
            cx.notify();
            if open_for == role_id {
                return;
            }
        }
        let Some(anchor) = self
            .options
            .iter()
            .find(|row| row.role_id == role_id)
            .and_then(|row| *row.emoji_button_bounds.read(cx))
        else {
            return;
        };
        let reader_id = self.server.reader_id;
        let server = EmojiPickerServer {
            name: self.server.name.clone(),
            emojis: self.server.emojis.clone(),
        };
        let recent = recent_emoji(reader_id, cx);
        let picker =
            cx.new(|cx| EmojiPicker::open(anchor, recent, Some(server), window, cx).over_dialogs());
        let subscription = cx.subscribe_in(
            &picker,
            window,
            move |form, _, event: &EmojiPickerEvent, window, cx| match event {
                EmojiPickerEvent::Picked(emoji) => {
                    let key = match emoji {
                        PickerEmoji::Unicode(unicode) => {
                            note_emoji_used(reader_id, unicode, cx);
                            reaction_key(unicode)
                        }
                        PickerEmoji::Custom(_) => emoji.reaction_emoji(),
                    };
                    if let Some(row) = form.options.iter_mut().find(|row| row.role_id == role_id) {
                        row.emoji = Some(key);
                    }
                    form.emoji_picker = None;
                    cx.notify();
                }
                EmojiPickerEvent::Dismissed {
                    should_return_focus,
                } => {
                    let position = window.mouse_position();
                    let is_on_button = form
                        .options
                        .iter()
                        .find(|row| row.role_id == role_id)
                        .and_then(|row| *row.emoji_button_bounds.read(cx))
                        .is_some_and(|bounds| bounds.contains(&position));
                    if !should_return_focus && is_on_button {
                        form.picker_dismissal.remember(position, role_id);
                    } else {
                        form.picker_dismissal.forget();
                    }
                    form.emoji_picker = None;
                    cx.notify();
                }
            },
        );
        self.emoji_picker = Some((role_id, picker, subscription));
        cx.notify();
    }

    fn remove_emoji(&mut self, role_id: Snowflake, cx: &mut Context<Self>) {
        if let Some(row) = self.options.iter_mut().find(|row| row.role_id == role_id) {
            row.emoji = None;
        }
        cx.notify();
    }

    // ---- Drawing ----

    fn text_problem(
        &self,
        problem: Option<TextProblem>,
        maximum: usize,
        empty: &str,
        cx: &App,
    ) -> Option<String> {
        match problem {
            Some(TextProblem::TooLong) => Some(
                strings(cx)
                    .polls()
                    .text_too_long(i64::try_from(maximum).unwrap_or(i64::MAX)),
            ),
            Some(TextProblem::Empty) if self.has_tried_sending => Some(empty.to_owned()),
            _ => None,
        }
    }

    fn counter(used: usize, maximum: usize, cx: &App) -> String {
        strings(cx).polls().characters_used(
            i64::try_from(used).unwrap_or(i64::MAX),
            i64::try_from(maximum).unwrap_or(i64::MAX),
        )
    }

    fn render_description(&self, is_too_long: bool, window: &Window, cx: &App) -> gpui::AnyElement {
        let tokens = theme(cx);
        let words = strings(cx).role_menus();
        let text = self.description.read(cx).value().to_string();
        let counter = Self::counter(
            character_count(&text),
            MAXIMUM_ROLE_MENU_DESCRIPTION_LENGTH,
            cx,
        );
        let error = is_too_long.then(|| {
            strings(cx).polls().text_too_long(
                i64::try_from(MAXIMUM_ROLE_MENU_DESCRIPTION_LENGTH).unwrap_or(i64::MAX),
            )
        });
        let is_focused = self
            .description
            .read(cx)
            .focus_handle(cx)
            .is_focused(window);
        let spoken = match &error {
            Some(error) => format!(
                "{}, {} {counter} {error}",
                words.description(),
                words.description_hint()
            ),
            None => format!(
                "{}, {} {counter}",
                words.description(),
                words.description_hint()
            ),
        };
        div()
            .flex()
            .flex_col()
            .gap(length(COMPONENT_TEXT_FIELD_LABEL_GAP))
            .child(
                with_type(div(), TYPE_CATEGORY)
                    .text_color(color(tokens.component_text_field_label_text))
                    .child(words.description()),
            )
            .child(
                with_type(div(), TYPE_BODY_LG)
                    .relative()
                    .px(length(COMPONENT_TEXT_FIELD_PADDING_INLINE))
                    .py(length(SPACE_XS))
                    .rounded(length(COMPONENT_TEXT_FIELD_RADIUS))
                    .border(length(COMPONENT_TEXT_FIELD_BORDER_WIDTH))
                    .border_color(color(if is_too_long {
                        tokens.color_text_danger
                    } else {
                        tokens.component_text_field_border
                    }))
                    .bg(color(tokens.component_text_field_background))
                    .text_color(color(tokens.component_text_field_text))
                    .child(
                        Textarea::new(&self.description)
                            .appearance(false)
                            .aria_label(SharedString::from(spoken)),
                    )
                    .when(is_focused, |field| {
                        field.child(focus_ring(COMPONENT_TEXT_FIELD_RADIUS, cx))
                    }),
            )
            .child(
                with_type(div(), TYPE_BODY)
                    .mt(length(
                        COMPONENT_TEXT_FIELD_HELPER_GAP - COMPONENT_TEXT_FIELD_LABEL_GAP,
                    ))
                    .text_color(color(tokens.component_text_field_helper_text))
                    .child(format!("{} {counter}", words.description_hint())),
            )
            .when_some(error, |column, error| {
                column.child(
                    with_type(div(), TYPE_BODY)
                        .text_color(color(tokens.color_text_danger))
                        .child(error),
                )
            })
            .into_any_element()
    }

    fn render_mode(&self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let words = strings(cx).role_menus();
        let modes = [
            RoleMenuMode::Multiple,
            RoleMenuMode::Single,
            RoleMenuMode::Verification,
        ];
        let options = vec![
            ChoiceOption::new(words.modes().multiple())
                .description(words.mode_descriptions().multiple()),
            ChoiceOption::new(words.modes().single())
                .description(words.mode_descriptions().single()),
            ChoiceOption::new(words.modes().verification())
                .description(words.mode_descriptions().verification()),
        ];
        let checked = modes
            .iter()
            .position(|mode| *mode == self.mode)
            .unwrap_or(0);
        let form = cx.entity();
        ChoiceGroup::new("role-menu-mode", words.mode(), options, checked)
            .legend(ChoiceLegend::Field)
            .on_select(move |index, _, cx| {
                form.update(cx, |form, cx| {
                    if let Some(mode) = modes.get(index) {
                        form.mode = *mode;
                    }
                    cx.notify();
                });
            })
            .into_any_element()
    }

    /// The emoji's button: the chosen emoji, or a smiley to choose one.
    fn emoji_button(
        &self,
        index: usize,
        row: &OptionRow,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let words = strings(cx).role_menus();
        let role_id = row.role_id;
        let position = i64::try_from(index + 1).unwrap_or(i64::MAX);
        let custom_emojis = self.custom_emojis_by_id();
        let appearance = row
            .emoji
            .as_deref()
            .map(|key| reaction_appearance(key, &custom_emojis));
        let label: SharedString = match &appearance {
            None => words.choose_emoji(position),
            Some(ReactionAppearance::Unicode(emoji)) => words.change_emoji(position, emoji),
            Some(ReactionAppearance::Custom(emoji)) => {
                words.change_emoji(position, &format!(":{}:", emoji.name))
            }
            Some(ReactionAppearance::Deleted) => {
                words.change_emoji(position, strings(cx).reactions().deleted_emoji())
            }
        }
        .into();
        let form = cx.entity().downgrade();
        let is_open = self
            .emoji_picker
            .as_ref()
            .is_some_and(|(open_for, _, _)| *open_for == role_id);
        let button = match appearance {
            None => IconButton::new(("role-menu-emoji", index), IconName::Smiley, label)
                .sizes(SIZE_HIT_WEB_MIN, COMPONENT_TEXT_FIELD_ICON_SIZE)
                .on_click(move |window, cx| {
                    let _ =
                        form.update(cx, |form, cx| form.toggle_emoji_picker(role_id, window, cx));
                })
                .into_any_element(),
            Some(appearance) => {
                let id = gpui::ElementId::from(("role-menu-emoji", index));
                let focus = remembered_focus_handle(&id, window, cx);
                let is_ring_shown = is_focus_visible(&focus, window);
                div()
                    .id(id)
                    .role(AccessRole::Button)
                    .aria_label(label)
                    .aria_expanded(is_open)
                    .track_focus(&focus)
                    .relative()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .size(length(SIZE_HIT_WEB_MIN))
                    .rounded(length(COMPONENT_TEXT_FIELD_RADIUS))
                    .cursor_pointer()
                    .on_click(move |_, window, cx| {
                        let _ = form
                            .update(cx, |form, cx| form.toggle_emoji_picker(role_id, window, cx));
                    })
                    .child(reaction_emoji(
                        &appearance,
                        COMPONENT_ROLE_MENU_EMOJI_SIZE,
                        window,
                        cx,
                    ))
                    .when(is_ring_shown, |button| {
                        button.child(inset_focus_ring(COMPONENT_TEXT_FIELD_RADIUS, cx))
                    })
                    .into_any_element()
            }
        };
        div()
            .relative()
            .flex_none()
            .child(button)
            .child(bounds_recorder(row.emoji_button_bounds.clone()))
            .into_any_element()
    }

    fn custom_emojis_by_id(&self) -> HashMap<Snowflake, CustomEmoji> {
        self.server
            .emojis
            .iter()
            .map(|emoji| (emoji.id, emoji.clone()))
            .collect()
    }

    #[allow(clippy::too_many_lines)] // One section, in the order it is drawn.
    fn render_roles(&self, window: &mut Window, cx: &mut Context<Self>) -> gpui::AnyElement {
        let tokens = theme(cx);
        let words = strings(cx).role_menus();
        let draft = self.draft(cx);
        let problems = role_menu_draft_problems(&draft);
        let entity = cx.entity().downgrade();
        let rows: Vec<gpui::AnyElement> = self
            .options
            .iter()
            .zip(&problems.labels)
            .enumerate()
            .map(|(index, (row, problem))| {
                let role_id = row.role_id;
                let position = i64::try_from(index + 1).unwrap_or(i64::MAX);
                let used = character_count(&row.label.read(cx).value());
                let field = TextField::new(
                    ("role-menu-label", index),
                    words.label(position),
                    &row.label,
                )
                .label_hidden()
                .helper(Self::counter(
                    used,
                    MAXIMUM_ROLE_MENU_OPTION_LABEL_LENGTH,
                    cx,
                ));
                let field = match self.text_problem(
                    *problem,
                    MAXIMUM_ROLE_MENU_OPTION_LABEL_LENGTH,
                    words.label_empty(),
                    cx,
                ) {
                    Some(error) => field.error(error),
                    None => field,
                };
                let remove = entity.clone();
                let remove_emoji = entity.clone();
                div()
                    .flex()
                    .flex_col()
                    .gap(length(COMPONENT_TEXT_FIELD_LABEL_GAP))
                    .child(
                        with_type(div(), TYPE_CATEGORY)
                            .flex()
                            .items_center()
                            .gap(length(SPACE_XS))
                            .text_color(color(tokens.component_text_field_label_text))
                            .child(role_dot(row.colour, COMPONENT_ROLES_ROW_DOT_SIZE, cx))
                            .child(div().min_w_0().child(row.role_name.clone())),
                    )
                    .child(
                        div()
                            .flex()
                            .items_start()
                            .gap(length(SPACE_2XS))
                            .child(div().flex_1().min_w_0().child(field))
                            .child(self.emoji_button(index, row, window, cx))
                            .when(row.emoji.is_some(), |line| {
                                line.child(
                                    IconButton::new(
                                        ("role-menu-emoji-remove", index),
                                        IconName::XCircle,
                                        words.no_emoji(),
                                    )
                                    .sizes(SIZE_HIT_WEB_MIN, COMPONENT_TEXT_FIELD_ICON_SIZE)
                                    .on_click(move |_, cx| {
                                        let _ = remove_emoji
                                            .update(cx, |form, cx| form.remove_emoji(role_id, cx));
                                    }),
                                )
                            })
                            .child(
                                IconButton::close(
                                    ("role-menu-remove", index),
                                    words.remove_role(position),
                                )
                                .sizes(SIZE_HIT_WEB_MIN, COMPONENT_TEXT_FIELD_ICON_SIZE)
                                .on_click(move |window, cx| {
                                    let _ = remove
                                        .update(cx, |form, cx| form.remove_role(index, window, cx));
                                }),
                            ),
                    )
                    .into_any_element()
            })
            .collect();
        let offered: Vec<&Role> = self.server.offered.iter().collect();
        let left_to_add = roles_not_chosen(&offered, &self.chosen_role_ids());
        let can_add = can_add_role_menu_option(&draft);
        let roles_left =
            i64::try_from(MAXIMUM_ROLE_MENU_OPTIONS.saturating_sub(self.options.len()))
                .unwrap_or(0);
        let toggle = entity.clone();
        let picker: Option<gpui::AnyElement> = (self.is_picking_role && can_add).then(|| {
            if left_to_add.is_empty() {
                return with_type(div(), TYPE_BODY_SM)
                    .text_color(color(tokens.component_text_field_helper_text))
                    .child(if self.server.offered.is_empty() {
                        words.no_grantable_role()
                    } else {
                        words.every_role_chosen()
                    })
                    .into_any_element();
            }
            div()
                .id("role-menu-offered")
                .role(AccessRole::Group)
                .aria_label(SharedString::from(words.add_role()))
                .flex()
                .flex_wrap()
                .gap(length(COMPONENT_ROLE_MENU_OPTIONS_GAP))
                .children(left_to_add.into_iter().map(|role| {
                    let role_id = role.id;
                    let add = entity.clone();
                    Button::new(("role-menu-offer", role_id.raw()), role.name.clone())
                        .debug_selector("role-menu-offer")
                        .variant(ButtonVariant::Secondary)
                        .leading_icon(IconName::Plus, COMPONENT_BUTTON_ICON_SIZE_SMALL)
                        .on_click(move |window, cx| {
                            let _ = add.update(cx, |form, cx| form.add_role(role_id, window, cx));
                        })
                }))
                .into_any_element()
        });
        div()
            .flex()
            .flex_col()
            .gap(length(COMPONENT_TEXT_FIELD_LABEL_GAP))
            .child(
                with_type(div(), TYPE_CATEGORY)
                    .text_color(color(tokens.component_text_field_label_text))
                    .child(words.roles()),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(length(COMPONENT_TEXT_FIELD_HELPER_GAP))
                    .children(rows),
            )
            .when(
                problems.has_no_option && self.has_tried_sending,
                |section| {
                    section.child(
                        with_type(div(), TYPE_BODY_SM)
                            .text_color(color(tokens.component_dialog_error_text))
                            .child(words.too_few_roles()),
                    )
                },
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_x(length(SPACE_SM))
                    .when(can_add, |footer| {
                        // Its label lines up with the fields' edge; the hover wash reaches past it.
                        footer.child(
                            div().ml(-length(COMPONENT_BUTTON_PADDING_INLINE)).child(
                                Button::new("role-menu-add", words.add_role())
                                    .debug_selector("role-menu-add")
                                    .leading_icon(IconName::Plus, COMPONENT_BUTTON_ICON_SIZE_SMALL)
                                    .variant(ButtonVariant::Ghost)
                                    .expanded(self.is_picking_role)
                                    .on_click(move |_, cx| {
                                        let _ = toggle.update(cx, |form, cx| {
                                            form.is_picking_role = !form.is_picking_role;
                                            cx.notify();
                                        });
                                    }),
                            ),
                        )
                    })
                    .child(
                        with_type(div(), TYPE_BODY_SM)
                            .text_color(color(tokens.component_text_field_helper_text))
                            .child(words.roles_left(roles_left)),
                    ),
            )
            .children(picker)
            .into_any_element()
    }
}

impl Render for RoleMenuForm {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let words = strings(cx).role_menus();
        let draft = self.draft(cx);
        let problems = role_menu_draft_problems(&draft);
        let title =
            TextField::new("role-menu-title", words.title(), &self.title).helper(Self::counter(
                character_count(&draft.title),
                MAXIMUM_ROLE_MENU_TITLE_LENGTH,
                cx,
            ));
        let title = match self.text_problem(
            problems.title,
            MAXIMUM_ROLE_MENU_TITLE_LENGTH,
            words.title_empty(),
            cx,
        ) {
            Some(error) => title.error(error),
            None => title,
        };
        let description = self.render_description(problems.is_description_too_long, window, cx);
        let mode = self.render_mode(cx);
        let roles = self.render_roles(window, cx);
        div()
            .flex()
            .flex_col()
            .gap(length(COMPONENT_DIALOG_SECTION_GAP))
            .child(title)
            .child(description)
            .child(mode)
            .child(roles)
            .when_some(self.emoji_picker.as_ref(), |column, (_, picker, _)| {
                column.child(picker.clone())
            })
    }
}

impl std::fmt::Debug for RoleMenuForm {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("RoleMenuForm")
            .field("message_id", &self.message_id)
            .field("options", &self.options.len())
            .finish_non_exhaustive()
    }
}

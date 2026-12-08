//! "New message" and "Add friends" (`PeoplePickerDialog.svelte`, DESIGN.md §5.6, ADR-0026, owner's
//! mockup of 2026-12-08), in `ModalDialog`'s frame: your friends as pills with their status, a
//! pill search holding the ones picked as apricot chips, how many a group holds, then one action
//! that says what it does. One friend opens (or finds) your conversation with them; several make
//! a new group, with an optional name. In a group, the friends already in it are left out and the
//! picked ones are added, one request at a time. With no friends yet, Melli's card and "Add
//! friend" as the action.

use gpui::{
    AnyElement, App, AppContext as _, BoxShadow, Context, ElementId, Entity, EventEmitter,
    Focusable as _, Hsla, InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _,
    Render, Role, SharedString, StatefulInteractiveElement as _, Styled as _, Subscription,
    Toggled, Window, div, point, prelude::FluentBuilder as _, px,
};
use gpui_component::input::{Input, InputEvent, InputState};
use mellow_client_core::ClientError;
use mellow_client_core::interface_sounds::InterfaceSound;
use mellow_client_core::shared_logic::format::display_name;
use mellow_client_core::shared_logic::group_conversations::{
    friends_matching, participant_count, picker_room,
};
use mellow_protocol::{
    ApiErrorCode, MAXIMUM_GROUP_CONVERSATION_NAME_LENGTH, PublicUser, RelationshipKind, Snowflake,
};

use super::{conversation_display_name, presence_name, shown_presence};
use crate::components::{
    Avatar, AvatarPerson, LiveRegion as _, Melli, MelliState, ModalDialog, ModalDialogEvent,
    TextField, focus_ring, icon, inset_focus_ring, is_focus_visible, is_picture_row_pointed_at,
    remembered_focus_handle, remembered_hover, track_picture_row_pointer, with_type,
};
use crate::i18n::strings;
use crate::interface_sounds::play_interface_sound;
use crate::session::Session;
use crate::shell::profile_picture;
use crate::sign_in_form::describe_error;
use crate::theme::icons::IconName;
use crate::theme::tokens::{
    COMPONENT_BUTTON_DISABLED_OPACITY, COMPONENT_PEOPLE_PICKER_CHECK_ICON_SIZE,
    COMPONENT_PEOPLE_PICKER_CHECK_INSET_HEIGHT, COMPONENT_PEOPLE_PICKER_CHECK_SIZE,
    COMPONENT_PEOPLE_PICKER_CHIP_AVATAR_SIZE, COMPONENT_PEOPLE_PICKER_CHIP_CONTENT_GAP,
    COMPONENT_PEOPLE_PICKER_CHIP_GAP, COMPONENT_PEOPLE_PICKER_CHIP_HEIGHT,
    COMPONENT_PEOPLE_PICKER_CHIP_LIP_HEIGHT, COMPONENT_PEOPLE_PICKER_CHIP_PADDING_END,
    COMPONENT_PEOPLE_PICKER_CHIP_PADDING_START, COMPONENT_PEOPLE_PICKER_COUNTER_PADDING_INLINE,
    COMPONENT_PEOPLE_PICKER_EMPTY_GAP, COMPONENT_PEOPLE_PICKER_EMPTY_LIP_HEIGHT,
    COMPONENT_PEOPLE_PICKER_EMPTY_MELLI_SIZE, COMPONENT_PEOPLE_PICKER_EMPTY_PADDING,
    COMPONENT_PEOPLE_PICKER_EMPTY_RADIUS, COMPONENT_PEOPLE_PICKER_FOCUS_RING_WIDTH,
    COMPONENT_PEOPLE_PICKER_FRIEND_AVATAR_SIZE, COMPONENT_PEOPLE_PICKER_LIST_GAP,
    COMPONENT_PEOPLE_PICKER_LIST_MARGIN_TOP, COMPONENT_PEOPLE_PICKER_LIST_MAX_HEIGHT,
    COMPONENT_PEOPLE_PICKER_ROW_CONTENT_GAP, COMPONENT_PEOPLE_PICKER_ROW_LIP_HEIGHT,
    COMPONENT_PEOPLE_PICKER_ROW_MIN_HEIGHT, COMPONENT_PEOPLE_PICKER_ROW_PADDING_END,
    COMPONENT_PEOPLE_PICKER_ROW_PADDING_START, COMPONENT_PEOPLE_PICKER_SEARCH_HEIGHT,
    COMPONENT_PEOPLE_PICKER_SEARCH_INSET_HEIGHT, COMPONENT_PEOPLE_PICKER_SEARCH_MIN_WIDTH,
    COMPONENT_PEOPLE_PICKER_SEARCH_PADDING_END, COMPONENT_PEOPLE_PICKER_SEARCH_PADDING_START,
    COMPONENT_PEOPLE_PICKER_STATUS_SIZE, SPACE_2XS, SPACE_XS, TYPE_BODY, TYPE_BODY_LG,
    TYPE_BODY_SM, TYPE_HEADING_MD, TYPE_USER_PANEL_NAME,
};
use crate::theme::{color, length, theme};

/// What the picker asks of its host.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PeoplePickerEvent {
    /// Closed, done or not; focus is back on the opener.
    Closed,
    /// The conversation or new group to show, the composer focused.
    OpenConversation(Snowflake),
    /// "Add friend" with nobody to pick: the Friends space's Add friend tab.
    AddFriend,
}

pub struct PeoplePicker {
    session: Entity<Session>,
    /// The group to add to; `None` starts a conversation.
    group_id: Option<Snowflake>,
    dialog: Option<Entity<ModalDialog>>,
    search: Entity<InputState>,
    group_name: Entity<InputState>,
    picked_ids: Vec<Snowflake>,
    /// What the group's name field shows while empty.
    group_name_placeholder: String,
    is_busy: bool,
    subscriptions: Vec<Subscription>,
}

impl std::fmt::Debug for PeoplePicker {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("PeoplePicker")
            .field("group_id", &self.group_id)
            .field("picked_ids", &self.picked_ids)
            .finish_non_exhaustive()
    }
}

impl EventEmitter<PeoplePickerEvent> for PeoplePicker {}

/// What the picker offers now.
struct Choices {
    /// Every friend, by name.
    friends: Vec<PublicUser>,
    /// Friends not in the group yet.
    candidates: Vec<PublicUser>,
    /// Picked and still candidates, in the order picked: someone who stopped being a friend, or
    /// joined meanwhile, leaves the selection by themselves.
    picked: Vec<PublicUser>,
    /// Matching the search.
    shown: Vec<PublicUser>,
    room: usize,
    is_creating_group: bool,
}

impl PeoplePicker {
    /// Opens the picker over the window: for a new conversation, or to add people to `group_id`.
    pub fn open(
        session: Entity<Session>,
        group_id: Option<Snowflake>,
        window: &mut Window,
        cx: &mut App,
    ) -> Entity<Self> {
        let picker = cx.new(|cx| Self::new(session, group_id, window, cx));
        let catalogue = strings(cx);
        let words = catalogue.groups();
        let (title, subtitle) = {
            let picker = picker.read(cx);
            let state = picker.session.read(cx).state();
            let current_user_id = state.current_user().map(|user| user.id);
            match group_id.and_then(|group_id| state.direct_message_channel(group_id)) {
                Some(group) => (
                    words.add_title(&conversation_display_name(
                        group,
                        current_user_id,
                        catalogue,
                    )),
                    words.add_subtitle(),
                ),
                None => (words.new_message().to_owned(), words.picker_subtitle()),
            }
        };
        let has_candidates = !picker.read(cx).choices(cx).candidates.is_empty();
        let has_friends = !picker.read(cx).choices(cx).friends.is_empty();
        let body = picker.clone().into();
        let frame_icon = if group_id.is_some() {
            IconName::UserPlus
        } else {
            IconName::ChatCircle
        };
        let dialog = cx.new(|cx| {
            let dialog = ModalDialog::new(title, catalogue.common().cancel(), window, cx)
                .framed(frame_icon)
                .body(body);
            if has_candidates {
                dialog.subtitle(subtitle)
            } else {
                dialog
            }
        });
        picker.update(cx, |picker, cx| {
            let subscription = cx.subscribe_in(&dialog, window, Self::follow_dialog);
            picker.subscriptions.push(subscription);
            picker.dialog = Some(dialog);
            picker.sync_dialog(cx);
            // The search takes focus, as the web's `data-initial-focus`; with nobody to pick yet,
            // "Add friend".
            if has_candidates {
                picker
                    .search
                    .update(cx, |search, cx| search.focus(window, cx));
            } else if let Some(dialog) = picker.dialog.clone().filter(|_| !has_friends) {
                dialog.update(cx, |dialog, cx| dialog.focus_submit(window, cx));
            }
        });
        picker
    }

    fn new(
        session: Entity<Session>,
        group_id: Option<Snowflake>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let words = strings(cx).groups();
        let search =
            cx.new(|cx| InputState::new(window, cx).placeholder(words.search_placeholder()));
        let group_name = cx.new(|cx| {
            InputState::new(window, cx)
                .validate(|text, _| text.chars().count() <= MAXIMUM_GROUP_CONVERSATION_NAME_LENGTH)
        });
        let subscriptions = vec![
            cx.observe(&session, |picker, _, cx| {
                picker.sync_dialog(cx);
                cx.notify();
            }),
            cx.subscribe_in(
                &search,
                window,
                |picker, _, event: &InputEvent, window, cx| match event {
                    InputEvent::PressEnter { .. } => picker.pick_from_search(window, cx),
                    InputEvent::Change | InputEvent::Focus | InputEvent::Blur => cx.notify(),
                },
            ),
            cx.subscribe(&group_name, |picker, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    picker.submit(cx);
                }
            }),
        ];
        Self {
            session,
            group_id,
            dialog: None,
            search,
            group_name,
            picked_ids: Vec::new(),
            group_name_placeholder: String::new(),
            is_busy: false,
            subscriptions,
        }
    }

    #[cfg(test)]
    pub(crate) fn picked_ids(&self) -> &[Snowflake] {
        &self.picked_ids
    }

    /// The dialog holding the picker, drawn by the host.
    #[must_use]
    pub fn dialog(&self) -> Option<&Entity<ModalDialog>> {
        self.dialog.as_ref()
    }

    fn choices(&self, cx: &App) -> Choices {
        let state = self.session.read(cx).state();
        let current_user_id = state.current_user().map(|user| user.id);
        let friends: Vec<PublicUser> = state
            .relationships_of_kind(RelationshipKind::Friend)
            .into_iter()
            .map(|relationship| relationship.user.clone())
            .collect();
        let group = self
            .group_id
            .and_then(|group_id| state.direct_message_channel(group_id));
        let already_in: Vec<Snowflake> = group
            .map(|group| {
                group
                    .recipients
                    .iter()
                    .map(|recipient| recipient.id)
                    .collect()
            })
            .unwrap_or_default();
        let candidates: Vec<PublicUser> = friends
            .iter()
            .filter(|friend| !already_in.contains(&friend.id))
            .cloned()
            .collect();
        let picked: Vec<PublicUser> = self
            .picked_ids
            .iter()
            .filter_map(|user_id| {
                candidates
                    .iter()
                    .find(|candidate| candidate.id == *user_id)
                    .cloned()
            })
            .collect();
        let query = self.search.read(cx).value().to_string();
        let friend_refs: Vec<&PublicUser> = friends.iter().collect();
        let shown = friends_matching(&friend_refs, &query, &already_in)
            .into_iter()
            .cloned()
            .collect();
        let participants_already_in =
            group.map_or(1, |group| participant_count(group, current_user_id));
        let room = picker_room(participants_already_in, picked.len());
        let is_creating_group = self.group_id.is_none() && picked.len() >= 2;
        Choices {
            friends,
            candidates,
            picked,
            shown,
            room,
            is_creating_group,
        }
    }

    /// The dialog's action says what it will do ("Message Bruno", "Create group", "Add to
    /// group"), enabled once someone is picked; "Add friend" while there are no friends; none while
    /// every friend is already in the group.
    fn sync_dialog(&self, cx: &mut Context<Self>) {
        let Some(dialog) = self.dialog.clone() else {
            return;
        };
        let words = strings(cx).groups();
        let choices = self.choices(cx);
        let labels: Option<(String, &str)> = if choices.friends.is_empty() {
            Some((words.add_friend().to_owned(), words.add_friend()))
        } else if choices.candidates.is_empty() {
            None
        } else if self.group_id.is_some() {
            Some((words.add_to_group().to_owned(), words.adding()))
        } else if choices.is_creating_group {
            Some((words.create_group().to_owned(), words.creating()))
        } else {
            let label = match choices.picked.as_slice() {
                [only] => words.message_to(display_name(only)),
                _ => words.message().to_owned(),
            };
            Some((label, strings(cx).members().opening()))
        };
        let submit_icon = if choices.friends.is_empty() || self.group_id.is_some() {
            IconName::UserPlus
        } else {
            IconName::ChatCircle
        };
        let is_enabled = choices.friends.is_empty() || !choices.picked.is_empty();
        let is_busy = self.is_busy;
        dialog.update(cx, |dialog, cx| {
            dialog.set_submit_labels(
                labels.map(|(label, busy)| (SharedString::from(label), SharedString::from(busy))),
                cx,
            );
            dialog.set_submit_icon(Some(submit_icon), cx);
            dialog.set_submit_enabled(is_enabled, cx);
            dialog.set_busy(is_busy, cx);
        });
    }

    #[allow(clippy::trivially_copy_pass_by_ref)] // GPUI hands events by reference.
    fn follow_dialog(
        &mut self,
        _: &Entity<ModalDialog>,
        event: &ModalDialogEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match *event {
            ModalDialogEvent::Closed => cx.emit(PeoplePickerEvent::Closed),
            ModalDialogEvent::Submitted => self.submit(cx),
        }
    }

    fn toggle_pick(&mut self, user_id: Snowflake, cx: &mut Context<Self>) {
        if let Some(position) = self.picked_ids.iter().position(|id| *id == user_id) {
            self.picked_ids.remove(position);
            play_interface_sound(InterfaceSound::SwitchOff, cx);
        } else if self.choices(cx).room > 0 {
            self.picked_ids.push(user_id);
            play_interface_sound(InterfaceSound::SwitchOn, cx);
        }
        self.sync_dialog(cx);
        cx.notify();
    }

    /// Enter after a search picks the first friend it found and clears it, so names can be typed
    /// one after the other; with nothing typed, Enter does the dialog's action.
    fn pick_from_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let query = self.search.read(cx).value().trim().to_owned();
        if query.is_empty() {
            self.submit(cx);
            return;
        }
        let choices = self.choices(cx);
        let first = choices
            .shown
            .iter()
            .find(|person| !self.picked_ids.contains(&person.id));
        if let Some(first) = first.filter(|_| choices.room > 0) {
            self.picked_ids.push(first.id);
            play_interface_sound(InterfaceSound::SwitchOn, cx);
            self.search
                .update(cx, |search, cx| search.set_value("", window, cx));
            self.sync_dialog(cx);
            cx.notify();
        }
    }

    /// Backspace in an empty search takes back the last friend picked, as in Discord's field.
    fn on_search_key_down(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        if event.keystroke.key != "backspace" || event.keystroke.modifiers.modified() {
            return;
        }
        if !self.search.read(cx).value().is_empty() {
            return;
        }
        let last = self.choices(cx).picked.last().map(|person| person.id);
        if let Some(last) = last {
            cx.stop_propagation();
            self.picked_ids.retain(|id| *id != last);
            play_interface_sound(InterfaceSound::SwitchOff, cx);
            self.sync_dialog(cx);
            cx.notify();
        }
    }

    fn set_error(&self, message: Option<String>, cx: &mut Context<Self>) {
        if let Some(dialog) = self.dialog.clone() {
            dialog.update(cx, |dialog, cx| {
                dialog.set_error(message.map(SharedString::from), cx);
            });
        }
    }

    fn set_busy(&mut self, is_busy: bool, cx: &mut Context<Self>) {
        self.is_busy = is_busy;
        self.sync_dialog(cx);
    }

    fn submit(&mut self, cx: &mut Context<Self>) {
        let choices = self.choices(cx);
        if choices.friends.is_empty() {
            cx.emit(PeoplePickerEvent::AddFriend);
            return;
        }
        if choices.picked.is_empty() || self.is_busy {
            return;
        }
        self.set_error(None, cx);
        self.set_busy(true, cx);
        let picker = cx.entity().downgrade();
        let words = strings(cx).groups();
        let picked_ids: Vec<Snowflake> = choices.picked.iter().map(|person| person.id).collect();
        match (self.group_id, picked_ids.as_slice()) {
            (Some(group_id), _) => self.add_next(group_id, choices.picked, Vec::new(), cx),
            (None, [only]) => {
                let failure = strings(cx).members().open_conversation_failed().to_owned();
                let only = *only;
                self.session.update(cx, |session, cx| {
                    session.open_direct_message(only, failure, cx, move |answer, cx| {
                        let _ = picker.update(cx, |picker, cx| match answer {
                            Ok(conversation_id) => picker.finish(conversation_id, cx),
                            Err(message) => {
                                picker.set_busy(false, cx);
                                picker.set_error(Some(message), cx);
                            }
                        });
                    });
                });
            }
            (None, _) => {
                let name = self.group_name.read(cx).value().to_string();
                self.session.update(cx, |session, cx| {
                    session.create_group_conversation(picked_ids, &name, cx, move |answer, cx| {
                        let _ = picker.update(cx, |picker, cx| match answer {
                            Ok(group_id) => picker.finish(group_id, cx),
                            Err(error) => {
                                let reason = matches!(
                                    error,
                                    ClientError::Api {
                                        code: ApiErrorCode::NotFound,
                                        ..
                                    }
                                )
                                .then(|| words.cannot_join());
                                picker.set_busy(false, cx);
                                picker.set_error(
                                    Some(refusal(&error, words.create_failed(), reason, cx)),
                                    cx,
                                );
                            }
                        });
                    });
                });
            }
        }
    }

    /// One request per person, in the order picked; on a refusal the rest stay picked and who
    /// joined is said in the dialog's own alert.
    fn add_next(
        &mut self,
        group_id: Snowflake,
        mut remaining: Vec<PublicUser>,
        added: Vec<String>,
        cx: &mut Context<Self>,
    ) {
        if remaining.is_empty() {
            self.finish(group_id, cx);
            return;
        }
        let person = remaining.remove(0);
        let picker = cx.entity().downgrade();
        self.session.update(cx, |session, cx| {
            session.add_group_participant(group_id, person.id, cx, move |answer, cx| {
                let _ = picker.update(cx, |picker, cx| {
                    let mut added = added;
                    match answer {
                        Ok(()) => {
                            picker.picked_ids.retain(|id| *id != person.id);
                            added.push(display_name(&person).to_owned());
                            // The answer comes while the session is being updated: the next
                            // request waits until that update is over.
                            let picker = cx.entity().downgrade();
                            cx.defer(move |cx| {
                                let _ = picker.update(cx, |picker, cx| {
                                    picker.add_next(group_id, remaining, added, cx);
                                });
                            });
                        }
                        Err(error) => {
                            let words = strings(cx).groups();
                            let reason = match &error {
                                ClientError::Api {
                                    code: ApiErrorCode::NotFound,
                                    ..
                                } => Some(words.add_not_found()),
                                ClientError::Api {
                                    code: ApiErrorCode::LimitReached,
                                    ..
                                } => Some(words.add_full()),
                                _ => None,
                            };
                            let refusal = refusal(
                                &error,
                                &words.add_failed(display_name(&person)),
                                reason,
                                cx,
                            );
                            let names: Vec<&str> = added.iter().map(String::as_str).collect();
                            let message = if added.is_empty() {
                                refusal
                            } else {
                                format!("{} {refusal}", words.added(&names))
                            };
                            picker.set_busy(false, cx);
                            picker.set_error(Some(message), cx);
                        }
                    }
                });
            });
        });
    }

    /// Done: the dialog closes and the host shows the conversation.
    fn finish(&mut self, conversation_id: Snowflake, cx: &mut Context<Self>) {
        self.is_busy = false;
        if let Some(dialog) = self.dialog.take() {
            dialog.update(cx, |dialog, cx| dialog.set_busy(false, cx));
        }
        cx.emit(PeoplePickerEvent::OpenConversation(conversation_id));
        cx.emit(PeoplePickerEvent::Closed);
    }

    /// A picked friend as an apricot chip on its lip, in the search field; pressing it takes the
    /// friend back.
    fn render_chip(
        &self,
        person: &PublicUser,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let tokens = theme(cx);
        let words = strings(cx).groups();
        let id = ElementId::from(("picked-chip", person.id.raw()));
        let focus = remembered_focus_handle(&id, window, cx);
        let is_ring_shown = is_focus_visible(&focus, window);
        let is_pointed_at = is_picture_row_pointed_at(&id, cx);
        let user_id = person.id;
        let entity = cx.entity();
        let search = self.search.clone();
        let radius = COMPONENT_PEOPLE_PICKER_CHIP_HEIGHT / 2.0;
        let picture = person.avatar.map(|image| {
            profile_picture(
                image,
                COMPONENT_PEOPLE_PICKER_CHIP_AVATAR_SIZE,
                is_pointed_at || focus.is_focused(window),
                window,
                cx,
            )
        });
        track_picture_row_pointer(
            with_type(div(), TYPE_USER_PANEL_NAME).id(id.clone()),
            id,
            window,
        )
        .role(Role::Button)
        .aria_label(words.unpick(display_name(person)))
        .track_focus(&focus)
        .relative()
        .flex()
        .items_center()
        .gap(length(COMPONENT_PEOPLE_PICKER_CHIP_CONTENT_GAP))
        .max_w_full()
        .min_h(length(COMPONENT_PEOPLE_PICKER_CHIP_HEIGHT))
        .pl(length(COMPONENT_PEOPLE_PICKER_CHIP_PADDING_START))
        .pr(length(COMPONENT_PEOPLE_PICKER_CHIP_PADDING_END))
        .rounded(length(radius))
        .bg(color(if is_pointed_at {
            tokens.component_people_picker_chip_background_hover
        } else {
            tokens.component_people_picker_chip_background
        }))
        .shadow(lip(
            color(tokens.component_people_picker_chip_lip),
            COMPONENT_PEOPLE_PICKER_CHIP_LIP_HEIGHT,
        ))
        .text_color(color(tokens.component_people_picker_chip_text))
        .cursor_pointer()
        .on_click(move |_, window, cx| {
            entity.update(cx, |picker, cx| picker.toggle_pick(user_id, cx));
            // The chip pressed is gone: the field keeps the keyboard in the picker.
            search.update(cx, |search, cx| search.focus(window, cx));
        })
        .child(Avatar::new(
            AvatarPerson::from_user(person, picture),
            COMPONENT_PEOPLE_PICKER_CHIP_AVATAR_SIZE,
        ))
        .child(div().min_w_0().child(display_name(person).to_owned()))
        .when(is_ring_shown, |chip| chip.child(focus_ring(radius, cx)))
        .into_any_element()
    }

    /// A friend as a pill on its lip, with their status; filled apricot with a checked round once
    /// picked (owner: several can be picked).
    #[allow(clippy::too_many_lines)] // One element tree, in the order it is drawn.
    fn render_row(
        &self,
        person: &PublicUser,
        room: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let tokens = theme(cx);
        let catalogue = strings(cx);
        let is_checked = self.picked_ids.contains(&person.id);
        let is_full = room == 0 && !is_checked;
        let id = ElementId::from(("picker-row", person.id.raw()));
        let focus = remembered_focus_handle(&id, window, cx);
        let hover = remembered_hover(&id, window, cx);
        let is_hovered = *hover.read(cx) && !is_full;
        let is_ring_shown = is_focus_visible(&focus, window);
        let user_id = person.id;
        let entity = cx.entity();
        let name = display_name(person).to_owned();
        let presence = self.session.read(cx).state().presence_of(person.id);
        let status = presence_name(catalogue, presence);
        let radius = COMPONENT_PEOPLE_PICKER_ROW_MIN_HEIGHT / 2.0;
        // The status shape's cut-out ring takes the row's fill, under the pointer too.
        let fill = color(match (is_checked, is_hovered) {
            (true, true) => tokens.component_people_picker_row_background_selected_hover,
            (true, false) => tokens.component_people_picker_row_background_selected,
            (false, true) => tokens.component_people_picker_row_fill_hover,
            (false, false) => tokens.component_people_picker_row_background,
        });
        let picture = person.avatar.map(|image| {
            profile_picture(
                image,
                COMPONENT_PEOPLE_PICKER_FRIEND_AVATAR_SIZE,
                is_hovered || focus.is_focused(window),
                window,
                cx,
            )
        });
        let check = div()
            .flex_none()
            .size(length(COMPONENT_PEOPLE_PICKER_CHECK_SIZE))
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .map(|check| {
                if is_checked {
                    check
                        .bg(color(
                            tokens.component_people_picker_check_background_selected,
                        ))
                        .child(icon(
                            IconName::Check,
                            COMPONENT_PEOPLE_PICKER_CHECK_ICON_SIZE,
                            color(tokens.component_people_picker_check_icon),
                        ))
                } else {
                    check
                        .bg(color(tokens.component_people_picker_check_background))
                        .shadow(sunken(
                            color(tokens.component_people_picker_check_inset),
                            COMPONENT_PEOPLE_PICKER_CHECK_INSET_HEIGHT,
                        ))
                }
            });
        div()
            .id(id)
            .role(Role::CheckBox)
            .aria_label(format!("{name}, {status}"))
            .aria_toggled(if is_checked {
                Toggled::True
            } else {
                Toggled::False
            })
            .track_focus(&focus)
            .relative()
            .flex_none()
            .min_h(length(COMPONENT_PEOPLE_PICKER_ROW_MIN_HEIGHT))
            .pl(length(COMPONENT_PEOPLE_PICKER_ROW_PADDING_START))
            .pr(length(COMPONENT_PEOPLE_PICKER_ROW_PADDING_END))
            .flex()
            .items_center()
            .gap(length(COMPONENT_PEOPLE_PICKER_ROW_CONTENT_GAP))
            .rounded(length(radius))
            .bg(fill)
            .shadow(lip(
                color(if is_checked {
                    tokens.component_people_picker_row_lip_selected
                } else {
                    tokens.component_people_picker_row_lip
                }),
                COMPONENT_PEOPLE_PICKER_ROW_LIP_HEIGHT,
            ))
            .when(is_full, |row| {
                row.opacity(COMPONENT_BUTTON_DISABLED_OPACITY)
            })
            .when(!is_full, gpui::Styled::cursor_pointer)
            .on_hover(move |is_hovered, _, cx| {
                hover.update(cx, |remembered, cx| {
                    *remembered = *is_hovered;
                    cx.notify();
                });
            })
            .on_click(move |_, _, cx| {
                if !is_full {
                    entity.update(cx, |picker, cx| picker.toggle_pick(user_id, cx));
                }
            })
            .child(
                Avatar::new(
                    AvatarPerson::from_user(person, picture),
                    COMPONENT_PEOPLE_PICKER_FRIEND_AVATAR_SIZE,
                )
                .presence(shown_presence(presence), fill)
                .status_size(COMPONENT_PEOPLE_PICKER_STATUS_SIZE),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        with_type(div(), TYPE_HEADING_MD)
                            .text_color(color(if is_checked {
                                tokens.component_people_picker_name_text_selected
                            } else {
                                tokens.component_people_picker_name_text
                            }))
                            .child(name),
                    )
                    .child(
                        with_type(div(), TYPE_BODY_SM)
                            .text_color(color(if is_checked {
                                tokens.component_people_picker_status_text_selected
                            } else {
                                tokens.component_people_picker_status_text
                            }))
                            .child(status),
                    ),
            )
            .child(check)
            .when(is_ring_shown, |row| row.child(inset_focus_ring(radius, cx)))
            .into_any_element()
    }

    #[allow(clippy::too_many_lines)] // One element tree, in the order it is drawn.
    fn render_choices(
        &self,
        choices: &Choices,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let tokens = theme(cx);
        let words = strings(cx).groups();
        let is_search_focused = self.search.read(cx).focus_handle(cx).is_focused(window);
        let chips: Vec<AnyElement> = choices
            .picked
            .iter()
            .map(|person| self.render_chip(person, window, cx))
            .collect();
        let pickable = i64::try_from(choices.picked.len() + choices.room).unwrap_or(i64::MAX);
        let counter_words = if self.group_id.is_some() {
            words.picked_out_of_room(pickable)
        } else {
            words.picked_out_of(pickable)
        };
        let picked_count = choices.picked.len().to_string();
        let counter_sentence = format!("{picked_count} {counter_words}");
        let rows: Vec<AnyElement> = if choices.shown.is_empty() {
            vec![
                with_type(div(), TYPE_BODY)
                    .text_color(color(tokens.color_text_muted))
                    .child(words.no_match(self.search.read(cx).value().trim()))
                    .into_any_element(),
            ]
        } else {
            choices
                .shown
                .iter()
                .map(|person| self.render_row(person, choices.room, window, cx))
                .collect()
        };
        let search_radius = COMPONENT_PEOPLE_PICKER_SEARCH_HEIGHT / 2.0;
        let ring_width = COMPONENT_PEOPLE_PICKER_FOCUS_RING_WIDTH;
        div()
            .debug_selector(|| "people-picker".to_owned())
            .flex()
            .flex_col()
            .child(
                // The friends picked sit in the field as chips, before the typing.
                div()
                    .id("picker-search")
                    .relative()
                    .min_h(length(COMPONENT_PEOPLE_PICKER_SEARCH_HEIGHT))
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(length(COMPONENT_PEOPLE_PICKER_CHIP_GAP))
                    .pl(length(COMPONENT_PEOPLE_PICKER_SEARCH_PADDING_START))
                    .pr(length(COMPONENT_PEOPLE_PICKER_SEARCH_PADDING_END))
                    .py(length(
                        (COMPONENT_PEOPLE_PICKER_SEARCH_HEIGHT
                            - COMPONENT_PEOPLE_PICKER_CHIP_HEIGHT)
                            / 2.0,
                    ))
                    .rounded(length(search_radius))
                    .bg(color(tokens.component_people_picker_search_background))
                    .shadow(sunken(
                        color(tokens.component_people_picker_search_inset),
                        COMPONENT_PEOPLE_PICKER_SEARCH_INSET_HEIGHT,
                    ))
                    .capture_key_down(cx.listener(Self::on_search_key_down))
                    .children(chips)
                    .child(
                        with_type(div(), TYPE_BODY_LG)
                            .flex_1()
                            .min_w(length(COMPONENT_PEOPLE_PICKER_SEARCH_MIN_WIDTH))
                            .h(length(COMPONENT_PEOPLE_PICKER_CHIP_HEIGHT))
                            .text_color(color(tokens.component_people_picker_search_text))
                            // On the input itself: gpui-component sets its own 14 px otherwise.
                            .child(with_type(
                                Input::new(&self.search).appearance(false).aria_label(
                                    SharedString::from(format!(
                                        "{}, {counter_sentence}",
                                        words.search()
                                    )),
                                ),
                                TYPE_BODY_LG,
                            )),
                    )
                    // The focus ring goes all the way round, bottom included.
                    .when(is_search_focused, |field| {
                        field.child(
                            div()
                                .absolute()
                                .top(-length(ring_width))
                                .left(-length(ring_width))
                                .right(-length(ring_width))
                                .bottom(-length(ring_width))
                                .rounded(length(search_radius + ring_width))
                                .border(length(ring_width))
                                .border_color(color(tokens.component_people_picker_focus_ring)),
                        )
                    }),
            )
            .child(
                div()
                    .id("picker-list")
                    .role(Role::Group)
                    .aria_label(words.search())
                    .mt(length(COMPONENT_PEOPLE_PICKER_LIST_MARGIN_TOP))
                    .max_h(length(COMPONENT_PEOPLE_PICKER_LIST_MAX_HEIGHT))
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap(length(COMPONENT_PEOPLE_PICKER_LIST_GAP))
                    .pb(length(COMPONENT_PEOPLE_PICKER_ROW_LIP_HEIGHT))
                    .children(rows),
            )
            .child(
                with_type(div(), TYPE_BODY)
                    .id("picker-room")
                    .live_polite(SharedString::from(counter_sentence))
                    .mt(length(SPACE_XS))
                    .px(length(COMPONENT_PEOPLE_PICKER_COUNTER_PADDING_INLINE))
                    .flex()
                    .flex_wrap()
                    .gap(length(SPACE_2XS))
                    .text_color(color(tokens.component_people_picker_counter_text))
                    .child(
                        div()
                            .font_weight(gpui::FontWeight::BOLD)
                            .text_color(color(tokens.component_people_picker_counter_number))
                            .child(picked_count),
                    )
                    .child(counter_words),
            )
            .when(choices.is_creating_group, |body| {
                body.child(
                    div().mt(length(SPACE_XS)).child(
                        TextField::new("picker-group-name", words.group_name(), &self.group_name)
                            .helper(words.group_name_helper()),
                    ),
                )
            })
            .into_any_element()
    }
}

/// "Couldn't create the group: …", with the picker's own reason for a refusal it knows.
fn refusal(error: &ClientError, summary: &str, reason: Option<&str>, cx: &App) -> String {
    let pending = crate::strings_pending_i18n::strings(cx);
    match reason {
        Some(reason) => (pending.error_with_reason)(summary, reason),
        None => describe_error(error, summary, pending),
    }
}

/// The solid lip under a pill, `height` below it.
fn lip(colour: Hsla, height: f32) -> Vec<BoxShadow> {
    vec![BoxShadow {
        color: colour,
        offset: point(px(0.0), px(height)),
        blur_radius: px(0.0),
        spread_radius: px(0.0),
        inset: false,
    }]
}

/// The shadow under a sunken field's top edge, `height` deep.
fn sunken(colour: Hsla, height: f32) -> Vec<BoxShadow> {
    vec![BoxShadow {
        color: colour,
        offset: point(px(0.0), px(height)),
        blur_radius: px(0.0),
        spread_radius: px(0.0),
        inset: true,
    }]
}

impl Render for PeoplePicker {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tokens = theme(cx);
        let words = strings(cx).groups();
        let choices = self.choices(cx);
        if choices.friends.is_empty() {
            // Nobody to pick yet: Melli, and "Add friend" as the dialog's action.
            return div()
                .debug_selector(|| "people-picker-empty".to_owned())
                .flex()
                .items_center()
                .gap(length(COMPONENT_PEOPLE_PICKER_EMPTY_GAP))
                .p(length(COMPONENT_PEOPLE_PICKER_EMPTY_PADDING))
                .rounded(length(COMPONENT_PEOPLE_PICKER_EMPTY_RADIUS))
                .bg(color(tokens.component_people_picker_empty_background))
                .shadow(lip(
                    color(tokens.component_people_picker_empty_lip),
                    COMPONENT_PEOPLE_PICKER_EMPTY_LIP_HEIGHT,
                ))
                .child(Melli::new(
                    "picker-melli",
                    MelliState::Idle,
                    COMPONENT_PEOPLE_PICKER_EMPTY_MELLI_SIZE,
                ))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(length(SPACE_2XS))
                        .child(
                            with_type(div(), TYPE_HEADING_MD)
                                .text_color(color(tokens.component_people_picker_empty_title))
                                .child(words.no_friends_title()),
                        )
                        .child(
                            with_type(div(), TYPE_BODY)
                                .text_color(color(tokens.component_people_picker_empty_text))
                                .child(words.no_friends()),
                        ),
                )
                .into_any_element();
        }
        if choices.candidates.is_empty() {
            return with_type(div(), TYPE_BODY_LG)
                .text_color(color(tokens.color_text_secondary))
                .child(words.everyone_is_in())
                .into_any_element();
        }
        // The group's name field shows the names it would have without one.
        if choices.is_creating_group {
            let picked_names: Vec<&str> = choices.picked.iter().map(display_name).collect();
            let placeholder = words.participant_names(&picked_names);
            if placeholder != self.group_name_placeholder {
                self.group_name_placeholder.clone_from(&placeholder);
                self.group_name.update(cx, |input, cx| {
                    input.set_placeholder(placeholder, window, cx);
                });
            }
        }
        self.render_choices(&choices, window, cx)
    }
}

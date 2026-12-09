//! Archiving and deleting conversations (ADR-0070, `conversation-actions.ts`): the row's pebble
//! archives or brings back, Shift+click deletes for everyone without asking (or leaves a group
//! someone else owns), and the menus' items do the same, deletion after the danger dialog.

use gpui::{App, Context, Window};
use mellow_client_core::ClientError;
use mellow_client_core::shared_logic::group_conversations::{
    ConversationRemoval, PebbleClick, conversation_removal,
};
use mellow_client_core::shared_logic::notification_settings::{
    PlaceNotificationSettings, with_place_settings,
};
use mellow_protocol::Snowflake;

use super::{GroupQuestion, Home, HomeEvent, conversation_display_name};
use crate::i18n::strings;
use crate::preferences::change_preferences;

impl Home {
    /// The row's pebble (`pebble_click`): archive or bring back, or remove: delete for everyone
    /// or leave a group someone else owns, as the instance decides. `HomeEvent::PebbleDone` once
    /// it worked, so the shell moves focus off the row that went.
    pub fn press_conversation_pebble(
        &mut self,
        conversation_id: Snowflake,
        click: PebbleClick,
        cx: &mut Context<Self>,
    ) {
        let Some((is_archived, removal)) = self.conversation_facts(conversation_id, cx) else {
            return;
        };
        match (click, removal) {
            (PebbleClick::Ignore, _) => {}
            (PebbleClick::ToggleArchive, _) => {
                self.set_conversation_archived(conversation_id, !is_archived, true, cx);
            }
            (PebbleClick::Remove, ConversationRemoval::DeleteForEveryone) => {
                self.delete_conversation_now(conversation_id, cx);
            }
            (PebbleClick::Remove, ConversationRemoval::LeaveGroup) => {
                self.leave_group_now(conversation_id, cx);
            }
        }
    }

    /// "Delete conversation" in a menu: asks first, in the danger dialog.
    pub fn ask_to_delete_conversation(
        &mut self,
        conversation_id: Snowflake,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.ask(conversation_id, GroupQuestion::Delete, window, cx);
    }

    /// "Archive" or "Unarchive": the instance first, then the list.
    pub(super) fn set_conversation_archived(
        &mut self,
        conversation_id: Snowflake,
        is_archived: bool,
        is_from_pebble: bool,
        cx: &mut Context<Self>,
    ) {
        let name = self.conversation_name(conversation_id, cx);
        let words = strings(cx).conversations();
        let (done, failure) = if is_archived {
            (words.archived_done(&name), words.archive_failed())
        } else {
            (words.unarchived_done(&name), words.unarchive_failed())
        };
        let home = cx.entity().downgrade();
        self.session.update(cx, |session, cx| {
            session.set_conversation_archived(
                conversation_id,
                is_archived,
                cx,
                move |answer, cx| {
                    let _ = home.update(cx, |home, cx| {
                        if answer.is_ok() && is_from_pebble {
                            cx.emit(HomeEvent::PebbleDone(conversation_id));
                        }
                        home.finish_change(answer.map(|()| done), failure, cx);
                    });
                },
            );
        });
    }

    fn delete_conversation_now(&mut self, conversation_id: Snowflake, cx: &mut Context<Self>) {
        let words = strings(cx).conversations();
        let done = words.deleted(&self.conversation_name(conversation_id, cx));
        let failure = words.delete_failed();
        let home = cx.entity().downgrade();
        self.session.update(cx, |session, cx| {
            session.delete_conversation(conversation_id, cx, move |answer, cx| {
                let _ = home.update(cx, |home, cx| {
                    home.after_conversation_gone(conversation_id, true, &answer, cx);
                    if answer.is_ok() {
                        cx.emit(HomeEvent::PebbleDone(conversation_id));
                    }
                    home.finish_change(answer.map(|()| done), failure, cx);
                });
            });
        });
    }

    fn leave_group_now(&mut self, conversation_id: Snowflake, cx: &mut Context<Self>) {
        let words = strings(cx).groups();
        let done = words.left(&self.conversation_name(conversation_id, cx));
        let failure = words.leave_failed();
        let home = cx.entity().downgrade();
        self.session.update(cx, |session, cx| {
            session.leave_group_conversation(conversation_id, cx, move |answer, cx| {
                let _ = home.update(cx, |home, cx| {
                    home.after_conversation_gone(conversation_id, false, &answer, cx);
                    if answer.is_ok() {
                        cx.emit(HomeEvent::PebbleDone(conversation_id));
                    }
                    home.finish_change(answer.map(|()| done), failure, cx);
                });
            });
        });
    }

    /// Once it went: the shell leaves it if it was open, and a deleted one's notification
    /// choices go too.
    pub(super) fn after_conversation_gone(
        &mut self,
        conversation_id: Snowflake,
        is_deleted: bool,
        answer: &Result<(), ClientError>,
        cx: &mut Context<Self>,
    ) {
        if answer.is_err() {
            return;
        }
        if is_deleted {
            forget_notification_settings(self.current_user_id(cx), conversation_id, cx);
        }
        cx.emit(HomeEvent::ConversationGone(conversation_id));
    }

    /// Whether it is archived, and what deleting it does; `None` once it is gone.
    fn conversation_facts(
        &self,
        conversation_id: Snowflake,
        cx: &App,
    ) -> Option<(bool, ConversationRemoval)> {
        let state = self.session.read(cx).state();
        let current_user_id = state.current_user().map(|user| user.id);
        state
            .direct_message_channel(conversation_id)
            .map(|conversation| {
                (
                    conversation.is_archived,
                    conversation_removal(conversation, current_user_id),
                )
            })
    }

    pub(super) fn conversation_name(&self, conversation_id: Snowflake, cx: &App) -> String {
        let state = self.session.read(cx).state();
        let current_user_id = state.current_user().map(|user| user.id);
        state
            .direct_message_channel(conversation_id)
            .map(|conversation| {
                conversation_display_name(conversation, current_user_id, strings(cx))
            })
            .unwrap_or_default()
    }
}

/// A conversation the reader deleted: its notification choices go too. One someone else deleted
/// keeps its entry, bounded like every other place's.
fn forget_notification_settings(
    user_id: Option<Snowflake>,
    conversation_id: Snowflake,
    cx: &mut App,
) {
    let Some(user_id) = user_id else {
        return;
    };
    change_preferences(cx, move |preferences| {
        let settings = preferences.notification_settings_of(user_id);
        if settings.places.contains_key(&conversation_id) {
            preferences.set_notification_settings(
                user_id,
                with_place_settings(
                    &settings,
                    conversation_id,
                    PlaceNotificationSettings::default(),
                ),
            );
        }
    });
}

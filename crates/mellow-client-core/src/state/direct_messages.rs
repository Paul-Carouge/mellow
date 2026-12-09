//! Direct-message conversations and groups (ADR-0026).

use mellow_protocol::{DirectMessageChannel, Snowflake};

use super::{ClientState, StateChange};

/// Most recent activity first, as in Discord's conversation list.
pub(super) fn sort_by_last_activity(channels: &mut [DirectMessageChannel]) {
    channels
        .sort_by_key(|channel| std::cmp::Reverse(channel.last_message_id.unwrap_or(channel.id)));
}

impl ClientState {
    /// `DIRECT_MESSAGE_CHANNEL_CREATE` and `_UPDATE` (a group renamed, new participants, a new
    /// owner), and the REST answer of opening a conversation. A conversation already known keeps
    /// its newer last message.
    pub fn upsert_direct_message_channel(
        &mut self,
        mut channel: DirectMessageChannel,
    ) -> StateChange {
        match self
            .direct_message_channels
            .iter_mut()
            .find(|existing| existing.id == channel.id)
        {
            Some(existing) => {
                channel.last_message_id = existing.last_message_id.max(channel.last_message_id);
                *existing = channel;
            }
            None => self.direct_message_channels.push(channel),
        }
        sort_by_last_activity(&mut self.direct_message_channels);
        StateChange::DirectMessages
    }

    /// The instance's answer about a group (renamed, someone added), unless the group left
    /// meanwhile (a delete event came first).
    pub fn apply_group_answer(&mut self, group: DirectMessageChannel) -> StateChange {
        if self.direct_message_channel(group.id).is_none() {
            return StateChange::Nothing;
        }
        self.upsert_direct_message_channel(group)
    }

    /// The owner removed someone: at once, not on the gateway's update, so a UI can move focus
    /// to the next row when this one goes.
    pub fn remove_group_participant(
        &mut self,
        channel_id: Snowflake,
        user_id: Snowflake,
    ) -> StateChange {
        let Some(group) = self
            .direct_message_channels
            .iter_mut()
            .find(|channel| channel.id == channel_id)
        else {
            return StateChange::Nothing;
        };
        group.recipients.retain(|recipient| recipient.id != user_id);
        StateChange::DirectMessages
    }

    /// The instance agreed to archive the conversation for the user, or to bring it back
    /// (ADR-0070); their other devices hear of it through `DIRECT_MESSAGE_CHANNEL_UPDATE`.
    /// `seen_last_message_id` is its last message when the change was asked: a message since
    /// unarchived it on the instance too, so the answer is stale and changes nothing.
    pub fn set_conversation_archived(
        &mut self,
        channel_id: Snowflake,
        is_archived: bool,
        seen_last_message_id: Option<Snowflake>,
    ) -> StateChange {
        match self
            .direct_message_channels
            .iter_mut()
            .find(|channel| channel.id == channel_id)
        {
            Some(channel)
                if channel.is_archived != is_archived
                    && channel.last_message_id == seen_last_message_id =>
            {
                channel.is_archived = is_archived;
                StateChange::DirectMessages
            }
            _ => StateChange::Nothing,
        }
    }

    /// `DIRECT_MESSAGE_CHANNEL_DELETE`, or the answer to leaving or deleting it: a conversation
    /// the user can no longer read goes, with everything kept about it. `is_deleted_for_everyone`:
    /// someone deleted it (ADR-0070), rather than the user leaving or being removed. It stays
    /// readable through `removed_conversation` until the next removal, so a UI can name it.
    pub fn remove_direct_message_channel(
        &mut self,
        channel_id: Snowflake,
        is_deleted_for_everyone: bool,
    ) -> StateChange {
        let Some(index) = self
            .direct_message_channels
            .iter()
            .position(|channel| channel.id == channel_id)
        else {
            return StateChange::Nothing;
        };
        self.removed_conversation = Some(self.direct_message_channels.remove(index));
        self.forget_channel(channel_id);
        StateChange::ConversationRemoved {
            channel_id,
            is_deleted_for_everyone,
        }
    }

    /// The conversation removed last, if it is `channel_id`: its name, to read out that it went.
    #[must_use]
    pub fn removed_conversation(&self, channel_id: Snowflake) -> Option<&DirectMessageChannel> {
        self.removed_conversation
            .as_ref()
            .filter(|conversation| conversation.id == channel_id)
    }

    pub(super) fn note_direct_message_activity(
        &mut self,
        channel_id: Snowflake,
        message_id: Snowflake,
    ) {
        if let Some(channel) = self
            .direct_message_channels
            .iter_mut()
            .find(|channel| channel.id == channel_id)
        {
            channel.last_message_id = channel.last_message_id.max(Some(message_id));
            // A new message brings an archived conversation back, as the instance does (ADR-0070).
            channel.is_archived = false;
            sort_by_last_activity(&mut self.direct_message_channels);
        }
    }
}

#[cfg(test)]
mod tests {
    use mellow_protocol::GatewayEvent;

    use super::super::tests::{ME, NOW, OTHER, message, ready_state, user};
    use super::*;

    const GROUP: Snowflake = Snowflake::from_raw(300);
    const THIRD: Snowflake = Snowflake::from_raw(3);

    fn group(name: &str) -> DirectMessageChannel {
        DirectMessageChannel {
            id: GROUP,
            recipients: vec![user(OTHER), user(THIRD)],
            last_message_id: None,
            owner_id: Some(ME),
            name: name.into(),
            is_archived: false,
        }
    }

    #[test]
    fn groups_are_renamed_by_their_update_and_keep_their_last_message() {
        let mut state = ready_state();
        state.upsert_direct_message_channel(group("Band"));
        let mut posted = message(310, OTHER);
        posted.channel_id = GROUP;
        state.apply_event(GatewayEvent::MessageCreate(posted), NOW);
        state.apply_event(
            GatewayEvent::DirectMessageChannelUpdate(group("Choir")),
            NOW,
        );
        let renamed = state.direct_message_channel(GROUP).unwrap();
        assert_eq!(renamed.name, "Choir");
        assert_eq!(renamed.last_message_id, Some(Snowflake::from_raw(310)));
        state.remove_group_participant(GROUP, THIRD);
        assert_eq!(
            state.direct_message_channel(GROUP).unwrap().recipients,
            [user(OTHER)]
        );
    }

    #[test]
    fn a_group_left_or_closed_goes_with_its_messages_and_late_answers_do_not_bring_it_back() {
        let mut state = ready_state();
        state.upsert_direct_message_channel(group("Band"));
        let mut posted = message(310, OTHER);
        posted.channel_id = GROUP;
        state.apply_event(GatewayEvent::MessageCreate(posted), NOW);
        assert_eq!(
            state.apply_event(
                GatewayEvent::DirectMessageChannelDelete {
                    id: GROUP,
                    is_deleted_for_everyone: false,
                },
                NOW
            ),
            StateChange::ConversationRemoved {
                channel_id: GROUP,
                is_deleted_for_everyone: false,
            }
        );
        assert_eq!(state.messages(GROUP), []);
        assert!(!state.has_unread(GROUP));
        assert_eq!(
            state.apply_group_answer(group("Late")),
            StateChange::Nothing
        );
        assert!(state.direct_message_channel(GROUP).is_none());
    }

    #[test]
    fn an_archived_conversation_comes_back_with_a_new_message_and_follows_other_devices() {
        let mut state = ready_state();
        state.upsert_direct_message_channel(group("Band"));
        assert_eq!(
            state.set_conversation_archived(GROUP, true, None),
            StateChange::DirectMessages
        );
        assert_eq!(
            state.set_conversation_archived(GROUP, true, None),
            StateChange::Nothing,
            "already archived"
        );
        let mut posted = message(320, OTHER);
        posted.channel_id = GROUP;
        state.apply_event(GatewayEvent::MessageCreate(posted), NOW);
        assert!(!state.direct_message_channel(GROUP).unwrap().is_archived);
        // Another device archived it.
        state.apply_event(
            GatewayEvent::DirectMessageChannelUpdate(DirectMessageChannel {
                is_archived: true,
                ..group("Band")
            }),
            NOW,
        );
        assert!(state.direct_message_channel(GROUP).unwrap().is_archived);
    }

    #[test]
    fn a_late_archive_answer_does_not_hide_a_conversation_a_new_message_brought_back() {
        let mut state = ready_state();
        state.upsert_direct_message_channel(group("Band"));
        let seen = state.direct_message_channel(GROUP).unwrap().last_message_id;
        let mut posted = message(330, OTHER);
        posted.channel_id = GROUP;
        state.apply_event(GatewayEvent::MessageCreate(posted), NOW);
        assert_eq!(
            state.set_conversation_archived(GROUP, true, seen),
            StateChange::Nothing
        );
        assert!(!state.direct_message_channel(GROUP).unwrap().is_archived);
    }

    #[test]
    fn a_conversation_deleted_for_everyone_says_so_and_keeps_its_name_to_read_out() {
        let mut state = ready_state();
        state.upsert_direct_message_channel(group("Band"));
        assert_eq!(
            state.apply_event(
                GatewayEvent::DirectMessageChannelDelete {
                    id: GROUP,
                    is_deleted_for_everyone: true,
                },
                NOW
            ),
            StateChange::ConversationRemoved {
                channel_id: GROUP,
                is_deleted_for_everyone: true,
            }
        );
        assert_eq!(
            state
                .removed_conversation(GROUP)
                .map(|group| group.name.as_str()),
            Some("Band")
        );
    }
}

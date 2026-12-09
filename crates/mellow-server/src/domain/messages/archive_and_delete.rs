//! Archiving a conversation for oneself, and deleting it for everyone (ADR-0070). The files of a
//! deleted conversation are freed by `Attachments::start_conversation_deletion`, which owns the store.

use mellow_protocol::{GatewayEvent, Snowflake};

use super::direct_messages::conversation_seen_by;
use super::{MessageError, Messages};
use crate::domain::guilds::GuildError;
use crate::domain::permissions::{ConversationRemoval, conversation_removal};
use crate::storage::direct_messages as storage;

impl Messages {
    /// Archives the conversation for the user, or brings it back among their recent ones; their
    /// other devices hear of it. Idempotent. `NotFound` unless they take part in it.
    pub(crate) async fn set_conversation_archived(
        &self,
        user_id: Snowflake,
        channel_id: Snowflake,
        is_archived: bool,
    ) -> Result<(), MessageError> {
        if !storage::set_conversation_archived(&self.database, user_id, channel_id, is_archived)
            .await
            .map_err(GuildError::from)?
        {
            return Err(GuildError::NotFound.into());
        }
        // Committed: a view that cannot be read is caught up at the next `Ready`.
        match conversation_seen_by(&self.database, user_id, channel_id).await {
            Ok(Some(view)) => self
                .guilds
                .publish_to_users(&[user_id], &GatewayEvent::DirectMessageChannelUpdate(view)),
            Ok(None) => {}
            Err(error) => tracing::warn!(%error, "cannot announce an archived conversation"),
        }
        Ok(())
    }

    /// Whether the user may delete the conversation for everyone (`conversation_removal`):
    /// `NotFound` unless they take part in it, `MissingPermissions` for a group they do not own
    /// (they leave it instead). Asked before the deletion starts, so the request answers it.
    pub(crate) async fn check_conversation_deletion(
        &self,
        user_id: Snowflake,
        channel_id: Snowflake,
    ) -> Result<(), MessageError> {
        let conversation = conversation_seen_by(&self.database, user_id, channel_id)
            .await?
            .ok_or(GuildError::NotFound)?;
        if conversation_removal(user_id, conversation.owner_id) == ConversationRemoval::LeaveGroup {
            return Err(GuildError::MissingPermissions.into());
        }
        Ok(())
    }

    /// Deletes the conversation for everyone with everything in it, once
    /// `check_conversation_deletion` agreed, tells each participant and ends its call. Answers
    /// the files no row holds any more, for the caller to delete. Run it from a detached task:
    /// its messages go in batches.
    pub(crate) async fn delete_conversation(
        &self,
        channel_id: Snowflake,
    ) -> Result<Vec<Snowflake>, MessageError> {
        let deleted = storage::delete_conversation(&self.database, channel_id)
            .await
            .map_err(GuildError::from)?
            .ok_or(GuildError::NotFound)?;
        self.guilds.publish_to_users(
            &deleted.participant_ids,
            &GatewayEvent::DirectMessageChannelDelete {
                id: channel_id,
                is_deleted_for_everyone: true,
            },
        );
        // No one may take part any more: the call ends (ADR-0062).
        self.guilds.note_conversation_access_changed(channel_id);
        // Counts only: no id ties the log to the people or their messages.
        tracing::info!(
            deleted_messages = deleted.deleted_message_count,
            files_to_delete = deleted.unheld_file_ids.len(),
            "conversation deleted"
        );
        Ok(deleted.unheld_file_ids)
    }
}

//! Message and read-state use cases. Access goes through the channel's guild permissions
//! (`Guilds::channel_and_member_permissions`, ADR-0007), or for a direct-message conversation
//! through its participants (`permissions::direct_message_permissions`).

mod archive_and_delete;
mod calls;
mod checklists;
mod direct_messages;
mod group_conversations;
mod link_previews;
mod pins;
mod polls;
mod purge;
mod reactions;
mod role_menus;
mod search;

pub(crate) use calls::{CallAccess, CallMembers};
pub(crate) use link_previews::fetch_link_previews_in_background;
#[cfg(test)]
pub(crate) use link_previews::{
    LINK_PREVIEW_ICON_BUDGET, fetch_queued_link_previews, run_queued_link_preview_jobs,
};
pub(crate) use reactions::ReactionRemoval;

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use crate::storage::Database;
use mellow_protocol::{
    AcknowledgeRequest, Attachment, AuditAction, ChannelKind, ChannelUnread, DirectMessageChannel,
    EditMessageRequest, ForwardOrigin, GatewayEvent, MAXIMUM_COUNTED_UNREAD_MENTIONS, Message,
    MessageHistoryQuery, Permissions, PublicUser, ReactionSummary, ReadState, SendMessageRequest,
    Snowflake,
};

use crate::domain::guilds::{ChannelAudience, GuildError, Guilds};
use crate::domain::link_previews::links::links_to_preview;
use crate::domain::mentions::{self, MentionablePerson, RoleMentionReach, RoleWithMentionSetting};
use crate::domain::message_rules::{
    MAXIMUM_ATTACHMENTS_PER_MESSAGE, MessageRuleViolation, history_page_size,
    normalize_line_endings, validate_message_content, validate_nonce,
};
use crate::domain::permissions::direct_message_permissions;
use crate::domain::profile_images::{fill_profile_images, profile_images_of_user};
use crate::domain::snowflake_generator::SnowflakeGenerator;
use crate::events::Recipients;
use crate::storage::attachments::{self as attachment_storage, StoredAttachment};
use crate::storage::checklists::{self as tracker_storage, NewTracker};
use crate::storage::direct_messages as direct_message_storage;
use crate::storage::guild_channels::StoredChannel;
use crate::storage::guild_roles as role_storage;
use crate::storage::messages::{
    self as message_storage, CopiedAttachment, HistoryPage, MessageMentions, MessageStorageError,
    NewForward, NewMessage, StoredMessage,
};
use crate::storage::polls as poll_storage;
use crate::storage::reactions as reaction_storage;

#[derive(Debug, thiserror::Error)]
pub enum MessageError {
    #[error(transparent)]
    InvalidInput(#[from] MessageRuleViolation),
    #[error(transparent)]
    Guild(#[from] GuildError),
    /// Unknown message, or one of another channel.
    #[error("message not found")]
    MessageNotFound,
    /// Every file transfer slot is taken; the client tries again shortly.
    #[error("too many file transfers at once")]
    Busy,
    /// The user already has a search running; answered as rate limited.
    #[error("a search of this user is already running")]
    SearchAlreadyRunning,
    /// The user's uploads already take their whole storage quota.
    #[error("attachment storage quota reached")]
    QuotaReached,
    #[error("internal error")]
    Internal(#[source] Box<dyn std::error::Error + Send + Sync>),
}

impl From<MessageStorageError> for MessageError {
    fn from(error: MessageStorageError) -> Self {
        match error {
            MessageStorageError::AttachmentUnavailable => MessageRuleViolation::Attachments.into(),
            MessageStorageError::ForwardedMessageGone => Self::MessageNotFound,
            MessageStorageError::RoleMenuRoleGone => GuildError::NotFound.into(),
            other => Self::Internal(Box::new(other)),
        }
    }
}

fn attachment_from_stored(attachment: StoredAttachment) -> Attachment {
    Attachment {
        id: attachment.id,
        file_name: attachment.file_name,
        content_type: attachment.content_type,
        size_bytes: attachment.size_bytes,
        width: attachment.dimensions.map(|(width, _)| width),
        height: attachment.dimensions.map(|(_, height)| height),
    }
}

impl From<mellow_protocol::SnowflakeError> for MessageError {
    fn from(error: mellow_protocol::SnowflakeError) -> Self {
        Self::Internal(Box::new(error))
    }
}

fn message_from_stored(
    message: StoredMessage,
    nonce: Option<String>,
    attachments: Vec<StoredAttachment>,
) -> Message {
    Message {
        id: message.id,
        channel_id: message.channel_id,
        author: PublicUser {
            id: message.author_id,
            username: message.author_username,
            display_name: message.author_display_name,
            avatar: None,
            banner: None,
        },
        content: message.content,
        reply_to_id: message.reply_to_id,
        edited_at_unix_milliseconds: message.edited_at_unix_milliseconds,
        nonce,
        attachments: attachments
            .into_iter()
            .map(attachment_from_stored)
            .collect(),
        // Per viewer: filled by `fill_reactions` for REST answers, never in events.
        reactions: Vec::new(),
        pinned: message.is_pinned,
        mention_ids: message.mention_ids,
        mention_role_ids: message.mention_role_ids,
        // Filled by `fill_link_previews` for REST answers; events carry the stored ones too.
        link_previews: Vec::new(),
        forwarded_from: message.forwarded_from,
        poll: None,
        checklist: None,
        progress_bar: None,
        role_menu: None,
        // Filled by `calls::fill_calls`.
        call: None,
    }
}

/// The reactions of these messages as `viewer_id` sees them (`me`), for REST answers only.
async fn fill_reactions(
    database: &Database,
    viewer_id: Snowflake,
    messages: &mut [Message],
) -> Result<(), MessageError> {
    let message_ids: Vec<Snowflake> = messages.iter().map(|message| message.id).collect();
    let mut reactions =
        reaction_storage::reactions_of_messages(database, viewer_id, &message_ids).await?;
    for message in messages {
        message.reactions = reactions
            .remove(&message.id)
            .unwrap_or_default()
            .into_iter()
            .map(|reaction| ReactionSummary {
                emoji: reaction.emoji,
                count: reaction.count,
                me: reaction.includes_viewer,
            })
            .collect();
    }
    Ok(())
}

/// The attachments of one message, for the paths that build a single one.
async fn attachments_of(
    database: &Database,
    message_id: Snowflake,
) -> Result<Vec<StoredAttachment>, MessageError> {
    Ok(
        attachment_storage::attachments_of_messages(database, &[message_id])
            .await?
            .remove(&message_id)
            .unwrap_or_default(),
    )
}

/// A send checked against the channel's permissions, before the lock.
struct SendInput {
    channel: MessageChannel,
    forwarded: Option<ForwardedMessage>,
    content: String,
    has_files: bool,
    /// A poll message's poll (ADR-0043).
    poll: Option<polls::CheckedPoll>,
    /// A checklist or progress bar message's (ADR-0047).
    tracker: Option<NewTracker>,
    audience: MessageAudience,
    mentions: MessageMentions,
}

/// The message `author_id` already sent to this channel with this nonce, as stored now, with the
/// nonce echoed back and the author's reactions.
async fn already_sent_with_nonce(
    database: &Database,
    channel_id: Snowflake,
    author_id: Snowflake,
    nonce: &str,
) -> Result<Option<Message>, MessageError> {
    let Some(already_sent) =
        message_storage::find_message_by_nonce(database, channel_id, author_id, nonce).await?
    else {
        return Ok(None);
    };
    let attachments = attachments_of(database, already_sent.id).await?;
    let mut message = message_from_stored(already_sent, Some(nonce.to_owned()), attachments);
    fill_profile_images(database, [&mut message.author]).await?;
    fill_reactions(database, author_id, std::slice::from_mut(&mut message)).await?;
    fill_extras(
        database,
        Some(author_id),
        std::slice::from_mut(&mut message),
    )
    .await?;
    Ok(Some(message))
}

/// The polls, trackers, calls and link previews of `messages`, each read only when one of them
/// has one: a page without any costs one read instead of six.
async fn fill_extras(
    database: &Database,
    viewer_id: Option<Snowflake>,
    messages: &mut [Message],
) -> Result<(), MessageError> {
    let ids: Vec<Snowflake> = messages.iter().map(|message| message.id).collect();
    let present = message_storage::extras_present_in(database, &ids).await?;
    if present.has_polls {
        polls::fill_polls(database, viewer_id, messages).await?;
    }
    if present.has_trackers {
        checklists::fill_trackers(database, messages).await?;
    }
    if present.has_calls {
        calls::fill_calls(database, messages).await?;
    }
    if present.has_link_previews {
        link_previews::fill_link_previews(database, messages).await?;
    }
    Ok(())
}

/// What a forward copies, read before the send's lock (ADR-0039).
struct ForwardedMessage {
    origin: ForwardOrigin,
    message: StoredMessage,
    attachments: Vec<StoredAttachment>,
}

impl ForwardedMessage {
    /// Gives each copied attachment its new id.
    fn into_new_forward(
        self,
        ids: &SnowflakeGenerator,
        now_unix_milliseconds: u64,
    ) -> Result<NewForward, MessageError> {
        Ok(NewForward {
            origin: self.origin,
            copied_message_id: self.message.id,
            copied_attachments: self
                .attachments
                .iter()
                .map(|original| {
                    Ok(CopiedAttachment {
                        new_id: ids.next_id(now_unix_milliseconds)?,
                        original_id: original.id,
                    })
                })
                .collect::<Result<_, MessageError>>()?,
        })
    }
}

/// Files need the right to attach them when they are sent too, not only when they were uploaded:
/// taking it away stops publishing what is already uploaded, and forwarding files.
fn permissions_to_send(has_files: bool) -> Permissions {
    if has_files {
        Permissions::VIEW_CHANNEL | Permissions::SEND_MESSAGES | Permissions::ATTACH_FILES
    } else {
        Permissions::VIEW_CHANNEL | Permissions::SEND_MESSAGES
    }
}

/// Where a message action happens.
#[derive(Clone)]
enum MessageChannel {
    Guild(StoredChannel),
    Direct {
        id: Snowflake,
        participant_ids: Vec<Snowflake>,
        /// Announced at creation, so its first message needs no `DIRECT_MESSAGE_CHANNEL_CREATE`.
        is_group: bool,
    },
}

impl MessageChannel {
    fn id(&self) -> Snowflake {
        match self {
            Self::Guild(channel) => channel.id,
            Self::Direct { id, .. } => *id,
        }
    }

    fn guild_id(&self) -> Option<Snowflake> {
        match self {
            Self::Guild(channel) => Some(channel.guild_id),
            Self::Direct { .. } => None,
        }
    }
}

/// Who receives a channel's events, decided before the write (ADR-0015).
enum MessageAudience {
    Guild {
        guild_id: Snowflake,
        viewers: ChannelAudience,
    },
    Participants(Vec<Snowflake>),
}

impl MessageAudience {
    /// Whether `user_id`, known to be a member or a participant, receives the channel's events.
    fn includes_member(&self, user_id: Snowflake) -> bool {
        match self {
            Self::Guild {
                viewers: ChannelAudience::EveryMember,
                ..
            } => true,
            Self::Guild {
                viewers: ChannelAudience::Members(viewers),
                ..
            } => viewers.contains(&user_id),
            Self::Participants(participant_ids) => participant_ids.contains(&user_id),
        }
    }

    fn recipients(&self) -> Recipients<'_> {
        match self {
            Self::Guild {
                guild_id,
                viewers: ChannelAudience::EveryMember,
            } => Recipients::Guild(*guild_id),
            Self::Guild {
                guild_id,
                viewers: ChannelAudience::Members(viewers),
            } => Recipients::GuildMembers(*guild_id, viewers),
            Self::Participants(participant_ids) => Recipients::Users(participant_ids),
        }
    }
}

/// The text to store for `request`, after checking its text, attachments and nonce.
fn validated_content_to_send(request: &SendMessageRequest) -> Result<String, MessageError> {
    let content = normalize_line_endings(&request.content);
    let distinct_attachments: HashSet<Snowflake> = request.attachment_ids.iter().copied().collect();
    if request.attachment_ids.len() > MAXIMUM_ATTACHMENTS_PER_MESSAGE
        || distinct_attachments.len() != request.attachment_ids.len()
    {
        return Err(MessageRuleViolation::Attachments.into());
    }
    // A message of files alone may have no text, as on Discord.
    if request.attachment_ids.is_empty() || !content.trim().is_empty() {
        validate_message_content(&content)?;
    }
    if let Some(nonce) = &request.nonce {
        validate_nonce(nonce)?;
    }
    Ok(if content.trim().is_empty() {
        String::new()
    } else {
        content
    })
}

/// Who `content` mentions among the people who can view the channel (`domain::mentions`).
async fn mentioned_user_ids(
    database: &Database,
    channel: &MessageChannel,
    audience: &MessageAudience,
    author_id: Snowflake,
    content: &str,
) -> Result<Vec<Snowflake>, MessageError> {
    // Most messages name no one: they never read the member list.
    if !mentions::may_mention_someone(content) {
        return Ok(Vec::new());
    }
    // shortcut: reads every member of the guild for a message with an "@"; index lowercase
    // names if large guilds show the cost.
    let people = match channel {
        MessageChannel::Guild(channel) => {
            message_storage::mentionable_members_of_guild(database, channel.guild_id).await?
        }
        MessageChannel::Direct {
            participant_ids, ..
        } => message_storage::mentionable_users(database, participant_ids).await?,
    };
    let people: Vec<MentionablePerson> = people
        .into_iter()
        .filter(|(id, _, _)| audience.includes_member(*id))
        .map(|(id, username, display_name)| MentionablePerson {
            id,
            username,
            display_name,
        })
        .collect();
    Ok(mentions::mentioned_ids(content, author_id, &people))
}

/// A one-to-one conversation as each participant sees it, to announce it on its first message;
/// none for groups and guild channels.
async fn one_to_one_conversation_views(
    database: &Database,
    channel: &MessageChannel,
) -> Result<Vec<(Snowflake, DirectMessageChannel)>, MessageError> {
    match channel {
        MessageChannel::Direct {
            participant_ids,
            is_group: false,
            ..
        } => direct_messages::conversation_views(database, channel.id(), participant_ids).await,
        MessageChannel::Direct { is_group: true, .. } | MessageChannel::Guild(_) => Ok(Vec::new()),
    }
}

/// Who `content` mentions, by name and by role, with the author's `permissions` in the channel.
async fn mentions_in(
    database: &Database,
    channel: &MessageChannel,
    audience: &MessageAudience,
    author_id: Snowflake,
    permissions: Permissions,
    content: &str,
) -> Result<MessageMentions, MessageError> {
    Ok(MessageMentions {
        user_ids: mentioned_user_ids(database, channel, audience, author_id, content).await?,
        role_ids: mentioned_role_ids(database, channel, permissions, content).await?,
    })
}

/// The roles `content` mentions in a guild channel, as far as the author's `permissions` there
/// reach (ADR-0040); none in conversations.
async fn mentioned_role_ids(
    database: &Database,
    channel: &MessageChannel,
    permissions: Permissions,
    content: &str,
) -> Result<Vec<Snowflake>, MessageError> {
    let MessageChannel::Guild(channel) = channel else {
        return Ok(Vec::new());
    };
    // Most messages mention no role: they never read the role list.
    if !mentions::may_mention_a_role(content) {
        return Ok(Vec::new());
    }
    let roles: Vec<RoleWithMentionSetting> = role_storage::list_roles(database, channel.guild_id)
        .await
        .map_err(GuildError::from)?
        .into_iter()
        .map(|role| RoleWithMentionSetting {
            id: role.id,
            is_mentionable: role.is_mentionable,
        })
        .collect();
    // `ADMINISTRATOR` already yields every permission in the computed set (ADR-0007).
    let reach = if permissions.contains(Permissions::MENTION_EVERYONE) {
        RoleMentionReach::EveryRoleAndEveryone
    } else {
        RoleMentionReach::RoleWithMentionSettings
    };
    Ok(mentions::mentioned_role_ids(
        content,
        channel.guild_id,
        &roles,
        reach,
    ))
}

async fn is_empty_channel(
    database: &Database,
    channel_id: Snowflake,
) -> Result<bool, MessageError> {
    Ok(
        message_storage::list_messages(database, channel_id, HistoryPage::Newest, 1)
            .await?
            .is_empty(),
    )
}

fn publish(guilds: &Guilds, audience: &MessageAudience, event: &GatewayEvent) {
    match audience {
        MessageAudience::Guild { guild_id, viewers } => {
            guilds.publish_to_audience(*guild_id, viewers, event);
        }
        MessageAudience::Participants(user_ids) => guilds.publish_to_users(user_ids, event),
    }
}

#[derive(Debug)]
pub(crate) struct Messages {
    database: Database,
    ids: Arc<SnowflakeGenerator>,
    /// Also publishes message events, to the members who can view the channel (ADR-0015).
    guilds: Arc<Guilds>,
    /// Held from id generation until the `MESSAGE_CREATE` event is published, so messages commit
    /// and reach gateways in id order: an `after` cursor can never skip a message committed late.
    send_order: Arc<tokio::sync::Mutex<()>>,
    /// Users with a search running (`search::RunningSearch`).
    running_searches: Arc<std::sync::Mutex<HashSet<Snowflake>>>,
    /// Searches take at most `MAXIMUM_CONCURRENT_SEARCHES` of the reader connections (4 to 8, ADR-0024), so
    /// history and other reads keep the rest (ADR-0029).
    search_permits: Arc<tokio::sync::Semaphore>,
    /// Messages whose links to preview, for the background fetcher (ADR-0041).
    link_previews: link_previews::LinkPreviewQueue,
}

/// Searches running at once on the instance; others wait for a permit.
const MAXIMUM_CONCURRENT_SEARCHES: usize = 2;

impl Messages {
    pub(crate) fn new(
        database: Database,
        ids: Arc<SnowflakeGenerator>,
        guilds: Arc<Guilds>,
    ) -> Self {
        Self {
            database,
            ids,
            guilds,
            send_order: Arc::default(),
            running_searches: Arc::default(),
            search_permits: Arc::new(tokio::sync::Semaphore::new(MAXIMUM_CONCURRENT_SEARCHES)),
            link_previews: link_previews::LinkPreviewQueue::default(),
        }
    }

    /// The text channel or conversation, after checking the user has every permission in
    /// `needed`. A conversation the user is not part of is `NotFound`, like a hidden channel.
    async fn text_channel_and_permissions_requiring(
        &self,
        user_id: Snowflake,
        channel_id: Snowflake,
        needed: Permissions,
    ) -> Result<(MessageChannel, Permissions), MessageError> {
        let participant_ids =
            direct_message_storage::list_participant_ids(&self.database, channel_id)
                .await
                .map_err(GuildError::from)?;
        let (channel, permissions) = if participant_ids.is_empty() {
            let (channel, permissions) = self
                .guilds
                .channel_and_member_permissions(user_id, channel_id)
                .await?;
            if channel.kind != ChannelKind::Text {
                return Err(MessageRuleViolation::NotATextChannel.into());
            }
            (MessageChannel::Guild(channel), permissions)
        } else {
            let is_participant = participant_ids.contains(&user_id);
            let is_group = direct_message_storage::group_owner_id(&self.database, channel_id)
                .await
                .map_err(GuildError::from)?
                .is_some();
            // Groups skip the reachability reads: every participant writes there (ADR-0026).
            let may_reach_each_other = is_participant
                && !is_group
                && direct_messages::may_reach_each(&self.database, user_id, &participant_ids)
                    .await?;
            let permissions =
                direct_message_permissions(is_participant, is_group, may_reach_each_other);
            if !permissions.contains(Permissions::VIEW_CHANNEL) {
                return Err(GuildError::NotFound.into());
            }
            let channel = MessageChannel::Direct {
                id: channel_id,
                participant_ids,
                is_group,
            };
            (channel, permissions)
        };
        if !permissions.contains(needed) {
            return Err(GuildError::MissingPermissions.into());
        }
        Ok((channel, permissions))
    }

    /// For attachments: the user may act in this text channel or conversation with `needed`.
    /// A channel they cannot view is `NotFound`.
    pub(crate) async fn require_channel_permissions(
        &self,
        user_id: Snowflake,
        channel_id: Snowflake,
        needed: Permissions,
    ) -> Result<(), MessageError> {
        self.text_channel_and_permissions_requiring(user_id, channel_id, needed)
            .await
            .map(|_| ())
    }

    async fn audience(&self, channel: &MessageChannel) -> Result<MessageAudience, MessageError> {
        Ok(match channel {
            MessageChannel::Guild(channel) => MessageAudience::Guild {
                guild_id: channel.guild_id,
                viewers: self.guilds.channel_audience(channel).await?,
            },
            MessageChannel::Direct {
                participant_ids, ..
            } => MessageAudience::Participants(participant_ids.clone()),
        })
    }

    async fn message_in_channel(
        &self,
        channel_id: Snowflake,
        message_id: Snowflake,
    ) -> Result<StoredMessage, MessageError> {
        message_storage::find_message_in_channel(&self.database, channel_id, message_id)
            .await?
            .ok_or(MessageError::MessageNotFound)
    }

    /// Needs `VIEW_CHANNEL` and `SEND_MESSAGES`, and `ATTACH_FILES` with files; a forward also
    /// needs `VIEW_CHANNEL` and `READ_MESSAGE_HISTORY` on the original's channel (ADR-0039). The
    /// nonce is echoed back to the sender only. A send repeating a nonce the author already used
    /// in this channel (an outbox retry after a lost response) returns that message as stored now,
    /// edits included, without a new event and whatever the new content. Once that message is
    /// deleted, the nonce is free again.
    pub(crate) async fn send(
        &self,
        user_id: Snowflake,
        channel_id: Snowflake,
        request: SendMessageRequest,
        now_unix_milliseconds: u64,
    ) -> Result<Message, MessageError> {
        if let Some(message) = self
            .forward_already_sent(user_id, channel_id, &request)
            .await?
        {
            return Ok(message);
        }
        let SendInput {
            channel,
            forwarded,
            content,
            has_files,
            poll,
            tracker,
            audience,
            mentions,
        } = self
            .checked_send_input(user_id, channel_id, &request)
            .await?;
        let channel_id = channel.id();
        // Read before the write too, so nothing can fail between the insert and the events.
        let conversation_views = one_to_one_conversation_views(&self.database, &channel).await?;
        let send_order = self.send_order.clone();
        let poll = poll.map(|poll| poll.into_stored(now_unix_milliseconds));
        // What the event shows, known before the write: a poll starts without votes.
        let published_poll = poll.as_ref().map(polls::poll_without_votes);
        let link_preview_ticket =
            self.link_previews
                .ticket(&channel, user_id, forwarded.is_some(), &content);
        let database = self.database.clone();
        let ids = self.ids.clone();
        let guilds = self.guilds.clone();
        // A detached task: a client hanging up mid-insert must not release the lock before the
        // insert commits and its event is published. The lock also makes the nonce lookup and
        // the insert atomic for concurrent retries.
        tokio::spawn(async move {
            // Read before the lock, which every send on the instance waits for.
            let author_images = profile_images_of_user(&database, user_id).await?;
            let _send_order = send_order.lock_owned().await;
            if let Some(nonce) = &request.nonce
                && let Some(message) =
                    already_sent_with_nonce(&database, channel_id, user_id, nonce).await?
            {
                return Ok(message);
            }
            if let Some(reply_to_id) = request.reply_to_id {
                message_storage::find_message_in_channel(&database, channel_id, reply_to_id)
                    .await?
                    .ok_or(MessageRuleViolation::ReplyTarget)?;
            }
            let is_first_direct_message =
                !conversation_views.is_empty() && is_empty_channel(&database, channel_id).await?;
            let id = ids.next_id(now_unix_milliseconds)?;
            let forward = forwarded
                .map(|forwarded| forwarded.into_new_forward(&ids, now_unix_milliseconds))
                .transpose()?;
            let stored = message_storage::insert_message(
                &database,
                &NewMessage {
                    id,
                    channel_id,
                    author_id: user_id,
                    content,
                    reply_to_id: request.reply_to_id,
                    nonce: request.nonce.clone(),
                    attachment_ids: request.attachment_ids.clone(),
                    mentions,
                    forward,
                    poll,
                    tracker: tracker.clone(),
                    is_call: false,
                },
            )
            .await?;
            // The new message links exactly the requested uploads: none asked, none to read back
            // while every other send waits on the lock.
            let attachments = if has_files {
                attachments_of(&database, stored.id).await?
            } else {
                Vec::new()
            };
            if is_first_direct_message {
                direct_messages::announce_conversation(&guilds, conversation_views, stored.id);
            }
            let mut message = message_from_stored(stored, None, attachments);
            message.author.avatar = author_images.avatar;
            message.author.banner = author_images.banner;
            message.poll = published_poll;
            if let Some(tracker) = &tracker {
                checklists::show_new_tracker(&mut message, tracker);
            }
            let event = GatewayEvent::MessageCreate(message.clone());
            message.nonce = request.nonce;
            // The nonce goes to the sender only: in this answer and in their own sessions' event,
            // so a client whose answer is lost still matches the message to its pending send.
            guilds.publish_with_own_copy(
                &audience.recipients(),
                user_id,
                &GatewayEvent::MessageCreate(message.clone()),
                &event,
            );
            if let Some(ticket) = link_preview_ticket {
                ticket.queue_for(&message);
            }
            Ok(message)
        })
        .await
        .map_err(|error| MessageError::Internal(Box::new(error)))?
    }

    /// A forward's retry is answered before the original is read again: it may be gone, or no
    /// longer readable, while the forward itself was stored.
    async fn forward_already_sent(
        &self,
        user_id: Snowflake,
        channel_id: Snowflake,
        request: &SendMessageRequest,
    ) -> Result<Option<Message>, MessageError> {
        let (Some(_), Some(nonce)) = (request.forwarded_from, &request.nonce) else {
            return Ok(None);
        };
        self.require_channel_permissions(user_id, channel_id, Permissions::VIEW_CHANNEL)
            .await?;
        already_sent_with_nonce(&self.database, channel_id, user_id, nonce).await
    }

    /// What `send` writes, once the user may send it to this channel: a forward's copy, or the
    /// request's own content.
    async fn checked_send_input(
        &self,
        user_id: Snowflake,
        channel_id: Snowflake,
        request: &SendMessageRequest,
    ) -> Result<SendInput, MessageError> {
        let forwarded = match request.forwarded_from {
            Some(origin) => Some(self.message_to_forward(user_id, request, origin).await?),
            None => None,
        };
        let has_files = forwarded
            .as_ref()
            .map_or(!request.attachment_ids.is_empty(), |forwarded| {
                !forwarded.attachments.is_empty()
            });
        // Every send's nonce, whatever the message carries.
        if let Some(nonce) = &request.nonce {
            validate_nonce(nonce)?;
        }
        let poll = polls::checked_poll(request)?;
        let mut tracker = checklists::checked_tracker(request)?;
        let role_menu = role_menus::checked_role_menu(request)?;
        let needed = match (&poll, &tracker) {
            (Some(_), _) => permissions_to_send(has_files) | Permissions::SEND_POLLS,
            (None, Some(_)) => permissions_to_send(has_files) | Permissions::SEND_CHECKLISTS,
            // A role menu also needs its roles to be the sender's to hand out (ADR-0069).
            (None, None) => permissions_to_send(has_files),
        };
        let (channel, permissions) = self
            .text_channel_and_permissions_requiring(user_id, channel_id, needed)
            .await?;
        if let Some(menu) = role_menu {
            tracker = Some(self.allowed_role_menu(user_id, &channel, menu).await?);
        }
        let content = match (&forwarded, &poll, &tracker) {
            (Some(forwarded), _, _) => forwarded.message.content.clone(),
            // A poll, checklist, progress bar or role menu message has no text of its own.
            (None, Some(_), _) | (None, None, Some(_)) => String::new(),
            (None, None, None) => validated_content_to_send(request)?,
        };
        // Decided before the lock and the write: a failure leaves nothing stored, and the scan of
        // a restricted channel's members does not hold up every other send (ADR-0015).
        let audience = self.audience(&channel).await?;
        // A forward's text was written for another audience: it mentions no one (ADR-0039).
        let mentions = if forwarded.is_some() {
            MessageMentions::default()
        } else {
            mentions_in(
                &self.database,
                &channel,
                &audience,
                user_id,
                permissions,
                &content,
            )
            .await?
        };
        Ok(SendInput {
            channel,
            forwarded,
            content,
            has_files,
            poll,
            tracker,
            audience,
            mentions,
        })
    }

    /// The message a forward copies (ADR-0039), after checking the request carries nothing of its
    /// own and the forwarder may read the original: a message they cannot read is not found.
    async fn message_to_forward(
        &self,
        user_id: Snowflake,
        request: &SendMessageRequest,
        origin: ForwardOrigin,
    ) -> Result<ForwardedMessage, MessageError> {
        if !request.content.is_empty()
            || !request.attachment_ids.is_empty()
            || request.reply_to_id.is_some()
        {
            return Err(MessageRuleViolation::ForwardWithItsOwnContent.into());
        }
        if let Some(nonce) = &request.nonce {
            validate_nonce(nonce)?;
        }
        self.text_channel_and_permissions_requiring(
            user_id,
            origin.channel_id,
            Permissions::VIEW_CHANNEL | Permissions::READ_MESSAGE_HISTORY,
        )
        .await
        .map_err(|error| match error {
            MessageError::Guild(GuildError::MissingPermissions) => MessageError::MessageNotFound,
            other => other,
        })?;
        let message = self
            .message_in_channel(origin.channel_id, origin.message_id)
            .await?;
        // Votes belong to their channel: a poll is not copied elsewhere (ADR-0043).
        if poll_storage::has_poll(&self.database, message.id).await? {
            return Err(MessageRuleViolation::PollChange.into());
        }
        // Ticks belong to their channel too (ADR-0047).
        if tracker_storage::has_tracker(&self.database, message.id).await? {
            return Err(MessageRuleViolation::TrackerChange.into());
        }
        self.require_not_a_call_message(message.id).await?;
        let attachments = attachments_of(&self.database, message.id).await?;
        Ok(ForwardedMessage {
            // A forward of a forward names the message written first.
            origin: message.forwarded_from.unwrap_or(origin),
            message,
            attachments,
        })
    }

    /// Needs `VIEW_CHANNEL` and `READ_MESSAGE_HISTORY`. Chronological order, oldest first.
    pub(crate) async fn list_messages(
        &self,
        user_id: Snowflake,
        channel_id: Snowflake,
        query: MessageHistoryQuery,
    ) -> Result<Vec<Message>, MessageError> {
        let (channel, _) = self
            .text_channel_and_permissions_requiring(
                user_id,
                channel_id,
                Permissions::VIEW_CHANNEL | Permissions::READ_MESSAGE_HISTORY,
            )
            .await?;
        let page = match (query.before, query.after) {
            (None, None) => HistoryPage::Newest,
            (Some(before), None) => HistoryPage::Before(before),
            (None, Some(after)) => HistoryPage::After(after),
            (Some(_), Some(_)) => return Err(MessageRuleViolation::HistoryQuery.into()),
        };
        let limit = history_page_size(query.limit)?;
        let messages =
            message_storage::list_messages(&self.database, channel.id(), page, limit).await?;
        self.messages_for_viewer(user_id, messages).await
    }

    /// Stored messages as `viewer_id` sees them in a REST answer: with their attachments,
    /// reactions and author pictures.
    async fn messages_for_viewer(
        &self,
        viewer_id: Snowflake,
        messages: Vec<StoredMessage>,
    ) -> Result<Vec<Message>, MessageError> {
        let message_ids: Vec<Snowflake> = messages.iter().map(|message| message.id).collect();
        let mut attachments: HashMap<Snowflake, Vec<StoredAttachment>> =
            attachment_storage::attachments_of_messages(&self.database, &message_ids).await?;
        let mut messages: Vec<Message> = messages
            .into_iter()
            .map(|message| {
                let message_attachments = attachments.remove(&message.id).unwrap_or_default();
                message_from_stored(message, None, message_attachments)
            })
            .collect();
        fill_profile_images(
            &self.database,
            messages.iter_mut().map(|message| &mut message.author),
        )
        .await?;
        fill_reactions(&self.database, viewer_id, &mut messages).await?;
        fill_extras(&self.database, Some(viewer_id), &mut messages).await?;
        Ok(messages)
    }

    /// Only the author may edit, as on Discord, and only while still allowed to send: a muted
    /// member cannot republish by editing old messages.
    pub(crate) async fn edit(
        &self,
        user_id: Snowflake,
        channel_id: Snowflake,
        message_id: Snowflake,
        request: EditMessageRequest,
        now_unix_milliseconds: u64,
    ) -> Result<Message, MessageError> {
        let (channel, permissions) = self
            .text_channel_and_permissions_requiring(
                user_id,
                channel_id,
                Permissions::VIEW_CHANNEL | Permissions::SEND_MESSAGES,
            )
            .await?;
        let message = self.message_in_channel(channel.id(), message_id).await?;
        if message.author_id != user_id {
            return Err(GuildError::MissingPermissions.into());
        }
        if message.forwarded_from.is_some() {
            return Err(MessageRuleViolation::ForwardedMessageEdit.into());
        }
        if poll_storage::has_poll(&self.database, message.id).await? {
            return Err(MessageRuleViolation::PollChange.into());
        }
        if tracker_storage::has_tracker(&self.database, message.id).await? {
            return Err(MessageRuleViolation::TrackerChange.into());
        }
        self.require_not_a_call_message(message.id).await?;
        let content = normalize_line_endings(&request.content);
        validate_message_content(&content)?;
        let audience = self.audience(&channel).await?;
        // With the editor's permissions now, as Discord does: an edit may add or drop a mention.
        let mentions = mentions_in(
            &self.database,
            &channel,
            &audience,
            user_id,
            permissions,
            &content,
        )
        .await?;
        // Read before the write (attachments never change once sent), so nothing can fail
        // between the commit and the event.
        let author_images = profile_images_of_user(&self.database, user_id).await?;
        let attachments = attachments_of(&self.database, message.id).await?;
        // The edit itself drops the previews of the links it removed, whatever becomes of its job
        // (previews off, queue full, job failed or out of time); the job only adds.
        let links = links_to_preview(&content);
        let kept_links: Vec<&str> = links.iter().map(url::Url::as_str).collect();
        let link_preview_ticket = self
            .link_previews
            .ticket(&channel, user_id, false, &content);
        let (updated, previews_kept) = message_storage::update_message_content(
            &self.database,
            channel.id(),
            message.id,
            &content,
            &mentions,
            &kept_links,
            now_unix_milliseconds,
        )
        .await?
        .ok_or(MessageError::MessageNotFound)?;
        let mut updated = message_from_stored(updated, None, attachments);
        updated.author.avatar = author_images.avatar;
        updated.author.banner = author_images.banner;
        // The previews of the links the edit kept, as it committed them, until the fetcher
        // answers for the new ones.
        updated.link_previews = previews_kept
            .into_iter()
            .map(link_previews::link_preview_from_stored)
            .collect();
        publish(
            &self.guilds,
            &audience,
            &GatewayEvent::MessageUpdate(updated.clone()),
        );
        if let Some(ticket) = link_preview_ticket {
            ticket.queue_for(&updated);
        }
        // Only the editor's answer carries reactions; a failure here leaves the edit published.
        fill_reactions(&self.database, user_id, std::slice::from_mut(&mut updated)).await?;
        Ok(updated)
    }

    /// The author, or a member with `MANAGE_MESSAGES`, may delete; the latter is audited.
    pub(crate) async fn delete(
        &self,
        user_id: Snowflake,
        channel_id: Snowflake,
        message_id: Snowflake,
    ) -> Result<(), MessageError> {
        let (channel, permissions) = self
            .text_channel_and_permissions_requiring(user_id, channel_id, Permissions::VIEW_CHANNEL)
            .await?;
        let message = self.message_in_channel(channel.id(), message_id).await?;
        if message.author_id != user_id && !permissions.contains(Permissions::MANAGE_MESSAGES) {
            return Err(GuildError::MissingPermissions.into());
        }
        let audience = self.audience(&channel).await?;
        // Conversations have no moderators, so only guild channels can get here for someone
        // else's message.
        let audit = channel
            .guild_id()
            .filter(|_| message.author_id != user_id)
            .map(|guild_id| {
                self.guilds.audit_entry(
                    guild_id,
                    user_id,
                    AuditAction::MessageDelete,
                    Some(message.author_id),
                    Some(channel.id()),
                )
            })
            .transpose()?;
        message_storage::delete_message(&self.database, message.id, audit.as_ref()).await?;
        publish(
            &self.guilds,
            &audience,
            &GatewayEvent::MessageDelete {
                guild_id: channel.guild_id(),
                channel_id: channel.id(),
                id: message.id,
            },
        );
        Ok(())
    }

    /// Marks the channel read up to an existing message of that channel; never moves backwards.
    pub(crate) async fn acknowledge_read_state(
        &self,
        user_id: Snowflake,
        channel_id: Snowflake,
        request: AcknowledgeRequest,
    ) -> Result<(), MessageError> {
        let (channel, _) = self
            .text_channel_and_permissions_requiring(user_id, channel_id, Permissions::VIEW_CHANNEL)
            .await?;
        let message = self
            .message_in_channel(channel.id(), request.last_read_message_id)
            .await?;
        message_storage::advance_read_state(&self.database, user_id, channel.id(), message.id)
            .await?;
        Ok(())
    }

    /// Shows "… is typing" to the channel's members. Needs `SEND_MESSAGES`.
    pub(crate) async fn start_typing(
        &self,
        user_id: Snowflake,
        channel_id: Snowflake,
    ) -> Result<(), MessageError> {
        let (channel, _) = self
            .text_channel_and_permissions_requiring(
                user_id,
                channel_id,
                Permissions::VIEW_CHANNEL | Permissions::SEND_MESSAGES,
            )
            .await?;
        // A conversation is announced to the recipient with its first message, not before.
        if matches!(channel, MessageChannel::Direct { .. })
            && is_empty_channel(&self.database, channel.id()).await?
        {
            return Ok(());
        }
        let audience = self.audience(&channel).await?;
        publish(
            &self.guilds,
            &audience,
            &GatewayEvent::TypingStart {
                guild_id: channel.guild_id(),
                channel_id: channel.id(),
                user_id,
            },
        );
        Ok(())
    }

    /// Only for channels the user can view now (ADR-0015).
    pub(crate) async fn list_my_read_states(
        &self,
        user_id: Snowflake,
    ) -> Result<Vec<ReadState>, MessageError> {
        let mut visible_channel_ids = self.guilds.visible_channel_ids(user_id).await?;
        visible_channel_ids.extend(
            direct_message_storage::list_user_conversations(&self.database, user_id)
                .await
                .map_err(GuildError::from)?
                .iter()
                .map(|conversation| conversation.id),
        );
        self.list_my_read_states_in(user_id, &visible_channel_ids)
            .await
    }

    /// The newest message and unread mention count of each of these channels that has a message
    /// (`Ready`). In a conversation every unread message from others counts, as on Discord.
    /// Callers pass only channels the user can view now (ADR-0015).
    pub(crate) async fn list_my_channel_unreads(
        &self,
        user_id: Snowflake,
        guild_channel_ids: &[Snowflake],
        direct_channel_ids: &[Snowflake],
    ) -> Result<Vec<ChannelUnread>, MessageError> {
        let all_channel_ids: Vec<Snowflake> = guild_channel_ids
            .iter()
            .chain(direct_channel_ids)
            .copied()
            .collect();
        let last_message_ids =
            message_storage::last_message_ids(&self.database, &all_channel_ids).await?;
        let mention_counts: HashMap<Snowflake, u32> = message_storage::unread_mention_counts(
            &self.database,
            user_id,
            guild_channel_ids,
            MAXIMUM_COUNTED_UNREAD_MENTIONS,
        )
        .await?
        .into_iter()
        .chain(
            message_storage::unread_counts_from_others(
                &self.database,
                user_id,
                direct_channel_ids,
                MAXIMUM_COUNTED_UNREAD_MENTIONS,
            )
            .await?,
        )
        .collect();
        Ok(last_message_ids
            .into_iter()
            .map(|(channel_id, last_message_id)| ChannelUnread {
                channel_id,
                last_message_id,
                mention_count: mention_counts
                    .get(&channel_id)
                    .copied()
                    .unwrap_or(0)
                    .min(MAXIMUM_COUNTED_UNREAD_MENTIONS),
            })
            .collect())
    }

    /// For callers that already know which channels the user can view (`Ready`).
    pub(crate) async fn list_my_read_states_in(
        &self,
        user_id: Snowflake,
        visible_channel_ids: &HashSet<Snowflake>,
    ) -> Result<Vec<ReadState>, MessageError> {
        Ok(message_storage::list_read_states(&self.database, user_id)
            .await?
            .into_iter()
            .filter(|(channel_id, _)| visible_channel_ids.contains(channel_id))
            .map(|(channel_id, last_read_message_id)| ReadState {
                channel_id,
                last_read_message_id,
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    mod role_menus;

    use mellow_protocol::{CreateGuildRequest, CreateInviteRequest, Guild};

    use super::*;
    use crate::domain::account_rules::RegistrationMode;
    use crate::domain::accounts::Accounts;
    use crate::domain::accounts::tests::{NOW, migrated_database, register_request};
    use crate::events::EventHub;

    struct Fixture {
        _directory: tempfile::TempDir,
        database: Database,
        messages: Messages,
        guilds: Arc<Guilds>,
        events: Arc<EventHub>,
        owner: Snowflake,
        member: Snowflake,
        outsider: Snowflake,
        guild: Guild,
        general: Snowflake,
    }

    async fn fixture() -> Fixture {
        let (directory, database) = migrated_database().await;
        let ids = Arc::new(SnowflakeGenerator::default());
        let accounts = Accounts::new(
            database.clone(),
            RegistrationMode::Open,
            ids.clone(),
            Arc::default(),
        );
        let mut users = Vec::new();
        for name in ["owner", "member", "outsider"] {
            let session = accounts
                .register(register_request(name, &format!("{name}@example.org")), NOW)
                .await
                .unwrap();
            users.push(session.user.id);
        }
        let events = Arc::new(EventHub::default());
        let guilds = Arc::new(Guilds::new(
            database.clone(),
            ids.clone(),
            events.clone(),
            crate::domain::account_rules::GuildCreationPolicy::Everyone,
        ));
        let guild = guilds
            .create_guild(
                users[0],
                false,
                CreateGuildRequest {
                    name: "Club".into(),
                    initial_categories: None,
                },
                NOW,
            )
            .await
            .unwrap();
        let invite = guilds
            .create_invite(users[0], guild.id, CreateInviteRequest::default(), NOW)
            .await
            .unwrap();
        guilds
            .join_with_invite(users[1], &invite.code, NOW)
            .await
            .unwrap();
        let general = guild.channels[1].id;
        Fixture {
            _directory: directory,
            messages: Messages::new(database.clone(), ids, guilds.clone()),
            database,
            guilds,
            events,
            owner: users[0],
            member: users[1],
            outsider: users[2],
            guild,
            general,
        }
    }

    fn text(content: &str) -> SendMessageRequest {
        SendMessageRequest {
            content: content.into(),
            reply_to_id: None,
            nonce: None,
            attachment_ids: Vec::new(),
            forwarded_from: None,
            poll: None,
            checklist: None,
            progress_bar: None,
            role_menu: None,
        }
    }

    fn forward_of(channel_id: Snowflake, message_id: Snowflake) -> SendMessageRequest {
        SendMessageRequest {
            forwarded_from: Some(ForwardOrigin {
                channel_id,
                message_id,
            }),
            ..text("")
        }
    }

    #[tokio::test]
    async fn a_forward_copies_the_text_names_the_first_origin_mentions_no_one_and_stays_as_sent() {
        let fixture = fixture().await;
        let lounge = create_text_channel(&fixture, "lounge").await;
        let original = fixture
            .messages
            .send(
                fixture.owner,
                fixture.general,
                text("hello @member @everyone"),
                NOW,
            )
            .await
            .unwrap();
        let forward = fixture
            .messages
            .send(
                fixture.member,
                lounge.id,
                forward_of(fixture.general, original.id),
                NOW,
            )
            .await
            .unwrap();
        let forward_of_forward = fixture
            .messages
            .send(
                fixture.owner,
                fixture.general,
                forward_of(lounge.id, forward.id),
                NOW,
            )
            .await
            .unwrap();
        fixture
            .messages
            .edit(
                fixture.owner,
                fixture.general,
                original.id,
                EditMessageRequest {
                    content: "changed".into(),
                },
                NOW,
            )
            .await
            .unwrap();
        let edit_of_forward = fixture
            .messages
            .edit(
                fixture.member,
                lounge.id,
                forward.id,
                EditMessageRequest {
                    content: "my words".into(),
                },
                NOW,
            )
            .await;
        let lounge_history = history(&fixture, fixture.owner, lounge.id).await;
        fixture.database.close().await;

        let origin = Some(ForwardOrigin {
            channel_id: fixture.general,
            message_id: original.id,
        });
        assert_eq!(original.mention_ids, [fixture.member]);
        assert_eq!(
            (
                forward.content.as_str(),
                forward.author.id,
                forward.forwarded_from
            ),
            ("hello @member @everyone", fixture.member, origin)
        );
        assert_eq!(original.mention_role_ids, [fixture.guild.id]);
        assert!(forward.mention_ids.is_empty(), "a forward pings no one");
        assert!(forward.mention_role_ids.is_empty(), "nor any role");
        assert_eq!(forward_of_forward.forwarded_from, origin);
        assert!(matches!(
            edit_of_forward,
            Err(MessageError::InvalidInput(
                MessageRuleViolation::ForwardedMessageEdit
            ))
        ));
        let listed = lounge_history.last().unwrap();
        assert_eq!(
            (listed.content.as_str(), listed.forwarded_from),
            ("hello @member @everyone", origin),
            "the original's edit leaves the copy as it was"
        );
    }

    #[tokio::test]
    #[allow(clippy::too_many_lines)] // One scenario: each refused forward, then the malformed ones.
    async fn only_messages_one_may_read_are_forwarded_and_only_as_they_are() {
        use mellow_protocol::{OverwriteKind, SetPermissionOverwriteRequest};

        let fixture = fixture().await;
        let staff = create_text_channel(&fixture, "staff").await;
        let archive = create_text_channel(&fixture, "archive").await;
        for (channel, deny) in [
            (staff.id, Permissions::VIEW_CHANNEL),
            (archive.id, Permissions::READ_MESSAGE_HISTORY),
        ] {
            fixture
                .guilds
                .set_permission_overwrite(
                    fixture.owner,
                    channel,
                    fixture.guild.id,
                    SetPermissionOverwriteRequest {
                        kind: OverwriteKind::Role,
                        allow: Permissions::empty(),
                        deny,
                    },
                )
                .await
                .unwrap();
        }
        let mut refused = Vec::new();
        for channel in [staff.id, archive.id, fixture.general] {
            let secret = fixture
                .messages
                .send(fixture.owner, channel, text("secret"), NOW)
                .await
                .unwrap();
            let target = if channel == fixture.general {
                Snowflake::from_raw(secret.id.raw() + 1)
            } else {
                secret.id
            };
            refused.push(
                fixture
                    .messages
                    .send(
                        fixture.member,
                        fixture.general,
                        forward_of(channel, target),
                        NOW,
                    )
                    .await,
            );
        }
        let public = fixture
            .messages
            .send(fixture.owner, fixture.general, text("public"), NOW)
            .await
            .unwrap();
        let with_text = fixture
            .messages
            .send(
                fixture.member,
                fixture.general,
                SendMessageRequest {
                    content: "look".into(),
                    ..forward_of(fixture.general, public.id)
                },
                NOW,
            )
            .await;
        let as_reply = fixture
            .messages
            .send(
                fixture.member,
                fixture.general,
                SendMessageRequest {
                    reply_to_id: Some(public.id),
                    ..forward_of(fixture.general, public.id)
                },
                NOW,
            )
            .await;
        let outsider = fixture
            .messages
            .send(
                fixture.outsider,
                fixture.general,
                forward_of(fixture.general, public.id),
                NOW,
            )
            .await;
        fixture.database.close().await;

        assert!(
            matches!(refused[0], Err(MessageError::Guild(GuildError::NotFound))),
            "{:?}",
            refused[0]
        );
        for answer in &refused[1..] {
            assert!(
                matches!(answer, Err(MessageError::MessageNotFound)),
                "{answer:?}"
            );
        }
        for answer in [with_text, as_reply] {
            assert!(
                matches!(
                    answer,
                    Err(MessageError::InvalidInput(
                        MessageRuleViolation::ForwardWithItsOwnContent
                    ))
                ),
                "{answer:?}"
            );
        }
        assert!(
            matches!(outsider, Err(MessageError::Guild(GuildError::NotFound))),
            "{outsider:?}"
        );
    }

    #[tokio::test]
    async fn files_need_attach_files_where_they_are_forwarded_and_a_retry_outlives_the_original() {
        use mellow_protocol::{OverwriteKind, SetPermissionOverwriteRequest};

        let fixture = fixture().await;
        let lounge = create_text_channel(&fixture, "lounge").await;
        fixture
            .guilds
            .set_permission_overwrite(
                fixture.owner,
                lounge.id,
                fixture.guild.id,
                SetPermissionOverwriteRequest {
                    kind: OverwriteKind::Role,
                    allow: Permissions::empty(),
                    deny: Permissions::ATTACH_FILES,
                },
            )
            .await
            .unwrap();
        let with_file = fixture
            .messages
            .send(fixture.owner, fixture.general, text("look"), NOW)
            .await
            .unwrap();
        // Forwarding reads no file: a row is enough.
        sqlx::query(
            "INSERT INTO attachments (id, channel_id, uploader_id, message_id, file_name, \
             content_type, size_bytes, created_at_unix_milliseconds) \
             VALUES (?, ?, ?, ?, 'a.txt', 'application/octet-stream', 1, 0)",
        )
        .bind(i64::try_from(with_file.id.raw() + 1).unwrap())
        .bind(i64::try_from(fixture.general.raw()).unwrap())
        .bind(i64::try_from(fixture.owner.raw()).unwrap())
        .bind(i64::try_from(with_file.id.raw()).unwrap())
        .execute(fixture.database.writer())
        .await
        .unwrap();
        let text_only = fixture
            .messages
            .send(fixture.owner, fixture.general, text("words"), NOW)
            .await
            .unwrap();
        let files_refused = fixture
            .messages
            .send(
                fixture.member,
                lounge.id,
                forward_of(fixture.general, with_file.id),
                NOW,
            )
            .await;
        let with_nonce = SendMessageRequest {
            nonce: Some("forward-1".into()),
            ..forward_of(fixture.general, text_only.id)
        };
        let forward = fixture
            .messages
            .send(fixture.member, lounge.id, with_nonce.clone(), NOW)
            .await
            .unwrap();
        fixture
            .messages
            .delete(fixture.owner, fixture.general, text_only.id)
            .await
            .unwrap();
        let retry = fixture
            .messages
            .send(fixture.member, lounge.id, with_nonce, NOW)
            .await
            .unwrap();
        let after_deletion = fixture
            .messages
            .send(
                fixture.member,
                lounge.id,
                forward_of(fixture.general, text_only.id),
                NOW,
            )
            .await;
        fixture.database.close().await;

        assert!(
            matches!(
                files_refused,
                Err(MessageError::Guild(GuildError::MissingPermissions))
            ),
            "{files_refused:?}"
        );
        assert_eq!(retry.id, forward.id, "the stored forward, not a 404");
        assert!(matches!(after_deletion, Err(MessageError::MessageNotFound)));
    }

    #[tokio::test]
    async fn a_forward_whose_original_went_meanwhile_is_not_stored_with_or_without_files() {
        let fixture = fixture().await;
        let gone = Snowflake::from_raw(77);
        let mut results = Vec::new();
        for copied_attachments in [
            Vec::new(),
            vec![message_storage::CopiedAttachment {
                new_id: Snowflake::from_raw(79),
                original_id: Snowflake::from_raw(78),
            }],
        ] {
            results.push(
                message_storage::insert_message(
                    &fixture.database,
                    &NewMessage {
                        id: Snowflake::from_raw(80 + results.len() as u64),
                        channel_id: fixture.general,
                        author_id: fixture.member,
                        content: "copied".into(),
                        reply_to_id: None,
                        nonce: None,
                        attachment_ids: Vec::new(),
                        mentions: MessageMentions::default(),
                        forward: Some(NewForward {
                            origin: ForwardOrigin {
                                channel_id: fixture.general,
                                message_id: gone,
                            },
                            copied_message_id: gone,
                            copied_attachments,
                        }),
                        poll: None,
                        tracker: None,
                        is_call: false,
                    },
                )
                .await,
            );
        }
        let history = history(&fixture, fixture.owner, fixture.general).await;
        fixture.database.close().await;

        for result in results {
            assert!(
                matches!(result, Err(MessageStorageError::ForwardedMessageGone)),
                "{result:?}"
            );
        }
        assert!(history.is_empty(), "rolled back");
    }

    #[tokio::test]
    async fn members_send_and_page_through_history_in_chronological_order() {
        let fixture = fixture().await;
        let mut sent = Vec::new();
        for index in 0..5u64 {
            let message = fixture
                .messages
                .send(
                    fixture.member,
                    fixture.general,
                    text(&format!("message {index}")),
                    NOW + index,
                )
                .await
                .unwrap();
            sent.push(message.id);
        }
        let newest_two = fixture
            .messages
            .list_messages(
                fixture.owner,
                fixture.general,
                MessageHistoryQuery {
                    limit: Some(2),
                    ..Default::default()
                },
            )
            .await
            .unwrap();
        let before = fixture
            .messages
            .list_messages(
                fixture.owner,
                fixture.general,
                MessageHistoryQuery {
                    before: Some(sent[4]),
                    limit: Some(2),
                    after: None,
                },
            )
            .await
            .unwrap();
        let after = fixture
            .messages
            .list_messages(
                fixture.owner,
                fixture.general,
                MessageHistoryQuery {
                    after: Some(sent[2]),
                    limit: Some(1),
                    before: None,
                },
            )
            .await
            .unwrap();
        fixture.database.close().await;

        let ids = |messages: &[Message]| {
            messages
                .iter()
                .map(|message| message.id)
                .collect::<Vec<_>>()
        };
        assert_eq!(ids(&newest_two), [sent[3], sent[4]]);
        assert_eq!(ids(&before), [sent[2], sent[3]]);
        assert_eq!(ids(&after), [sent[3]]);
        assert_eq!(newest_two[0].author.username, "member");
    }

    fn event_types(
        events: &mut tokio::sync::mpsc::Receiver<crate::events::SharedEvent>,
    ) -> Vec<String> {
        let mut types = Vec::new();
        while let Ok(event) = events.try_recv() {
            let event: serde_json::Value = serde_json::from_str(&event.payload_json).unwrap();
            types.push(event["t"].as_str().unwrap().to_owned());
        }
        types
    }

    async fn create_text_channel(fixture: &Fixture, name: &str) -> mellow_protocol::Channel {
        fixture
            .guilds
            .create_channel(
                fixture.owner,
                fixture.guild.id,
                mellow_protocol::CreateChannelRequest {
                    kind: mellow_protocol::ChannelKind::Text,
                    name: name.into(),
                    topic: String::new(),
                    parent_id: None,
                    user_limit: None,
                },
                NOW,
            )
            .await
            .unwrap()
    }

    /// Live gateway sessions of the owner and the member, with nothing queued yet.
    fn live_sessions(
        fixture: &Fixture,
    ) -> [tokio::sync::mpsc::Receiver<crate::events::SharedEvent>; 2] {
        let mut sessions =
            [(fixture.owner, [1; 32]), (fixture.member, [2; 32])].map(|(user_id, token)| {
                let (key, events) = fixture.events.register_session(user_id, token, 1).unwrap();
                fixture.events.activate_session(key, &[fixture.guild.id]);
                events
            });
        // Drained once both are online, so the member's arrival is not left in the owner's queue.
        for events in &mut sessions {
            event_types(events);
        }
        sessions
    }

    async fn unread_mentions_of(fixture: &Fixture, user_id: Snowflake) -> Vec<(Snowflake, u32)> {
        fixture
            .messages
            .list_my_channel_unreads(user_id, &[fixture.general], &[])
            .await
            .unwrap()
            .into_iter()
            .map(|unread| (unread.last_message_id, unread.mention_count))
            .collect()
    }

    #[tokio::test]
    async fn mentions_are_found_by_the_server_follow_edits_and_count_until_read() {
        let fixture = fixture().await;
        let (messages, owner, member, general) = (
            &fixture.messages,
            fixture.owner,
            fixture.member,
            fixture.general,
        );
        let mentioning = messages
            .send(owner, general, text("hi @Member."), NOW)
            .await
            .unwrap();
        let naming_others = messages
            .send(
                owner,
                general,
                text("@outsider is no member, @owner is me"),
                NOW,
            )
            .await
            .unwrap();
        let before_edits = unread_mentions_of(&fixture, member).await;
        let edit = |content: &str| {
            messages.edit(
                owner,
                general,
                mentioning.id,
                EditMessageRequest {
                    content: content.into(),
                },
                NOW,
            )
        };
        let without_mention = edit("hi").await.unwrap();
        let after_removal = unread_mentions_of(&fixture, member).await;
        let with_mention_again = edit("hi `@member` @member").await.unwrap();
        let history = messages
            .list_messages(member, general, MessageHistoryQuery::default())
            .await
            .unwrap();
        let after_mentioning_again = unread_mentions_of(&fixture, member).await;
        messages
            .acknowledge_read_state(
                member,
                general,
                AcknowledgeRequest {
                    last_read_message_id: naming_others.id,
                },
            )
            .await
            .unwrap();
        let after_reading = unread_mentions_of(&fixture, member).await;
        let owner_view = unread_mentions_of(&fixture, owner).await;
        fixture.database.close().await;

        assert_eq!(mentioning.mention_ids, [member]);
        assert_eq!(naming_others.mention_ids, [], "outsiders and the author");
        assert_eq!(before_edits, [(naming_others.id, 1)]);
        assert_eq!(without_mention.mention_ids, []);
        assert_eq!(after_removal, [(naming_others.id, 0)]);
        assert_eq!(with_mention_again.mention_ids, [member], "not inside code");
        assert_eq!(history[0].mention_ids, [member]);
        assert_eq!(after_mentioning_again, [(naming_others.id, 1)]);
        assert_eq!(after_reading, [(naming_others.id, 0)]);
        assert_eq!(owner_view, [(naming_others.id, 0)]);
    }

    #[tokio::test]
    #[allow(clippy::too_many_lines)] // One scenario: roles, sends, counts, an edit.
    async fn role_mentions_follow_the_authors_reach_and_count_for_each_holder() {
        use mellow_protocol::{CreateRoleRequest, UpdateRoleRequest};

        let fixture = fixture().await;
        let (messages, guilds, owner, member, general, guild_id) = (
            &fixture.messages,
            &fixture.guilds,
            fixture.owner,
            fixture.member,
            fixture.general,
            fixture.guild.id,
        );
        let create = |name: &str, is_mentionable: bool| {
            guilds.create_role(
                owner,
                guild_id,
                CreateRoleRequest {
                    name: name.into(),
                    color: 0,
                    permissions: Permissions::empty(),
                    is_displayed_separately: false,
                    is_mentionable,
                },
                NOW,
            )
        };
        let helpers = create("Helpers", true).await.unwrap().id;
        let staff = create("Staff", false).await.unwrap().id;
        guilds
            .add_member_role(owner, guild_id, member, staff)
            .await
            .unwrap();
        let everyone_refused = guilds
            .update_role(
                owner,
                guild_id,
                guild_id,
                UpdateRoleRequest {
                    is_mentionable: Some(true),
                    ..UpdateRoleRequest::default()
                },
            )
            .await;
        let from_member = messages
            .send(
                member,
                general,
                text(&format!(
                    "<@&{helpers}> <@&{staff}> @everyone <@&{guild_id}>"
                )),
                NOW,
            )
            .await
            .unwrap();
        let from_owner = messages
            .send(owner, general, text(&format!("@everyone <@&{staff}>")), NOW)
            .await
            .unwrap();
        let member_before_edit = unread_mentions_of(&fixture, member).await;
        let owner_without_helpers = unread_mentions_of(&fixture, owner).await;
        guilds
            .add_member_role(owner, guild_id, owner, helpers)
            .await
            .unwrap();
        let owner_with_helpers = unread_mentions_of(&fixture, owner).await;
        let edited = messages
            .edit(
                owner,
                general,
                from_owner.id,
                EditMessageRequest {
                    content: format!("`<@&{staff}>` no one"),
                },
                NOW,
            )
            .await
            .unwrap();
        let member_after_edit = unread_mentions_of(&fixture, member).await;
        let history = messages
            .list_messages(member, general, MessageHistoryQuery::default())
            .await
            .unwrap();
        fixture.database.close().await;

        assert!(matches!(
            everyone_refused,
            Err(GuildError::InvalidInput(
                crate::domain::guild_rules::GuildRuleViolation::EveryoneRole
            ))
        ));
        assert_eq!(
            from_member.mention_role_ids,
            [helpers],
            "without MENTION_EVERYONE: mentionable roles only"
        );
        let mut everyone_and_staff = vec![guild_id, staff];
        everyone_and_staff.sort_unstable_by_key(|id| id.raw());
        assert_eq!(from_owner.mention_role_ids, everyone_and_staff);
        assert_eq!(
            member_before_edit,
            [(from_owner.id, 1)],
            "one message through two roles counts once; one's own never"
        );
        assert_eq!(owner_without_helpers, [(from_owner.id, 0)]);
        assert_eq!(owner_with_helpers, [(from_owner.id, 1)]);
        assert_eq!(edited.mention_role_ids, []);
        assert_eq!(member_after_edit, [(from_owner.id, 0)]);
        let from_member_in_history = history
            .iter()
            .find(|message| message.id == from_member.id)
            .unwrap();
        assert_eq!(from_member_in_history.mention_role_ids, [helpers]);
    }

    #[tokio::test]
    async fn no_one_is_mentioned_where_they_cannot_read_and_conversations_count_every_message() {
        use mellow_protocol::{
            OpenDirectMessageRequest, OverwriteKind, SetPermissionOverwriteRequest,
        };

        let fixture = fixture().await;
        let staff = create_text_channel(&fixture, "staff").await;
        fixture
            .guilds
            .set_permission_overwrite(
                fixture.owner,
                staff.id,
                fixture.guild.id,
                SetPermissionOverwriteRequest {
                    kind: OverwriteKind::Role,
                    allow: Permissions::empty(),
                    deny: Permissions::VIEW_CHANNEL,
                },
            )
            .await
            .unwrap();
        let in_staff = fixture
            .messages
            .send(
                fixture.owner,
                staff.id,
                text("@member cannot see this"),
                NOW,
            )
            .await
            .unwrap();
        let conversation = fixture
            .messages
            .open_direct_message(
                fixture.member,
                OpenDirectMessageRequest {
                    recipient_id: fixture.owner,
                },
                NOW,
            )
            .await
            .unwrap();
        let mut in_conversation = Vec::new();
        for content in ["one", "two @everyone <@&1>"] {
            in_conversation.push(
                fixture
                    .messages
                    .send(fixture.member, conversation.id, text(content), NOW)
                    .await
                    .unwrap(),
            );
        }
        let (guild_channels, conversations) = ([staff.id], [conversation.id]);
        let mut unreads = Vec::new();
        for user_id in [fixture.owner, fixture.member] {
            unreads.push(
                fixture
                    .messages
                    .list_my_channel_unreads(user_id, &guild_channels, &conversations)
                    .await
                    .unwrap(),
            );
        }
        let [owner_unreads, member_unreads] = <[_; 2]>::try_from(unreads).unwrap();
        fixture.database.close().await;

        let counts = |unreads: Vec<ChannelUnread>| {
            unreads
                .into_iter()
                .map(|unread| (unread.channel_id, unread.mention_count))
                .collect::<HashMap<_, _>>()
        };
        assert_eq!(in_staff.mention_ids, []);
        assert_eq!(
            in_conversation[1].mention_role_ids,
            [],
            "no role in conversations"
        );
        assert_eq!(
            counts(owner_unreads),
            HashMap::from([(staff.id, 0), (conversation.id, 2)])
        );
        assert_eq!(
            counts(member_unreads),
            HashMap::from([(staff.id, 0), (conversation.id, 0)])
        );
    }

    #[tokio::test]
    async fn a_hidden_channel_is_not_found_and_its_events_reach_only_its_viewers() {
        use mellow_protocol::{OverwriteKind, SetPermissionOverwriteRequest};

        let fixture = fixture().await;
        let staff = create_text_channel(&fixture, "staff").await;
        let [mut owner_events, mut member_events] = live_sessions(&fixture);
        fixture
            .guilds
            .set_permission_overwrite(
                fixture.owner,
                staff.id,
                fixture.guild.id,
                SetPermissionOverwriteRequest {
                    kind: OverwriteKind::Role,
                    allow: Permissions::empty(),
                    deny: Permissions::VIEW_CHANNEL,
                },
            )
            .await
            .unwrap();
        let member_after_hiding = event_types(&mut member_events);
        event_types(&mut owner_events);

        fixture
            .messages
            .send(fixture.owner, staff.id, text("staff only"), NOW)
            .await
            .unwrap();
        let member_sends = fixture
            .messages
            .send(fixture.member, staff.id, text("let me in"), NOW)
            .await;
        let member_reads = fixture
            .messages
            .list_messages(fixture.member, staff.id, MessageHistoryQuery::default())
            .await;
        let member_typing = fixture
            .messages
            .start_typing(fixture.member, staff.id)
            .await;
        let member_snapshot = fixture
            .guilds
            .get_guild(fixture.member, fixture.guild.id)
            .await
            .unwrap();
        let owner_snapshot = fixture
            .guilds
            .get_guild(fixture.owner, fixture.guild.id)
            .await
            .unwrap();
        fixture
            .messages
            .send(fixture.owner, fixture.general, text("public"), NOW)
            .await
            .unwrap();
        fixture.database.close().await;

        assert_eq!(member_after_hiding, ["GUILD_CREATE"], "a fresh snapshot");
        assert_eq!(
            event_types(&mut owner_events),
            ["MESSAGE_CREATE", "MESSAGE_CREATE"]
        );
        assert_eq!(
            event_types(&mut member_events),
            ["MESSAGE_CREATE"],
            "only the public message"
        );
        for refused in [
            member_sends.map(|_| ()),
            member_reads.map(|_| ()),
            member_typing,
        ] {
            assert!(
                matches!(refused, Err(MessageError::Guild(GuildError::NotFound))),
                "{refused:?}"
            );
        }
        assert!(
            member_snapshot
                .channels
                .iter()
                .all(|channel| channel.id != staff.id)
        );
        assert!(
            owner_snapshot
                .channels
                .iter()
                .any(|channel| channel.id == staff.id)
        );
    }

    #[tokio::test]
    async fn only_moderators_deleting_others_messages_are_audited() {
        use mellow_protocol::{AuditAction, AuditLogQuery};

        let fixture = fixture().await;
        let own = fixture
            .messages
            .send(fixture.member, fixture.general, text("mine"), NOW)
            .await
            .unwrap();
        let moderated = fixture
            .messages
            .send(fixture.member, fixture.general, text("rule breaking"), NOW)
            .await
            .unwrap();
        fixture
            .messages
            .delete(fixture.member, fixture.general, own.id)
            .await
            .unwrap();
        fixture
            .messages
            .delete(fixture.owner, fixture.general, moderated.id)
            .await
            .unwrap();
        let entries = fixture
            .guilds
            .list_audit_log(fixture.owner, fixture.guild.id, AuditLogQuery::default())
            .await
            .unwrap();
        fixture.database.close().await;
        let deletes: Vec<_> = entries
            .iter()
            .filter(|entry| entry.action == AuditAction::MessageDelete)
            .collect();
        assert_eq!(
            deletes.len(),
            1,
            "an author deleting their own message is not moderation"
        );
        assert_eq!(
            (
                deletes[0].actor_id,
                deletes[0].target_id,
                deletes[0].context_id
            ),
            (
                Some(fixture.owner),
                Some(fixture.member),
                Some(fixture.general)
            )
        );
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn concurrent_sends_commit_and_reach_gateways_in_id_order() {
        const CONCURRENT_SENDS: u64 = 32;
        let fixture = fixture().await;
        let (session, mut events) = fixture
            .events
            .register_session(fixture.owner, [0; 32], 1)
            .unwrap();
        fixture
            .events
            .activate_session(session, &[fixture.guild.id]);
        while events.try_recv().is_ok() {}

        let sends = (0..CONCURRENT_SENDS).map(|index| {
            fixture
                .messages
                .send(fixture.member, fixture.general, text("race"), NOW + index)
        });
        for sent in futures_util::future::join_all(sends).await {
            sent.unwrap();
        }
        let history = fixture
            .messages
            .list_messages(
                fixture.owner,
                fixture.general,
                MessageHistoryQuery {
                    limit: Some(100),
                    ..Default::default()
                },
            )
            .await
            .unwrap();
        fixture.database.close().await;

        let mut published_ids = Vec::new();
        while let Ok(event) = events.try_recv() {
            let event: serde_json::Value = serde_json::from_str(&event.payload_json).unwrap();
            published_ids.push(event["data"]["id"].as_str().unwrap().to_owned());
        }
        let stored_ids: Vec<String> = history
            .iter()
            .map(|message| message.id.to_string())
            .collect();
        assert_eq!(published_ids, stored_ids);
    }

    #[tokio::test]
    async fn replies_must_target_the_same_channel_and_nonces_are_echoed() {
        let fixture = fixture().await;
        let other_channel = fixture
            .guilds
            .create_channel(
                fixture.owner,
                fixture.guild.id,
                mellow_protocol::CreateChannelRequest {
                    kind: ChannelKind::Text,
                    name: "other".into(),
                    topic: String::new(),
                    parent_id: None,
                    user_limit: None,
                },
                NOW,
            )
            .await
            .unwrap();
        let original = fixture
            .messages
            .send(fixture.owner, fixture.general, text("question"), NOW)
            .await
            .unwrap();
        let reply = fixture
            .messages
            .send(
                fixture.member,
                fixture.general,
                SendMessageRequest {
                    content: "answer".into(),
                    reply_to_id: Some(original.id),
                    nonce: Some("outbox-1".into()),
                    attachment_ids: Vec::new(),
                    forwarded_from: None,
                    poll: None,
                    checklist: None,
                    progress_bar: None,
                    role_menu: None,
                },
                NOW,
            )
            .await
            .unwrap();
        let cross_channel_reply = fixture
            .messages
            .send(
                fixture.member,
                other_channel.id,
                SendMessageRequest {
                    content: "x".into(),
                    reply_to_id: Some(original.id),
                    nonce: None,
                    attachment_ids: Vec::new(),
                    forwarded_from: None,
                    poll: None,
                    checklist: None,
                    progress_bar: None,
                    role_menu: None,
                },
                NOW,
            )
            .await;
        fixture.database.close().await;

        assert_eq!(reply.reply_to_id, Some(original.id));
        assert_eq!(reply.nonce.as_deref(), Some("outbox-1"));
        assert!(matches!(
            cross_channel_reply,
            Err(MessageError::InvalidInput(
                MessageRuleViolation::ReplyTarget
            ))
        ));
    }

    #[tokio::test]
    async fn a_repeated_nonce_returns_the_first_message_without_a_new_event() {
        let fixture = fixture().await;
        let (session, mut events) = fixture
            .events
            .register_session(fixture.owner, [0; 32], 1)
            .unwrap();
        fixture
            .events
            .activate_session(session, &[fixture.guild.id]);
        while events.try_recv().is_ok() {}
        let with_nonce = |content: &str| SendMessageRequest {
            content: content.into(),
            reply_to_id: None,
            nonce: Some("outbox-1".into()),
            attachment_ids: Vec::new(),
            forwarded_from: None,
            poll: None,
            checklist: None,
            progress_bar: None,
            role_menu: None,
        };

        let first = fixture
            .messages
            .send(fixture.member, fixture.general, with_nonce("hello"), NOW)
            .await
            .unwrap();
        let retry = fixture
            .messages
            .send(
                fixture.member,
                fixture.general,
                with_nonce("changed"),
                NOW + 1,
            )
            .await
            .unwrap();
        let other_author = fixture
            .messages
            .send(fixture.owner, fixture.general, with_nonce("hello"), NOW + 2)
            .await
            .unwrap();
        let mut published_events = 0;
        while events.try_recv().is_ok() {
            published_events += 1;
        }
        let history = fixture
            .messages
            .list_messages(
                fixture.owner,
                fixture.general,
                MessageHistoryQuery::default(),
            )
            .await
            .unwrap();
        fixture.database.close().await;

        assert_eq!(retry, first);
        assert_eq!(retry.content, "hello");
        assert_eq!(retry.nonce.as_deref(), Some("outbox-1"));
        assert_ne!(
            other_author.id, first.id,
            "nonces are scoped to their author"
        );
        assert_eq!(published_events, 2, "a retry publishes nothing");
        assert_eq!(history.len(), 2);
        assert!(
            history.iter().all(|message| message.nonce.is_none()),
            "history never carries nonces"
        );
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn concurrent_retries_with_one_nonce_create_one_message() {
        let fixture = fixture().await;
        let retry = || {
            fixture.messages.send(
                fixture.member,
                fixture.general,
                SendMessageRequest {
                    content: "once".into(),
                    reply_to_id: None,
                    nonce: Some("outbox-2".into()),
                    attachment_ids: Vec::new(),
                    forwarded_from: None,
                    poll: None,
                    checklist: None,
                    progress_bar: None,
                    role_menu: None,
                },
                NOW,
            )
        };
        let (first, second) = futures_util::future::join(retry(), retry()).await;
        let history = fixture
            .messages
            .list_messages(
                fixture.owner,
                fixture.general,
                MessageHistoryQuery::default(),
            )
            .await
            .unwrap();
        fixture.database.close().await;

        assert_eq!(first.unwrap().id, second.unwrap().id);
        assert_eq!(history.len(), 1);
    }

    #[tokio::test]
    async fn a_nonce_is_free_again_once_its_message_is_deleted() {
        let fixture = fixture().await;
        let with_nonce = || SendMessageRequest {
            content: "hello".into(),
            reply_to_id: None,
            nonce: Some("outbox-3".into()),
            attachment_ids: Vec::new(),
            forwarded_from: None,
            poll: None,
            checklist: None,
            progress_bar: None,
            role_menu: None,
        };
        let first = fixture
            .messages
            .send(fixture.member, fixture.general, with_nonce(), NOW)
            .await
            .unwrap();
        fixture
            .messages
            .delete(fixture.member, fixture.general, first.id)
            .await
            .unwrap();
        let after_deletion = fixture
            .messages
            .send(fixture.member, fixture.general, with_nonce(), NOW + 1)
            .await
            .unwrap();
        fixture.database.close().await;

        assert_ne!(after_deletion.id, first.id);
    }

    #[tokio::test]
    async fn only_authors_edit_and_authors_or_moderators_delete() {
        let fixture = fixture().await;
        let by_member = fixture
            .messages
            .send(fixture.member, fixture.general, text("typo"), NOW)
            .await
            .unwrap();
        let by_owner = fixture
            .messages
            .send(fixture.owner, fixture.general, text("rules"), NOW)
            .await
            .unwrap();
        let edit = |content: &str| EditMessageRequest {
            content: content.into(),
        };

        let edited = fixture
            .messages
            .edit(
                fixture.member,
                fixture.general,
                by_member.id,
                edit("fixed"),
                NOW + 5,
            )
            .await
            .unwrap();
        let owner_edits_member = fixture
            .messages
            .edit(
                fixture.owner,
                fixture.general,
                by_member.id,
                edit("hijack"),
                NOW,
            )
            .await;
        let member_deletes_owner = fixture
            .messages
            .delete(fixture.member, fixture.general, by_owner.id)
            .await;
        // The owner has MANAGE_MESSAGES (all permissions).
        fixture
            .messages
            .delete(fixture.owner, fixture.general, by_member.id)
            .await
            .unwrap();
        let history = fixture
            .messages
            .list_messages(
                fixture.owner,
                fixture.general,
                MessageHistoryQuery::default(),
            )
            .await
            .unwrap();
        fixture.database.close().await;

        assert_eq!(edited.content, "fixed");
        assert_eq!(edited.edited_at_unix_milliseconds, Some(NOW + 5));
        assert!(matches!(
            owner_edits_member,
            Err(MessageError::Guild(GuildError::MissingPermissions))
        ));
        assert!(matches!(
            member_deletes_owner,
            Err(MessageError::Guild(GuildError::MissingPermissions))
        ));
        assert_eq!(history.len(), 1);
        assert_eq!(history[0].id, by_owner.id);
    }

    #[tokio::test]
    async fn outsiders_categories_and_foreign_messages_are_refused() {
        let fixture = fixture().await;
        let category = fixture.guild.channels[0].id;
        let message = fixture
            .messages
            .send(fixture.owner, fixture.general, text("hello"), NOW)
            .await
            .unwrap();

        let outsider_sends = fixture
            .messages
            .send(fixture.outsider, fixture.general, text("hi"), NOW)
            .await;
        let outsider_reads = fixture
            .messages
            .list_messages(
                fixture.outsider,
                fixture.general,
                MessageHistoryQuery::default(),
            )
            .await;
        let into_category = fixture
            .messages
            .send(fixture.owner, category, text("hi"), NOW)
            .await;
        let both_cursors = fixture
            .messages
            .list_messages(
                fixture.owner,
                fixture.general,
                MessageHistoryQuery {
                    before: Some(message.id),
                    after: Some(message.id),
                    limit: None,
                },
            )
            .await;
        let unknown_message = fixture
            .messages
            .edit(
                fixture.owner,
                fixture.general,
                Snowflake::from_raw(u64::MAX),
                EditMessageRequest {
                    content: "x".into(),
                },
                NOW,
            )
            .await;
        fixture.database.close().await;

        assert!(matches!(
            outsider_sends,
            Err(MessageError::Guild(GuildError::NotFound))
        ));
        assert!(matches!(
            outsider_reads,
            Err(MessageError::Guild(GuildError::NotFound))
        ));
        assert!(matches!(
            into_category,
            Err(MessageError::InvalidInput(
                MessageRuleViolation::NotATextChannel
            ))
        ));
        assert!(matches!(
            both_cursors,
            Err(MessageError::InvalidInput(
                MessageRuleViolation::HistoryQuery
            ))
        ));
        assert!(matches!(
            unknown_message,
            Err(MessageError::MessageNotFound)
        ));
    }

    #[tokio::test]
    async fn read_state_only_moves_forward_and_disappears_after_leaving() {
        let fixture = fixture().await;
        let first = fixture
            .messages
            .send(fixture.owner, fixture.general, text("1"), NOW)
            .await
            .unwrap();
        let second = fixture
            .messages
            .send(fixture.owner, fixture.general, text("2"), NOW)
            .await
            .unwrap();
        let acknowledge = |id| AcknowledgeRequest {
            last_read_message_id: id,
        };

        fixture
            .messages
            .acknowledge_read_state(fixture.member, fixture.general, acknowledge(second.id))
            .await
            .unwrap();
        fixture
            .messages
            .acknowledge_read_state(fixture.member, fixture.general, acknowledge(first.id))
            .await
            .unwrap();
        let states = fixture
            .messages
            .list_my_read_states(fixture.member)
            .await
            .unwrap();
        fixture
            .guilds
            .leave_guild(fixture.member, fixture.guild.id)
            .await
            .unwrap();
        let after_leaving = fixture
            .messages
            .list_my_read_states(fixture.member)
            .await
            .unwrap();
        fixture.database.close().await;

        assert_eq!(
            states,
            [ReadState {
                channel_id: fixture.general,
                last_read_message_id: second.id
            }]
        );
        assert_eq!(after_leaving, Vec::new());
    }

    fn open_with(recipient_id: Snowflake) -> mellow_protocol::OpenDirectMessageRequest {
        mellow_protocol::OpenDirectMessageRequest { recipient_id }
    }

    #[tokio::test]
    async fn conversations_open_once_per_pair_and_only_with_someone_from_a_shared_guild() {
        let fixture = fixture().await;
        let opened = fixture
            .messages
            .open_direct_message(fixture.member, open_with(fixture.owner), NOW)
            .await
            .unwrap();
        let reopened_by_the_other = fixture
            .messages
            .open_direct_message(fixture.owner, open_with(fixture.member), NOW + 1)
            .await
            .unwrap();
        let with_a_stranger = fixture
            .messages
            .open_direct_message(fixture.member, open_with(fixture.outsider), NOW)
            .await;
        let with_oneself = fixture
            .messages
            .open_direct_message(fixture.member, open_with(fixture.member), NOW)
            .await;
        fixture.database.close().await;

        assert_eq!(opened.id, reopened_by_the_other.id);
        assert_eq!(opened.recipients[0].id, fixture.owner);
        assert_eq!(reopened_by_the_other.recipients[0].id, fixture.member);
        assert!(matches!(
            with_a_stranger,
            Err(MessageError::Guild(GuildError::NotFound))
        ));
        assert!(matches!(
            with_oneself,
            Err(MessageError::Guild(GuildError::InvalidInput(_)))
        ));
    }

    #[tokio::test]
    async fn only_participants_read_and_write_a_conversation() {
        let fixture = fixture().await;
        let conversation = fixture
            .messages
            .open_direct_message(fixture.member, open_with(fixture.owner), NOW)
            .await
            .unwrap();
        let sent = fixture
            .messages
            .send(fixture.member, conversation.id, text("hello"), NOW)
            .await
            .unwrap();
        let read_by_recipient = fixture
            .messages
            .list_messages(
                fixture.owner,
                conversation.id,
                MessageHistoryQuery::default(),
            )
            .await
            .unwrap();
        let read_by_outsider = fixture
            .messages
            .list_messages(
                fixture.outsider,
                conversation.id,
                MessageHistoryQuery::default(),
            )
            .await;
        let sent_by_outsider = fixture
            .messages
            .send(fixture.outsider, conversation.id, text("hi"), NOW)
            .await;
        let deleted_by_recipient = fixture
            .messages
            .delete(fixture.owner, conversation.id, sent.id)
            .await;
        fixture.database.close().await;

        assert_eq!(read_by_recipient.len(), 1);
        assert!(matches!(
            read_by_outsider,
            Err(MessageError::Guild(GuildError::NotFound))
        ));
        assert!(matches!(
            sent_by_outsider,
            Err(MessageError::Guild(GuildError::NotFound))
        ));
        assert!(
            matches!(
                deleted_by_recipient,
                Err(MessageError::Guild(GuildError::MissingPermissions))
            ),
            "no one moderates a conversation"
        );
    }

    #[tokio::test]
    async fn the_recipient_hears_of_a_conversation_with_its_first_message_only() {
        let fixture = fixture().await;
        let conversation = fixture
            .messages
            .open_direct_message(fixture.member, open_with(fixture.owner), NOW)
            .await
            .unwrap();
        let listed_while_empty = fixture
            .messages
            .list_direct_message_channels(fixture.owner)
            .await
            .unwrap();
        let (key, mut owner_events) = fixture
            .events
            .register_session(fixture.owner, [0; 32], 1)
            .unwrap();
        fixture.events.activate_session(key, &[fixture.guild.id]);
        while owner_events.try_recv().is_ok() {}
        for index in 0..2 {
            fixture
                .messages
                .send(fixture.member, conversation.id, text("hello"), NOW + index)
                .await
                .unwrap();
        }
        let listed_after_messages = fixture
            .messages
            .list_direct_message_channels(fixture.owner)
            .await
            .unwrap();
        let read_states = fixture
            .messages
            .list_my_read_states(fixture.owner)
            .await
            .unwrap();
        fixture.database.close().await;

        assert_eq!(listed_while_empty, Vec::new());
        assert_eq!(
            event_types(&mut owner_events),
            [
                "DIRECT_MESSAGE_CHANNEL_CREATE",
                "MESSAGE_CREATE",
                "MESSAGE_CREATE"
            ]
        );
        assert_eq!(listed_after_messages.len(), 1);
        assert_eq!(listed_after_messages[0].recipients[0].id, fixture.member);
        assert!(listed_after_messages[0].last_message_id.is_some());
        assert!(read_states.is_empty(), "nothing acknowledged yet");
    }

    #[tokio::test]
    async fn a_participant_who_shares_no_guild_any_more_can_read_but_not_write() {
        let fixture = fixture().await;
        let conversation = fixture
            .messages
            .open_direct_message(fixture.member, open_with(fixture.owner), NOW)
            .await
            .unwrap();
        let own = fixture
            .messages
            .send(fixture.member, conversation.id, text("hello"), NOW)
            .await
            .unwrap();
        fixture
            .guilds
            .leave_guild(fixture.member, fixture.guild.id)
            .await
            .unwrap();
        let send = fixture
            .messages
            .send(
                fixture.member,
                conversation.id,
                text("still there?"),
                NOW + 1,
            )
            .await;
        let edit = fixture
            .messages
            .edit(
                fixture.member,
                conversation.id,
                own.id,
                EditMessageRequest {
                    content: "edited".into(),
                },
                NOW + 1,
            )
            .await;
        let typing = fixture
            .messages
            .start_typing(fixture.member, conversation.id)
            .await;
        let read = fixture
            .messages
            .list_messages(
                fixture.member,
                conversation.id,
                MessageHistoryQuery::default(),
            )
            .await;
        let delete_own = fixture
            .messages
            .delete(fixture.member, conversation.id, own.id)
            .await;
        fixture.database.close().await;

        for refused in [send.map(|_| ()), edit.map(|_| ()), typing] {
            assert!(matches!(
                refused,
                Err(MessageError::Guild(GuildError::MissingPermissions))
            ));
        }
        assert_eq!(read.unwrap().len(), 1);
        assert!(delete_own.is_ok());
    }

    #[tokio::test]
    async fn outsiders_and_guild_routes_never_reach_a_conversation() {
        let fixture = fixture().await;
        let conversation = fixture
            .messages
            .open_direct_message(fixture.member, open_with(fixture.owner), NOW)
            .await
            .unwrap();
        let sent = fixture
            .messages
            .send(fixture.member, conversation.id, text("hello"), NOW)
            .await
            .unwrap();
        let outsider = fixture.outsider;
        let attempts = [
            fixture
                .messages
                .edit(
                    outsider,
                    conversation.id,
                    sent.id,
                    EditMessageRequest {
                        content: "x".into(),
                    },
                    NOW,
                )
                .await
                .map(|_| ()),
            fixture
                .messages
                .start_typing(outsider, conversation.id)
                .await,
            fixture
                .messages
                .acknowledge_read_state(
                    outsider,
                    conversation.id,
                    AcknowledgeRequest {
                        last_read_message_id: sent.id,
                    },
                )
                .await,
            fixture
                .messages
                .delete(outsider, conversation.id, sent.id)
                .await,
        ];
        let renamed_as_a_guild_channel = fixture
            .guilds
            .update_channel(
                fixture.owner,
                conversation.id,
                mellow_protocol::UpdateChannelRequest::default(),
            )
            .await;
        let deleted_as_a_guild_channel = fixture
            .guilds
            .delete_channel(fixture.owner, conversation.id)
            .await;
        fixture.database.close().await;

        for attempt in attempts {
            assert!(matches!(
                attempt,
                Err(MessageError::Guild(GuildError::NotFound))
            ));
        }
        assert!(matches!(
            renamed_as_a_guild_channel,
            Err(GuildError::NotFound)
        ));
        assert!(matches!(
            deleted_as_a_guild_channel,
            Err(GuildError::NotFound)
        ));
    }

    #[tokio::test]
    async fn typing_in_an_empty_conversation_reaches_no_one() {
        let fixture = fixture().await;
        let conversation = fixture
            .messages
            .open_direct_message(fixture.member, open_with(fixture.owner), NOW)
            .await
            .unwrap();
        let (key, mut owner_events) = fixture
            .events
            .register_session(fixture.owner, [0; 32], 1)
            .unwrap();
        fixture.events.activate_session(key, &[fixture.guild.id]);
        while owner_events.try_recv().is_ok() {}
        fixture
            .messages
            .start_typing(fixture.member, conversation.id)
            .await
            .unwrap();
        fixture.database.close().await;

        assert_eq!(event_types(&mut owner_events), Vec::<String>::new());
    }

    fn summaries(message: &Message) -> Vec<(String, u32, bool)> {
        message
            .reactions
            .iter()
            .map(|reaction| (reaction.emoji.clone(), reaction.count, reaction.me))
            .collect()
    }

    async fn history(fixture: &Fixture, viewer: Snowflake, channel: Snowflake) -> Vec<Message> {
        fixture
            .messages
            .list_messages(viewer, channel, MessageHistoryQuery::default())
            .await
            .unwrap()
    }

    fn poll_request(allows_multiple_answers: bool) -> SendMessageRequest {
        SendMessageRequest {
            poll: Some(mellow_protocol::NewPoll {
                question: "Lunch?".into(),
                answers: vec!["Pizza".into(), "Soup".into(), "Salad".into()],
                allows_multiple_answers,
                duration_hours: 1,
            }),
            ..text("")
        }
    }

    #[tokio::test]
    #[allow(clippy::too_many_lines)] // One scenario: create, vote, move, end, refuse.
    async fn polls_are_created_with_their_permission_voted_on_until_they_end() {
        use mellow_protocol::{OverwriteKind, SetPermissionOverwriteRequest};

        const HOUR: u64 = 60 * 60 * 1_000;
        let fixture = fixture().await;
        let (messages, owner, member, general) = (
            &fixture.messages,
            fixture.owner,
            fixture.member,
            fixture.general,
        );
        let (key, mut owner_events) = fixture.events.register_session(owner, [0; 32], 1).unwrap();
        fixture.events.activate_session(key, &[fixture.guild.id]);
        let single = messages
            .send(owner, general, poll_request(false), NOW)
            .await
            .unwrap();
        let multiple = messages
            .send(member, general, poll_request(true), NOW)
            .await
            .unwrap();
        let with_text = messages
            .send(
                owner,
                general,
                SendMessageRequest {
                    content: "and words".into(),
                    ..poll_request(false)
                },
                NOW,
            )
            .await;
        let with_long_nonce = messages
            .send(
                owner,
                general,
                SendMessageRequest {
                    nonce: Some("n".repeat(65)),
                    ..poll_request(false)
                },
                NOW,
            )
            .await;
        let conversation = messages
            .open_direct_message(member, open_with(owner), NOW)
            .await
            .unwrap();
        let in_conversation = messages
            .send(member, conversation.id, poll_request(false), NOW)
            .await
            .unwrap();
        messages
            .add_poll_vote(owner, conversation.id, in_conversation.id, 1, NOW)
            .await
            .unwrap();
        while owner_events.try_recv().is_ok() {}
        let vote = |user, message: Snowflake, answer, now| {
            messages.add_poll_vote(user, general, message, answer, now)
        };
        vote(member, single.id, 1, NOW).await.unwrap();
        vote(member, single.id, 2, NOW).await.unwrap();
        vote(owner, single.id, 2, NOW).await.unwrap();
        vote(owner, multiple.id, 1, NOW).await.unwrap();
        vote(owner, multiple.id, 3, NOW).await.unwrap();
        vote(owner, multiple.id, 3, NOW).await.unwrap();
        let no_such_answer = vote(owner, multiple.id, 9, NOW).await;
        let vote_events = event_types(&mut owner_events);
        messages
            .remove_poll_vote(owner, general, multiple.id, 1, NOW)
            .await
            .unwrap();
        let member_view = history(&fixture, member, general).await;
        let owner_view = history(&fixture, owner, general).await;
        let edit = messages
            .edit(
                owner,
                general,
                single.id,
                EditMessageRequest {
                    content: "changed".into(),
                },
                NOW,
            )
            .await;
        let lounge = create_text_channel(&fixture, "lounge").await;
        let forward = messages
            .send(owner, lounge.id, forward_of(general, single.id), NOW)
            .await;
        let ended_by_other = messages.end_poll(member, general, single.id, NOW).await;
        while owner_events.try_recv().is_ok() {}
        messages
            .end_poll(owner, general, single.id, NOW)
            .await
            .unwrap();
        let end_event: serde_json::Value =
            serde_json::from_str(&owner_events.try_recv().unwrap().payload_json).unwrap();
        let after_end = vote(member, single.id, 3, NOW).await;
        let after_expiry = vote(owner, multiple.id, 2, NOW + HOUR).await;
        fixture
            .guilds
            .set_permission_overwrite(
                owner,
                general,
                fixture.guild.id,
                SetPermissionOverwriteRequest {
                    kind: OverwriteKind::Role,
                    allow: Permissions::empty(),
                    deny: Permissions::SEND_POLLS,
                },
            )
            .await
            .unwrap();
        let without_permission = messages
            .send(member, general, poll_request(false), NOW)
            .await;
        let final_view = history(&fixture, member, general).await;
        fixture.database.close().await;

        let poll_of = |view: &[Message], id: Snowflake| {
            view.iter()
                .find(|message| message.id == id)
                .and_then(|message| message.poll.clone())
                .unwrap()
        };
        let counts = |poll: &mellow_protocol::Poll| {
            poll.answers
                .iter()
                .map(|answer| (answer.vote_count, answer.me_voted))
                .collect::<Vec<_>>()
        };
        let created = single.poll.clone().unwrap();
        assert_eq!(single.content, "");
        assert_eq!(created.question, "Lunch?");
        assert_eq!(created.expires_at_unix_milliseconds, NOW + HOUR);
        assert!(matches!(
            with_text,
            Err(MessageError::InvalidInput(MessageRuleViolation::Poll))
        ));
        assert!(
            matches!(
                with_long_nonce,
                Err(MessageError::InvalidInput(MessageRuleViolation::Nonce))
            ),
            "a poll's nonce is checked like any other"
        );
        assert!(in_conversation.poll.is_some(), "participants create polls");
        assert_eq!(end_event["t"], "MESSAGE_UPDATE");
        assert_eq!(end_event["data"]["poll"]["ended_at_unix_milliseconds"], NOW);
        assert_eq!(end_event["data"]["poll"]["answers"][1]["vote_count"], 2);
        assert_eq!(
            vote_events,
            [
                "MESSAGE_POLL_VOTE_ADD",
                "MESSAGE_POLL_VOTE_REMOVE",
                "MESSAGE_POLL_VOTE_ADD",
                "MESSAGE_POLL_VOTE_ADD",
                "MESSAGE_POLL_VOTE_ADD",
                "MESSAGE_POLL_VOTE_ADD",
            ],
            "a single-choice vote moves; voting again sends nothing"
        );
        assert!(matches!(no_such_answer, Err(MessageError::MessageNotFound)));
        assert_eq!(
            counts(&poll_of(&member_view, single.id)),
            [(0, false), (2, true), (0, false)]
        );
        assert_eq!(
            counts(&poll_of(&owner_view, multiple.id)),
            [(0, false), (0, false), (1, true)]
        );
        assert!(matches!(
            edit,
            Err(MessageError::InvalidInput(MessageRuleViolation::PollChange))
        ));
        assert!(matches!(
            forward,
            Err(MessageError::InvalidInput(MessageRuleViolation::PollChange))
        ));
        assert!(matches!(
            ended_by_other,
            Err(MessageError::Guild(GuildError::MissingPermissions))
        ));
        for refused in [after_end, after_expiry] {
            assert!(matches!(
                refused,
                Err(MessageError::InvalidInput(MessageRuleViolation::PollEnded))
            ));
        }
        assert!(matches!(
            without_permission,
            Err(MessageError::Guild(GuildError::MissingPermissions))
        ));
        assert_eq!(
            poll_of(&final_view, single.id).ended_at_unix_milliseconds,
            Some(NOW)
        );
    }

    fn checklist_request(items: &[&str]) -> SendMessageRequest {
        SendMessageRequest {
            checklist: Some(mellow_protocol::NewChecklist {
                title: "Release".into(),
                items: items.iter().map(|item| (*item).to_owned()).collect(),
            }),
            ..text("")
        }
    }

    fn progress_bar_request(value: u32, maximum: u32) -> SendMessageRequest {
        SendMessageRequest {
            progress_bar: Some(mellow_protocol::NewProgressBar {
                label: "Migration".into(),
                value,
                maximum,
            }),
            ..text("")
        }
    }

    #[tokio::test]
    #[allow(clippy::too_many_lines)] // One scenario: create, tick, edit, refuse.
    async fn checklists_are_ticked_by_writers_and_edited_by_their_author_or_moderators() {
        use mellow_protocol::{
            ChecklistItemRequest, MAXIMUM_CHECKLIST_ITEMS, OverwriteKind,
            SetPermissionOverwriteRequest,
        };

        let fixture = fixture().await;
        let (messages, owner, member, general) = (
            &fixture.messages,
            fixture.owner,
            fixture.member,
            fixture.general,
        );
        let (key, mut owner_events) = fixture.events.register_session(owner, [0; 32], 1).unwrap();
        fixture.events.activate_session(key, &[fixture.guild.id]);
        let checklist = messages
            .send(member, general, checklist_request(&["Tag", "Build"]), NOW)
            .await
            .unwrap();
        let owners = messages
            .send(owner, general, checklist_request(&["Mine"]), NOW)
            .await
            .unwrap();
        let with_text = messages
            .send(
                member,
                general,
                SendMessageRequest {
                    content: "and words".into(),
                    ..checklist_request(&["a"])
                },
                NOW,
            )
            .await;
        let with_long_nonce = messages
            .send(
                member,
                general,
                SendMessageRequest {
                    nonce: Some("n".repeat(65)),
                    ..checklist_request(&["a"])
                },
                NOW,
            )
            .await;
        let conversation = messages
            .open_direct_message(member, open_with(owner), NOW)
            .await
            .unwrap();
        let in_conversation = messages
            .send(member, conversation.id, checklist_request(&["a"]), NOW)
            .await
            .unwrap();
        while owner_events.try_recv().is_ok() {}
        let tick = |user, item, is_ticked, now| {
            messages.tick_checklist_item(user, general, checklist.id, item, is_ticked, now)
        };
        let item = |text: &str| ChecklistItemRequest { text: text.into() };
        tick(owner, 1, true, NOW).await.unwrap();
        // Ticking a ticked item again keeps the first tick and sends nothing.
        tick(member, 1, true, NOW + 1).await.unwrap();
        tick(member, 2, true, NOW + 2).await.unwrap();
        tick(member, 2, false, NOW + 3).await.unwrap();
        let no_such_item = tick(member, 9, true, NOW).await;
        messages
            .add_checklist_item(owner, general, checklist.id, &item(" Deploy "))
            .await
            .unwrap();
        messages
            .rename_checklist_item(member, general, checklist.id, 2, &item("Build it"))
            .await
            .unwrap();
        let after_removal = messages
            .remove_checklist_item(member, general, checklist.id, 3)
            .await
            .unwrap();
        let checklist_events = event_types(&mut owner_events);
        let added_by_other = messages
            .add_checklist_item(member, general, owners.id, &item("theirs"))
            .await;
        let last_item = messages
            .remove_checklist_item(owner, general, owners.id, 1)
            .await;
        for index in 1..MAXIMUM_CHECKLIST_ITEMS {
            messages
                .add_checklist_item(owner, general, owners.id, &item(&index.to_string()))
                .await
                .unwrap();
        }
        let past_the_maximum = messages
            .add_checklist_item(owner, general, owners.id, &item("one more"))
            .await;
        let view = history(&fixture, member, general).await;
        let edit = messages
            .edit(
                member,
                general,
                checklist.id,
                EditMessageRequest {
                    content: "changed".into(),
                },
                NOW,
            )
            .await;
        let lounge = create_text_channel(&fixture, "lounge").await;
        let forward = messages
            .send(owner, lounge.id, forward_of(general, checklist.id), NOW)
            .await;
        fixture
            .guilds
            .set_permission_overwrite(
                owner,
                general,
                fixture.guild.id,
                SetPermissionOverwriteRequest {
                    kind: OverwriteKind::Role,
                    allow: Permissions::empty(),
                    deny: Permissions::SEND_CHECKLISTS | Permissions::SEND_MESSAGES,
                },
            )
            .await
            .unwrap();
        let without_permission = messages
            .send(member, general, checklist_request(&["a"]), NOW)
            .await;
        let tick_without_writing = tick(member, 1, false, NOW).await;
        fixture.database.close().await;

        let created = checklist.checklist.clone().unwrap();
        assert_eq!(checklist.content, "");
        assert_eq!(created.revision, 0);
        assert_eq!(
            created
                .items
                .iter()
                .map(|item| (item.id, item.text.as_str(), item.checked))
                .collect::<Vec<_>>(),
            [(1, "Tag", None), (2, "Build", None)]
        );
        assert!(matches!(
            with_text,
            Err(MessageError::InvalidInput(MessageRuleViolation::Checklist))
        ));
        assert!(
            matches!(
                with_long_nonce,
                Err(MessageError::InvalidInput(MessageRuleViolation::Nonce))
            ),
            "a checklist's nonce is checked like any other"
        );
        assert!(
            in_conversation.checklist.is_some(),
            "participants send them"
        );
        assert_eq!(
            checklist_events, ["MESSAGE_CHECKLIST_UPDATE"; 6],
            "two ticks, an untick, an add, a rename and a removal; ticking again sends nothing"
        );
        assert!(matches!(no_such_item, Err(MessageError::MessageNotFound)));
        assert_eq!(after_removal.revision, 6);
        let stored = view
            .iter()
            .find(|message| message.id == checklist.id)
            .and_then(|message| message.checklist.clone())
            .unwrap();
        assert_eq!(stored, after_removal, "history shows the last change");
        assert_eq!(
            stored
                .items
                .iter()
                .map(|item| (item.id, item.text.as_str(), item.checked))
                .collect::<Vec<_>>(),
            [
                (
                    1,
                    "Tag",
                    Some(mellow_protocol::ChecklistTick {
                        user_id: owner,
                        at_unix_milliseconds: NOW
                    })
                ),
                (2, "Build it", None)
            ]
        );
        assert!(matches!(
            added_by_other,
            Err(MessageError::Guild(GuildError::MissingPermissions))
        ));
        for refused in [last_item, past_the_maximum] {
            assert!(matches!(
                refused,
                Err(MessageError::InvalidInput(MessageRuleViolation::Checklist))
            ));
        }
        for refused in [edit.map(|_| ()), forward.map(|_| ())] {
            assert!(matches!(
                refused,
                Err(MessageError::InvalidInput(
                    MessageRuleViolation::TrackerChange
                ))
            ));
        }
        assert!(matches!(
            without_permission,
            Err(MessageError::Guild(GuildError::MissingPermissions))
        ));
        assert!(matches!(
            tick_without_writing,
            Err(MessageError::Guild(GuildError::MissingPermissions))
        ));
    }

    #[tokio::test]
    #[allow(clippy::too_many_lines)] // One scenario: remove, add, replay, pin.
    async fn checklist_items_keep_their_ids_and_trackers_ride_along_on_pins_and_nonce_replays() {
        use mellow_protocol::ChecklistItemRequest;

        let fixture = fixture().await;
        let (messages, owner, member, general) = (
            &fixture.messages,
            fixture.owner,
            fixture.member,
            fixture.general,
        );
        let with_nonce = |nonce: &str, request: SendMessageRequest| SendMessageRequest {
            nonce: Some(nonce.into()),
            ..request
        };
        let checklist = messages
            .send(
                member,
                general,
                with_nonce("checklist-1", checklist_request(&["Tag", "Build", "Ship"])),
                NOW,
            )
            .await
            .unwrap();
        let bar = messages
            .send(
                member,
                general,
                with_nonce("bar-1", progress_bar_request(1, 4)),
                NOW,
            )
            .await
            .unwrap();
        messages
            .remove_checklist_item(member, general, checklist.id, 3)
            .await
            .unwrap();
        let after_add = messages
            .add_checklist_item(
                member,
                general,
                checklist.id,
                &ChecklistItemRequest {
                    text: "Deploy".into(),
                },
            )
            .await
            .unwrap();
        let tick_of_removed = messages
            .tick_checklist_item(member, general, checklist.id, 3, true, NOW)
            .await;
        let checklist_replay = messages
            .send(
                member,
                general,
                with_nonce("checklist-1", checklist_request(&["Other"])),
                NOW + 1,
            )
            .await
            .unwrap();
        let bar_replay = messages
            .send(
                member,
                general,
                with_nonce("bar-1", progress_bar_request(2, 4)),
                NOW + 1,
            )
            .await
            .unwrap();
        let [_owner_events, mut member_events] = live_sessions(&fixture);
        for message in [&checklist, &bar] {
            messages
                .pin(owner, general, message.id, NOW + 2)
                .await
                .unwrap();
        }
        let pin_updates: Vec<serde_json::Value> =
            std::iter::from_fn(|| member_events.try_recv().ok())
                .map(|event| serde_json::from_str(&event.payload_json).unwrap())
                .collect();
        let pins = messages.list_pins(member, general).await.unwrap();
        fixture.database.close().await;

        assert_eq!(
            after_add
                .items
                .iter()
                .map(|item| (item.id, item.text.as_str()))
                .collect::<Vec<_>>(),
            [(1, "Tag"), (2, "Build"), (4, "Deploy")],
            "a removed item's id is never given again"
        );
        assert!(matches!(
            tick_of_removed,
            Err(MessageError::MessageNotFound)
        ));
        assert_eq!(checklist_replay.id, checklist.id);
        assert_eq!(checklist_replay.checklist, Some(after_add.clone()));
        assert_eq!(bar_replay.id, bar.id);
        assert_eq!(bar_replay.progress_bar, bar.progress_bar);
        assert_eq!(pin_updates.len(), 2);
        assert_eq!(pin_updates[0]["t"], "MESSAGE_UPDATE");
        assert_eq!(pin_updates[0]["data"]["checklist"]["items"][2]["id"], 4);
        assert_eq!(pin_updates[1]["data"]["progress_bar"]["value"], 1);
        assert!(
            pins.iter()
                .any(|pinned| pinned.checklist == Some(after_add.clone()))
        );
        assert!(
            pins.iter()
                .any(|pinned| pinned.progress_bar == bar.progress_bar)
        );
    }

    #[tokio::test]
    async fn progress_bars_are_updated_by_their_author_or_moderators() {
        let fixture = fixture().await;
        let (messages, owner, member, general) = (
            &fixture.messages,
            fixture.owner,
            fixture.member,
            fixture.general,
        );
        let (key, mut owner_events) = fixture.events.register_session(owner, [0; 32], 1).unwrap();
        fixture.events.activate_session(key, &[fixture.guild.id]);
        let members = messages
            .send(member, general, progress_bar_request(3, 5), NOW)
            .await
            .unwrap();
        let owners = messages
            .send(owner, general, progress_bar_request(10, 100), NOW)
            .await
            .unwrap();
        let past_maximum = messages
            .send(member, general, progress_bar_request(6, 5), NOW)
            .await;
        let both = messages
            .send(
                member,
                general,
                SendMessageRequest {
                    checklist: checklist_request(&["a"]).checklist,
                    ..progress_bar_request(1, 2)
                },
                NOW,
            )
            .await;
        while owner_events.try_recv().is_ok() {}
        let update = |value| mellow_protocol::NewProgressBar {
            label: "Migration".into(),
            value,
            maximum: 5,
        };
        messages
            .update_progress_bar(member, general, members.id, &update(4))
            .await
            .unwrap();
        let by_moderator = messages
            .update_progress_bar(owner, general, members.id, &update(5))
            .await
            .unwrap();
        let events = event_types(&mut owner_events);
        let by_other = messages
            .update_progress_bar(member, general, owners.id, &update(1))
            .await;
        let invalid = messages
            .update_progress_bar(member, general, members.id, &update(9))
            .await;
        let view = history(&fixture, member, general).await;
        fixture.database.close().await;

        assert_eq!(
            members
                .progress_bar
                .as_ref()
                .map(|bar| (bar.value, bar.maximum, bar.revision)),
            Some((3, 5, 0))
        );
        for refused in [past_maximum, both] {
            assert!(matches!(
                refused,
                Err(MessageError::InvalidInput(
                    MessageRuleViolation::ProgressBar | MessageRuleViolation::Checklist
                ))
            ));
        }
        assert_eq!(events, ["MESSAGE_PROGRESS_BAR_UPDATE"; 2]);
        assert_eq!((by_moderator.value, by_moderator.revision), (5, 2));
        assert!(matches!(
            by_other,
            Err(MessageError::Guild(GuildError::MissingPermissions))
        ));
        assert!(matches!(
            invalid,
            Err(MessageError::InvalidInput(
                MessageRuleViolation::ProgressBar
            ))
        ));
        assert_eq!(
            view.iter()
                .find(|message| message.id == members.id)
                .and_then(|message| message.progress_bar.clone()),
            Some(by_moderator)
        );
    }

    #[tokio::test]
    async fn reactions_are_idempotent_counted_per_emoji_and_seen_with_me() {
        use mellow_protocol::ReactionUsersQuery;

        let fixture = fixture().await;
        let message = fixture
            .messages
            .send(fixture.owner, fixture.general, text("vote"), NOW)
            .await
            .unwrap();
        let [mut owner_events, mut member_events] = live_sessions(&fixture);
        let react = |user, emoji: &'static str| {
            fixture
                .messages
                .add_reaction(user, fixture.general, message.id, emoji)
        };
        react(fixture.member, "👍").await.unwrap();
        react(fixture.member, "👍").await.unwrap();
        react(fixture.owner, "👍").await.unwrap();
        react(fixture.owner, "❤️").await.unwrap();
        let seen_by_member = history(&fixture, fixture.member, fixture.general).await;
        let seen_by_owner = history(&fixture, fixture.owner, fixture.general).await;
        let users = fixture
            .messages
            .list_reacting_users(
                fixture.member,
                fixture.general,
                message.id,
                "👍",
                ReactionUsersQuery::default(),
            )
            .await
            .unwrap();
        let second_page = fixture
            .messages
            .list_reacting_users(
                fixture.member,
                fixture.general,
                message.id,
                "👍",
                ReactionUsersQuery {
                    after: Some(users[0].id),
                    limit: Some(1),
                },
            )
            .await
            .unwrap();
        let events_after_adding = event_types(&mut member_events);
        fixture
            .messages
            .remove_own_reaction(fixture.member, fixture.general, message.id, "👍")
            .await
            .unwrap();
        fixture
            .messages
            .remove_own_reaction(fixture.member, fixture.general, message.id, "👍")
            .await
            .unwrap();
        let after_removal = history(&fixture, fixture.member, fixture.general).await;
        fixture.database.close().await;

        assert_eq!(
            events_after_adding,
            [
                "MESSAGE_REACTION_ADD",
                "MESSAGE_REACTION_ADD",
                "MESSAGE_REACTION_ADD"
            ],
            "reacting twice with one emoji sends one event"
        );
        assert_eq!(
            summaries(&seen_by_member[0]),
            [("👍".to_owned(), 2, true), ("❤".to_owned(), 1, false)]
        );
        assert_eq!(
            summaries(&seen_by_owner[0]),
            [("👍".to_owned(), 2, true), ("❤".to_owned(), 1, true)]
        );
        let mut both = vec![fixture.owner, fixture.member];
        both.sort();
        assert_eq!(
            users.iter().map(|user| user.id).collect::<Vec<_>>(),
            both,
            "by ascending id"
        );
        assert_eq!(second_page.len(), 1);
        assert_eq!(second_page[0].id, both[1]);
        assert_eq!(
            summaries(&after_removal[0]),
            [("👍".to_owned(), 1, false), ("❤".to_owned(), 1, false)]
        );
        assert_eq!(
            event_types(&mut owner_events),
            [
                "MESSAGE_REACTION_ADD",
                "MESSAGE_REACTION_ADD",
                "MESSAGE_REACTION_ADD",
                "MESSAGE_REACTION_REMOVE"
            ],
            "removing a missing reaction sends nothing"
        );
    }

    #[tokio::test]
    async fn edits_answer_with_reactions_but_publish_none_and_text_is_no_emoji() {
        let fixture = fixture().await;
        let message = fixture
            .messages
            .send(fixture.owner, fixture.general, text("vote"), NOW)
            .await
            .unwrap();
        fixture
            .messages
            .add_reaction(fixture.member, fixture.general, message.id, "👍")
            .await
            .unwrap();
        let [_owner_events, mut member_events] = live_sessions(&fixture);
        let edited = fixture
            .messages
            .edit(
                fixture.owner,
                fixture.general,
                message.id,
                EditMessageRequest {
                    content: "vote!".into(),
                },
                NOW + 1,
            )
            .await
            .unwrap();
        let invalid = fixture
            .messages
            .add_reaction(fixture.member, fixture.general, message.id, "lol")
            .await;
        fixture.database.close().await;

        let event: serde_json::Value =
            serde_json::from_str(&member_events.try_recv().unwrap().payload_json).unwrap();
        assert_eq!(event["t"], "MESSAGE_UPDATE");
        assert!(event["data"].get("reactions").is_none(), "{event}");
        assert_eq!(summaries(&edited), [("👍".to_owned(), 1, false)]);
        assert!(matches!(
            invalid,
            Err(MessageError::InvalidInput(
                MessageRuleViolation::ReactionEmoji
            ))
        ));
    }

    #[tokio::test]
    async fn a_message_holds_at_most_twenty_distinct_emoji() {
        use crate::domain::message_rules::MAXIMUM_DISTINCT_EMOJI_PER_MESSAGE;

        let fixture = fixture().await;
        let message = fixture
            .messages
            .send(fixture.owner, fixture.general, text("react"), NOW)
            .await
            .unwrap();
        let emoji: Vec<String> = (0..=MAXIMUM_DISTINCT_EMOJI_PER_MESSAGE)
            .map(|index| char::from_u32(0x1F600 + index).unwrap().to_string())
            .collect();
        let mut outcomes = Vec::new();
        for one in &emoji {
            outcomes.push(
                fixture
                    .messages
                    .add_reaction(fixture.owner, fixture.general, message.id, one)
                    .await,
            );
        }
        let joining = fixture
            .messages
            .add_reaction(fixture.member, fixture.general, message.id, &emoji[0])
            .await;
        fixture.database.close().await;

        let (last, allowed) = outcomes.split_last().unwrap();
        assert!(allowed.iter().all(Result::is_ok));
        assert!(
            matches!(last, Err(MessageError::Guild(GuildError::LimitReached(_)))),
            "{last:?}"
        );
        assert!(
            joining.is_ok(),
            "joining an existing emoji is still possible"
        );
    }

    #[tokio::test]
    async fn without_add_reactions_members_only_join_existing_ones() {
        use mellow_protocol::{OverwriteKind, SetPermissionOverwriteRequest};

        let fixture = fixture().await;
        fixture
            .guilds
            .set_permission_overwrite(
                fixture.owner,
                fixture.general,
                fixture.guild.id,
                SetPermissionOverwriteRequest {
                    kind: OverwriteKind::Role,
                    allow: Permissions::empty(),
                    deny: Permissions::ADD_REACTIONS,
                },
            )
            .await
            .unwrap();
        let message = fixture
            .messages
            .send(fixture.owner, fixture.general, text("hi"), NOW)
            .await
            .unwrap();
        let new_emoji = fixture
            .messages
            .add_reaction(fixture.member, fixture.general, message.id, "👍")
            .await;
        fixture
            .messages
            .add_reaction(fixture.owner, fixture.general, message.id, "👍")
            .await
            .unwrap();
        let joined = fixture
            .messages
            .add_reaction(fixture.member, fixture.general, message.id, "👍")
            .await;
        let removed = fixture
            .messages
            .remove_own_reaction(fixture.member, fixture.general, message.id, "👍")
            .await;
        let outsider = fixture
            .messages
            .add_reaction(fixture.outsider, fixture.general, message.id, "👍")
            .await;
        let unknown_message = fixture
            .messages
            .add_reaction(
                fixture.member,
                fixture.general,
                Snowflake::from_raw(1),
                "👍",
            )
            .await;
        fixture.database.close().await;

        assert!(
            matches!(
                new_emoji,
                Err(MessageError::Guild(GuildError::MissingPermissions))
            ),
            "{new_emoji:?}"
        );
        assert!(joined.is_ok() && removed.is_ok());
        assert!(matches!(
            outsider,
            Err(MessageError::Guild(GuildError::NotFound))
        ));
        assert!(matches!(
            unknown_message,
            Err(MessageError::MessageNotFound)
        ));
    }

    #[tokio::test]
    async fn reactions_in_a_hidden_channel_are_not_found_and_reach_only_its_viewers() {
        use mellow_protocol::{OverwriteKind, SetPermissionOverwriteRequest};

        let fixture = fixture().await;
        let staff = create_text_channel(&fixture, "staff").await;
        fixture
            .guilds
            .set_permission_overwrite(
                fixture.owner,
                staff.id,
                fixture.guild.id,
                SetPermissionOverwriteRequest {
                    kind: OverwriteKind::Role,
                    allow: Permissions::empty(),
                    deny: Permissions::VIEW_CHANNEL,
                },
            )
            .await
            .unwrap();
        let secret = fixture
            .messages
            .send(fixture.owner, staff.id, text("staff only"), NOW)
            .await
            .unwrap();
        let [mut owner_events, mut member_events] = live_sessions(&fixture);
        fixture
            .messages
            .add_reaction(fixture.owner, staff.id, secret.id, "👀")
            .await
            .unwrap();
        let member_reacts = fixture
            .messages
            .add_reaction(fixture.member, staff.id, secret.id, "👀")
            .await;
        let member_lists = fixture
            .messages
            .list_reacting_users(
                fixture.member,
                staff.id,
                secret.id,
                "👀",
                mellow_protocol::ReactionUsersQuery::default(),
            )
            .await;
        let member_pins = fixture.messages.list_pins(fixture.member, staff.id).await;
        fixture.database.close().await;

        assert_eq!(event_types(&mut owner_events), ["MESSAGE_REACTION_ADD"]);
        assert_eq!(event_types(&mut member_events), Vec::<String>::new());
        for refused in [
            member_reacts,
            member_lists.map(|_| ()),
            member_pins.map(|_| ()),
        ] {
            assert!(
                matches!(refused, Err(MessageError::Guild(GuildError::NotFound))),
                "{refused:?}"
            );
        }
    }

    #[tokio::test]
    async fn moderators_pin_newest_first_and_each_change_is_audited() {
        use mellow_protocol::{AuditAction, AuditLogQuery};

        let fixture = fixture().await;
        let mut sent = Vec::new();
        for index in 0..3 {
            sent.push(
                fixture
                    .messages
                    .send(fixture.member, fixture.general, text("note"), NOW + index)
                    .await
                    .unwrap(),
            );
        }
        let [_owner_events, mut member_events] = live_sessions(&fixture);
        for (offset, message) in (10..).zip(&sent) {
            fixture
                .messages
                .pin(fixture.owner, fixture.general, message.id, NOW + offset)
                .await
                .unwrap();
        }
        // Pinning again and unpinning what is not pinned change nothing.
        fixture
            .messages
            .pin(fixture.owner, fixture.general, sent[0].id, NOW + 20)
            .await
            .unwrap();
        fixture
            .messages
            .unpin(fixture.owner, fixture.general, sent[1].id)
            .await
            .unwrap();
        fixture
            .messages
            .unpin(fixture.owner, fixture.general, sent[1].id)
            .await
            .unwrap();
        let pins = fixture
            .messages
            .list_pins(fixture.member, fixture.general)
            .await
            .unwrap();
        let in_history = history(&fixture, fixture.member, fixture.general).await;
        let entries = fixture
            .guilds
            .list_audit_log(fixture.owner, fixture.guild.id, AuditLogQuery::default())
            .await
            .unwrap();
        let member_received: Vec<_> = std::iter::from_fn(|| member_events.try_recv().ok())
            .map(|event| serde_json::from_str::<serde_json::Value>(&event.payload_json).unwrap())
            .map(|event| format!("{} {}", event["t"], event["data"]["pinned"]))
            .collect();
        fixture.database.close().await;

        assert_eq!(
            pins.iter().map(|message| message.id).collect::<Vec<_>>(),
            [sent[2].id, sent[0].id],
            "the most recently pinned first"
        );
        assert!(pins.iter().all(|message| message.pinned));
        assert_eq!(
            in_history
                .iter()
                .map(|message| message.pinned)
                .collect::<Vec<_>>(),
            [true, false, true]
        );
        let (pinned, unpinned) = ("\"MESSAGE_UPDATE\" true", "\"MESSAGE_UPDATE\" false");
        assert_eq!(member_received, [pinned, pinned, pinned, unpinned]);
        let pin_entries: Vec<_> = entries
            .iter()
            .filter(|entry| {
                matches!(
                    entry.action,
                    AuditAction::MessagePin | AuditAction::MessageUnpin
                )
            })
            .map(|entry| {
                (
                    entry.action,
                    entry.actor_id,
                    entry.target_id,
                    entry.context_id,
                )
            })
            .collect();
        let owner = Some(fixture.owner);
        let general = Some(fixture.general);
        assert_eq!(
            pin_entries,
            [
                (AuditAction::MessageUnpin, owner, Some(sent[1].id), general),
                (AuditAction::MessagePin, owner, Some(sent[2].id), general),
                (AuditAction::MessagePin, owner, Some(sent[1].id), general),
                (AuditAction::MessagePin, owner, Some(sent[0].id), general),
            ],
            "newest first, one entry per change"
        );
    }

    #[tokio::test]
    async fn members_without_manage_messages_neither_pin_nor_unpin() {
        let fixture = fixture().await;
        let message = fixture
            .messages
            .send(fixture.member, fixture.general, text("mine"), NOW)
            .await
            .unwrap();
        let pinned = fixture
            .messages
            .pin(fixture.member, fixture.general, message.id, NOW)
            .await;
        fixture
            .messages
            .pin(fixture.owner, fixture.general, message.id, NOW)
            .await
            .unwrap();
        let unpinned = fixture
            .messages
            .unpin(fixture.member, fixture.general, message.id)
            .await;
        fixture.database.close().await;

        for refused in [pinned, unpinned] {
            assert!(
                matches!(
                    refused,
                    Err(MessageError::Guild(GuildError::MissingPermissions))
                ),
                "even for their own message: {refused:?}"
            );
        }
    }

    #[tokio::test]
    async fn a_channel_holds_at_most_fifty_pins() {
        use crate::domain::message_rules::MAXIMUM_PINS_PER_CHANNEL;

        let fixture = fixture().await;
        let mut outcomes = Vec::new();
        for index in 0..=u64::from(MAXIMUM_PINS_PER_CHANNEL) {
            let message = fixture
                .messages
                .send(fixture.owner, fixture.general, text("pin me"), NOW + index)
                .await
                .unwrap();
            outcomes.push(
                fixture
                    .messages
                    .pin(fixture.owner, fixture.general, message.id, NOW + index)
                    .await,
            );
        }
        let pins = fixture
            .messages
            .list_pins(fixture.owner, fixture.general)
            .await
            .unwrap();
        fixture.database.close().await;

        let (last, allowed) = outcomes.split_last().unwrap();
        assert!(allowed.iter().all(Result::is_ok));
        assert!(
            matches!(last, Err(MessageError::Guild(GuildError::LimitReached(_)))),
            "{last:?}"
        );
        assert_eq!(
            pins.len(),
            usize::try_from(MAXIMUM_PINS_PER_CHANNEL).unwrap()
        );
    }

    #[tokio::test]
    async fn participants_react_and_pin_in_a_conversation_without_audit() {
        use mellow_protocol::{AuditAction, AuditLogQuery};

        let fixture = fixture().await;
        let conversation = fixture
            .messages
            .open_direct_message(fixture.member, open_with(fixture.owner), NOW)
            .await
            .unwrap();
        let message = fixture
            .messages
            .send(fixture.member, conversation.id, text("hello"), NOW)
            .await
            .unwrap();
        let [mut owner_events, _member_events] = live_sessions(&fixture);
        fixture
            .messages
            .add_reaction(fixture.owner, conversation.id, message.id, "👋")
            .await
            .unwrap();
        fixture
            .messages
            .pin(fixture.owner, conversation.id, message.id, NOW)
            .await
            .unwrap();
        let outsider_reacts = fixture
            .messages
            .add_reaction(fixture.outsider, conversation.id, message.id, "👋")
            .await;
        let outsider_pins = fixture
            .messages
            .pin(fixture.outsider, conversation.id, message.id, NOW)
            .await;
        let pins = fixture
            .messages
            .list_pins(fixture.member, conversation.id)
            .await
            .unwrap();
        let entries = fixture
            .guilds
            .list_audit_log(fixture.owner, fixture.guild.id, AuditLogQuery::default())
            .await
            .unwrap();
        let mut reaction_event = None;
        while let Ok(event) = owner_events.try_recv() {
            let event: serde_json::Value = serde_json::from_str(&event.payload_json).unwrap();
            if event["t"] == "MESSAGE_REACTION_ADD" {
                reaction_event = Some(event["data"].clone());
            }
        }
        fixture.database.close().await;

        assert_eq!(
            reaction_event.unwrap(),
            serde_json::json!({
                "channel_id": conversation.id.to_string(),
                "message_id": message.id.to_string(),
                "user_id": fixture.owner.to_string(),
                "emoji": "👋",
            }),
            "no guild_id in a conversation"
        );
        for refused in [outsider_reacts, outsider_pins] {
            assert!(
                matches!(refused, Err(MessageError::Guild(GuildError::NotFound))),
                "{refused:?}"
            );
        }
        assert_eq!(pins.len(), 1);
        assert_eq!(summaries(&pins[0]), [("👋".to_owned(), 1, false)]);
        assert!(
            entries
                .iter()
                .all(|entry| entry.action != AuditAction::MessagePin),
            "conversations have no audit log"
        );
    }

    #[tokio::test]
    async fn an_emoji_with_or_without_its_variation_selector_is_one_reaction() {
        let fixture = fixture().await;
        let message = fixture
            .messages
            .send(fixture.owner, fixture.general, text("love"), NOW)
            .await
            .unwrap();
        let [_owner_events, mut member_events] = live_sessions(&fixture);
        fixture
            .messages
            .add_reaction(fixture.owner, fixture.general, message.id, "❤️")
            .await
            .unwrap();
        fixture
            .messages
            .add_reaction(fixture.member, fixture.general, message.id, "❤")
            .await
            .unwrap();
        fixture
            .messages
            .remove_own_reaction(fixture.owner, fixture.general, message.id, "❤")
            .await
            .unwrap();
        let seen = history(&fixture, fixture.member, fixture.general).await;
        let emoji_in_events: Vec<String> = std::iter::from_fn(|| member_events.try_recv().ok())
            .map(|event| serde_json::from_str::<serde_json::Value>(&event.payload_json).unwrap())
            .map(|event| event["data"]["emoji"].as_str().unwrap().to_owned())
            .collect();
        fixture.database.close().await;

        assert_eq!(summaries(&seen[0]), [("❤".to_owned(), 1, true)]);
        assert_eq!(
            emoji_in_events,
            ["❤", "❤", "❤"],
            "events carry the stored key"
        );
    }

    #[tokio::test]
    async fn without_the_history_a_message_and_a_missing_one_answer_alike() {
        use mellow_protocol::{OverwriteKind, SetPermissionOverwriteRequest};

        let fixture = fixture().await;
        let message = fixture
            .messages
            .send(fixture.owner, fixture.general, text("before you came"), NOW)
            .await
            .unwrap();
        fixture
            .messages
            .add_reaction(fixture.member, fixture.general, message.id, "👍")
            .await
            .unwrap();
        fixture
            .guilds
            .set_permission_overwrite(
                fixture.owner,
                fixture.general,
                fixture.member,
                SetPermissionOverwriteRequest {
                    kind: OverwriteKind::Member,
                    allow: Permissions::empty(),
                    deny: Permissions::READ_MESSAGE_HISTORY,
                },
            )
            .await
            .unwrap();
        let missing = Snowflake::from_raw(1);
        let mut attempts = Vec::new();
        for message_id in [message.id, missing] {
            attempts.push(
                fixture
                    .messages
                    .add_reaction(fixture.member, fixture.general, message_id, "👍")
                    .await,
            );
            attempts.push(
                fixture
                    .messages
                    .list_reacting_users(
                        fixture.member,
                        fixture.general,
                        message_id,
                        "👍",
                        mellow_protocol::ReactionUsersQuery::default(),
                    )
                    .await
                    .map(|_| ()),
            );
        }
        let removed_from_missing = fixture
            .messages
            .remove_own_reaction(fixture.member, fixture.general, missing, "👍")
            .await;
        let removed_own = fixture
            .messages
            .remove_own_reaction(fixture.member, fixture.general, message.id, "👍")
            .await;
        let seen = history(&fixture, fixture.owner, fixture.general).await;
        fixture.database.close().await;

        for attempt in attempts {
            assert!(
                matches!(attempt, Err(MessageError::MessageNotFound)),
                "{attempt:?}"
            );
        }
        assert!(removed_from_missing.is_ok(), "{removed_from_missing:?}");
        assert!(
            removed_own.is_ok(),
            "taking one's own back needs no history"
        );
        assert_eq!(summaries(&seen[0]), Vec::new());
    }

    #[tokio::test]
    async fn moderators_remove_others_reactions_by_user_emoji_or_all_and_are_audited() {
        use mellow_protocol::{AuditAction, AuditLogQuery};

        let fixture = fixture().await;
        let message = fixture
            .messages
            .send(fixture.member, fixture.general, text("spam magnet"), NOW)
            .await
            .unwrap();
        for (user, emoji) in [
            (fixture.member, "👍"),
            (fixture.member, "🍕"),
            (fixture.owner, "🍕"),
            (fixture.member, "🎉"),
        ] {
            fixture
                .messages
                .add_reaction(user, fixture.general, message.id, emoji)
                .await
                .unwrap();
        }
        let [_owner_events, mut member_events] = live_sessions(&fixture);
        let remove = |actor, removal| {
            fixture
                .messages
                .remove_reactions(actor, fixture.general, message.id, removal)
        };
        let member_refused = remove(fixture.member, ReactionRemoval::Emoji("🍕".into())).await;
        remove(
            fixture.owner,
            ReactionRemoval::User {
                user_id: fixture.member,
                emoji: "👍".into(),
            },
        )
        .await
        .unwrap();
        remove(fixture.owner, ReactionRemoval::Emoji("🍕".into()))
            .await
            .unwrap();
        let after_emoji = history(&fixture, fixture.owner, fixture.general).await;
        remove(fixture.owner, ReactionRemoval::All).await.unwrap();
        // Nothing left: no event and no audit entry.
        remove(fixture.owner, ReactionRemoval::All).await.unwrap();
        let after_all = history(&fixture, fixture.owner, fixture.general).await;
        let entries = fixture
            .guilds
            .list_audit_log(fixture.owner, fixture.guild.id, AuditLogQuery::default())
            .await
            .unwrap();
        fixture.database.close().await;

        assert!(
            matches!(
                member_refused,
                Err(MessageError::Guild(GuildError::MissingPermissions))
            ),
            "{member_refused:?}"
        );
        assert_eq!(summaries(&after_emoji[0]), [("🎉".to_owned(), 1, false)]);
        assert_eq!(summaries(&after_all[0]), Vec::new());
        assert_eq!(
            event_types(&mut member_events),
            [
                "MESSAGE_REACTION_REMOVE",
                "MESSAGE_REACTION_REMOVE_EMOJI",
                "MESSAGE_REACTION_REMOVE_ALL"
            ]
        );
        let removals: Vec<_> = entries
            .iter()
            .filter(|entry| entry.action == AuditAction::MessageReactionRemove)
            .map(|entry| (entry.actor_id, entry.target_id, entry.context_id))
            .collect();
        assert_eq!(
            removals,
            [(Some(fixture.owner), Some(message.id), Some(fixture.general)); 3]
        );
    }

    #[tokio::test]
    async fn no_one_removes_others_reactions_in_a_conversation() {
        let fixture = fixture().await;
        let conversation = fixture
            .messages
            .open_direct_message(fixture.member, open_with(fixture.owner), NOW)
            .await
            .unwrap();
        let message = fixture
            .messages
            .send(fixture.member, conversation.id, text("hi"), NOW)
            .await
            .unwrap();
        fixture
            .messages
            .add_reaction(fixture.member, conversation.id, message.id, "👋")
            .await
            .unwrap();
        let removed_by_other = fixture
            .messages
            .remove_reactions(
                fixture.owner,
                conversation.id,
                message.id,
                ReactionRemoval::All,
            )
            .await;
        let removed_by_self = fixture
            .messages
            .remove_reactions(
                fixture.member,
                conversation.id,
                message.id,
                ReactionRemoval::User {
                    user_id: fixture.member,
                    emoji: "👋".into(),
                },
            )
            .await;
        let seen = history(&fixture, fixture.owner, conversation.id).await;
        fixture.database.close().await;

        assert!(
            matches!(
                removed_by_other,
                Err(MessageError::Guild(GuildError::MissingPermissions))
            ),
            "{removed_by_other:?}"
        );
        assert!(removed_by_self.is_ok(), "one's own reaction, by user id");
        assert_eq!(summaries(&seen[0]), Vec::new());
    }

    #[tokio::test]
    async fn a_pin_event_carries_the_message_as_its_author_left_it() {
        let fixture = fixture().await;
        let message = fixture
            .messages
            .send(fixture.member, fixture.general, text("pin me"), NOW)
            .await
            .unwrap();
        let [_owner_events, mut member_events] = live_sessions(&fixture);
        fixture
            .messages
            .pin(fixture.owner, fixture.general, message.id, NOW + 1)
            .await
            .unwrap();
        fixture.database.close().await;

        let event: serde_json::Value =
            serde_json::from_str(&member_events.try_recv().unwrap().payload_json).unwrap();
        let mut expected = serde_json::to_value(&message).unwrap();
        expected["pinned"] = serde_json::json!(true);
        assert_eq!(event["t"], "MESSAGE_UPDATE");
        assert_eq!(
            event["data"], expected,
            "author, attachments and content read before the write"
        );
    }
}

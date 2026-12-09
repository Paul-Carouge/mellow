//! Message history, sending, editing, deleting, reactions, pins and read states. All require a
//! signed-in user.

use std::time::Instant;

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use mellow_protocol::{
    AcknowledgeRequest, Checklist, ChecklistItemRequest, CreateGroupConversationRequest,
    DirectMessageChannel, EditMessageRequest, MemberRoles, Message, MessageHistoryQuery,
    MessageSearchQuery, MessageSearchResults, NewProgressBar, NewRoleMenu,
    OpenDirectMessageRequest, ProgressBar, PublicUser, PurgeMessagesRequest, PurgeMessagesResult,
    ReactionUsersQuery, ReadState, RoleMenu, SendMessageRequest, Snowflake,
    UpdateGroupConversationRequest,
};

use crate::domain::clock::now_unix_milliseconds;
use crate::domain::messages::ReactionRemoval;
use crate::http::AppState;
use crate::http::api_error::{ApiError, ApiJson, ApiPath, ApiQuery};
use crate::http::authentication::AuthenticatedUser;
use crate::http::rate_limit::{
    DIRECT_MESSAGE_OPENS_PER_USER, DIRECT_MESSAGE_OPENS_PER_USER_PER_DAY,
    GROUP_CONVERSATION_WRITES_PER_USER, MESSAGE_PURGE_PREVIEWS_PER_USER, MESSAGE_PURGES_PER_USER,
    MESSAGE_SEARCHES_PER_USER, MESSAGE_WRITES_PER_USER, MESSAGE_WRITES_PER_USER_PER_HOUR,
    MESSAGES_PER_CHANNEL, REACTION_WRITES_PER_CHANNEL, REACTION_WRITES_PER_USER,
    REACTION_WRITES_PER_USER_PER_HOUR, READ_STATE_WRITES_PER_USER, TYPING_INDICATORS_PER_USER,
};

/// Opening a conversation and creating a group share these budgets (burst and daily).
fn limit_conversation_opens(state: &AppState, user_id: Snowflake) -> Result<(), ApiError> {
    let now = Instant::now();
    let within_burst = state.rate_limiter.record_event(
        &format!("direct-message-open:{user_id}"),
        DIRECT_MESSAGE_OPENS_PER_USER,
        now,
    );
    let within_day = state.rate_limiter.record_event(
        &format!("direct-message-open-day:{user_id}"),
        DIRECT_MESSAGE_OPENS_PER_USER_PER_DAY,
        now,
    );
    if within_burst && within_day {
        Ok(())
    } else {
        Err(ApiError::rate_limited())
    }
}

/// Send, edit and delete share the per-user budgets (burst and hourly).
fn limit_message_writes(state: &AppState, user_id: Snowflake) -> Result<(), ApiError> {
    let now = Instant::now();
    let within_burst = state.rate_limiter.record_event(
        &format!("message-write:{user_id}"),
        MESSAGE_WRITES_PER_USER,
        now,
    );
    let within_hour = state.rate_limiter.record_event(
        &format!("message-write-hour:{user_id}"),
        MESSAGE_WRITES_PER_USER_PER_HOUR,
        now,
    );
    if within_burst && within_hour {
        Ok(())
    } else {
        Err(ApiError::rate_limited())
    }
}

/// Adding and removing reactions share the per-user budgets (burst and hourly), then the
/// channel's.
fn limit_reaction_writes(
    state: &AppState,
    user_id: Snowflake,
    channel_id: Snowflake,
) -> Result<(), ApiError> {
    let now = Instant::now();
    let within_burst = state.rate_limiter.record_event(
        &format!("reaction-write:{user_id}"),
        REACTION_WRITES_PER_USER,
        now,
    );
    let within_hour = state.rate_limiter.record_event(
        &format!("reaction-write-hour:{user_id}"),
        REACTION_WRITES_PER_USER_PER_HOUR,
        now,
    );
    if !(within_burst && within_hour) {
        return Err(ApiError::rate_limited());
    }
    if state.rate_limiter.record_event(
        &format!("reaction-channel:{channel_id}"),
        REACTION_WRITES_PER_CHANNEL,
        now,
    ) {
        Ok(())
    } else {
        Err(ApiError::rate_limited())
    }
}

/// `PUT /api/v1/channels/{channel_id}/messages/{message_id}/reactions/{emoji}/@me`. The emoji is
/// percent-encoded in the path; the router decodes it.
pub(crate) async fn add_reaction(
    State(state): State<AppState>,
    AuthenticatedUser(user): AuthenticatedUser,
    ApiPath((channel_id, message_id, emoji)): ApiPath<(Snowflake, Snowflake, String)>,
) -> Result<StatusCode, ApiError> {
    limit_reaction_writes(&state, user.id, channel_id)?;
    state
        .messages
        .add_reaction(user.id, channel_id, message_id, &emoji)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// `DELETE /api/v1/channels/{channel_id}/messages/{message_id}/reactions/{emoji}/@me`.
pub(crate) async fn remove_own_reaction(
    State(state): State<AppState>,
    AuthenticatedUser(user): AuthenticatedUser,
    ApiPath((channel_id, message_id, emoji)): ApiPath<(Snowflake, Snowflake, String)>,
) -> Result<StatusCode, ApiError> {
    limit_reaction_writes(&state, user.id, channel_id)?;
    state
        .messages
        .remove_own_reaction(user.id, channel_id, message_id, &emoji)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// `DELETE /api/v1/channels/{channel_id}/messages/{message_id}/reactions/{emoji}/{user_id}`: a
/// moderator removes someone's reaction.
pub(crate) async fn remove_user_reaction(
    State(state): State<AppState>,
    AuthenticatedUser(user): AuthenticatedUser,
    ApiPath((channel_id, message_id, emoji, user_id)): ApiPath<(
        Snowflake,
        Snowflake,
        String,
        Snowflake,
    )>,
) -> Result<StatusCode, ApiError> {
    remove_reactions(
        &state,
        user.id,
        channel_id,
        message_id,
        ReactionRemoval::User { user_id, emoji },
    )
    .await
}

/// `DELETE /api/v1/channels/{channel_id}/messages/{message_id}/reactions/{emoji}`: a moderator
/// removes every reaction with this emoji.
pub(crate) async fn remove_emoji_reactions(
    State(state): State<AppState>,
    AuthenticatedUser(user): AuthenticatedUser,
    ApiPath((channel_id, message_id, emoji)): ApiPath<(Snowflake, Snowflake, String)>,
) -> Result<StatusCode, ApiError> {
    remove_reactions(
        &state,
        user.id,
        channel_id,
        message_id,
        ReactionRemoval::Emoji(emoji),
    )
    .await
}

/// `DELETE /api/v1/channels/{channel_id}/messages/{message_id}/reactions`: a moderator removes
/// every reaction of the message.
pub(crate) async fn remove_all_reactions(
    State(state): State<AppState>,
    AuthenticatedUser(user): AuthenticatedUser,
    ApiPath((channel_id, message_id)): ApiPath<(Snowflake, Snowflake)>,
) -> Result<StatusCode, ApiError> {
    remove_reactions(
        &state,
        user.id,
        channel_id,
        message_id,
        ReactionRemoval::All,
    )
    .await
}

async fn remove_reactions(
    state: &AppState,
    moderator_id: Snowflake,
    channel_id: Snowflake,
    message_id: Snowflake,
    removal: ReactionRemoval,
) -> Result<StatusCode, ApiError> {
    limit_reaction_writes(state, moderator_id, channel_id)?;
    state
        .messages
        .remove_reactions(moderator_id, channel_id, message_id, removal)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// `GET /api/v1/channels/{channel_id}/messages/{message_id}/reactions/{emoji}`.
pub(crate) async fn list_reacting_users(
    State(state): State<AppState>,
    AuthenticatedUser(user): AuthenticatedUser,
    ApiPath((channel_id, message_id, emoji)): ApiPath<(Snowflake, Snowflake, String)>,
    ApiQuery(query): ApiQuery<ReactionUsersQuery>,
) -> Result<Json<Vec<PublicUser>>, ApiError> {
    Ok(Json(
        state
            .messages
            .list_reacting_users(user.id, channel_id, message_id, &emoji, query)
            .await?,
    ))
}

/// `PUT /api/v1/channels/{channel_id}/messages/{message_id}/poll/answers/{answer_id}/votes/@me`
/// (ADR-0043). Shares the reactions' write budget.
pub(crate) async fn add_poll_vote(
    State(state): State<AppState>,
    AuthenticatedUser(user): AuthenticatedUser,
    ApiPath((channel_id, message_id, answer_id)): ApiPath<(Snowflake, Snowflake, u32)>,
) -> Result<StatusCode, ApiError> {
    limit_reaction_writes(&state, user.id, channel_id)?;
    state
        .messages
        .add_poll_vote(
            user.id,
            channel_id,
            message_id,
            answer_id,
            now_unix_milliseconds(),
        )
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// `DELETE /api/v1/channels/{channel_id}/messages/{message_id}/poll/answers/{answer_id}/votes/@me`.
pub(crate) async fn remove_poll_vote(
    State(state): State<AppState>,
    AuthenticatedUser(user): AuthenticatedUser,
    ApiPath((channel_id, message_id, answer_id)): ApiPath<(Snowflake, Snowflake, u32)>,
) -> Result<StatusCode, ApiError> {
    limit_reaction_writes(&state, user.id, channel_id)?;
    state
        .messages
        .remove_poll_vote(
            user.id,
            channel_id,
            message_id,
            answer_id,
            now_unix_milliseconds(),
        )
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// `GET /api/v1/channels/{channel_id}/messages/{message_id}/poll/answers/{answer_id}/voters`.
pub(crate) async fn list_poll_voters(
    State(state): State<AppState>,
    AuthenticatedUser(user): AuthenticatedUser,
    ApiPath((channel_id, message_id, answer_id)): ApiPath<(Snowflake, Snowflake, u32)>,
    ApiQuery(query): ApiQuery<ReactionUsersQuery>,
) -> Result<Json<Vec<PublicUser>>, ApiError> {
    Ok(Json(
        state
            .messages
            .list_poll_voters(user.id, channel_id, message_id, answer_id, query)
            .await?,
    ))
}

/// `POST /api/v1/channels/{channel_id}/messages/{message_id}/poll/end`: its author only.
pub(crate) async fn end_poll(
    State(state): State<AppState>,
    AuthenticatedUser(user): AuthenticatedUser,
    ApiPath((channel_id, message_id)): ApiPath<(Snowflake, Snowflake)>,
) -> Result<StatusCode, ApiError> {
    limit_reaction_writes(&state, user.id, channel_id)?;
    state
        .messages
        .end_poll(user.id, channel_id, message_id, now_unix_milliseconds())
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// `PUT …/messages/{message_id}/checklist/items/{item_id}/check` (ADR-0047): ticks the item.
/// Checklist writes share the reactions' write budget and answer the checklist as it is now.
pub(crate) async fn tick_checklist_item(
    State(state): State<AppState>,
    AuthenticatedUser(user): AuthenticatedUser,
    ApiPath((channel_id, message_id, item_id)): ApiPath<(Snowflake, Snowflake, u32)>,
) -> Result<Json<Checklist>, ApiError> {
    limit_reaction_writes(&state, user.id, channel_id)?;
    Ok(Json(
        state
            .messages
            .tick_checklist_item(
                user.id,
                channel_id,
                message_id,
                item_id,
                true,
                now_unix_milliseconds(),
            )
            .await?,
    ))
}

/// `DELETE …/messages/{message_id}/checklist/items/{item_id}/check`: unticks the item.
pub(crate) async fn untick_checklist_item(
    State(state): State<AppState>,
    AuthenticatedUser(user): AuthenticatedUser,
    ApiPath((channel_id, message_id, item_id)): ApiPath<(Snowflake, Snowflake, u32)>,
) -> Result<Json<Checklist>, ApiError> {
    limit_reaction_writes(&state, user.id, channel_id)?;
    Ok(Json(
        state
            .messages
            .tick_checklist_item(
                user.id,
                channel_id,
                message_id,
                item_id,
                false,
                now_unix_milliseconds(),
            )
            .await?,
    ))
}

/// `POST …/messages/{message_id}/checklist/items`: adds an item at the end.
pub(crate) async fn add_checklist_item(
    State(state): State<AppState>,
    AuthenticatedUser(user): AuthenticatedUser,
    ApiPath((channel_id, message_id)): ApiPath<(Snowflake, Snowflake)>,
    ApiJson(request): ApiJson<ChecklistItemRequest>,
) -> Result<Json<Checklist>, ApiError> {
    limit_reaction_writes(&state, user.id, channel_id)?;
    Ok(Json(
        state
            .messages
            .add_checklist_item(user.id, channel_id, message_id, &request)
            .await?,
    ))
}

/// `PATCH …/messages/{message_id}/checklist/items/{item_id}`: renames the item.
pub(crate) async fn rename_checklist_item(
    State(state): State<AppState>,
    AuthenticatedUser(user): AuthenticatedUser,
    ApiPath((channel_id, message_id, item_id)): ApiPath<(Snowflake, Snowflake, u32)>,
    ApiJson(request): ApiJson<ChecklistItemRequest>,
) -> Result<Json<Checklist>, ApiError> {
    limit_reaction_writes(&state, user.id, channel_id)?;
    Ok(Json(
        state
            .messages
            .rename_checklist_item(user.id, channel_id, message_id, item_id, &request)
            .await?,
    ))
}

/// `DELETE …/messages/{message_id}/checklist/items/{item_id}`: removes the item.
pub(crate) async fn remove_checklist_item(
    State(state): State<AppState>,
    AuthenticatedUser(user): AuthenticatedUser,
    ApiPath((channel_id, message_id, item_id)): ApiPath<(Snowflake, Snowflake, u32)>,
) -> Result<Json<Checklist>, ApiError> {
    limit_reaction_writes(&state, user.id, channel_id)?;
    Ok(Json(
        state
            .messages
            .remove_checklist_item(user.id, channel_id, message_id, item_id)
            .await?,
    ))
}

/// `PATCH …/messages/{message_id}/progress-bar` (ADR-0047): replaces its label and value.
pub(crate) async fn update_progress_bar(
    State(state): State<AppState>,
    AuthenticatedUser(user): AuthenticatedUser,
    ApiPath((channel_id, message_id)): ApiPath<(Snowflake, Snowflake)>,
    ApiJson(request): ApiJson<NewProgressBar>,
) -> Result<Json<ProgressBar>, ApiError> {
    limit_reaction_writes(&state, user.id, channel_id)?;
    Ok(Json(
        state
            .messages
            .update_progress_bar(user.id, channel_id, message_id, &request)
            .await?,
    ))
}

/// `PUT …/messages/{message_id}/role-menu` (ADR-0069): replaces the role menu. Role menu writes
/// share the reactions' write budget and answer the menu as it is now.
pub(crate) async fn replace_role_menu(
    State(state): State<AppState>,
    AuthenticatedUser(user): AuthenticatedUser,
    ApiPath((channel_id, message_id)): ApiPath<(Snowflake, Snowflake)>,
    ApiJson(request): ApiJson<NewRoleMenu>,
) -> Result<Json<RoleMenu>, ApiError> {
    limit_reaction_writes(&state, user.id, channel_id)?;
    Ok(Json(
        state
            .messages
            .replace_role_menu(user.id, channel_id, message_id, &request)
            .await?,
    ))
}

/// `PUT …/messages/{message_id}/role-menu/closed`: closes the menu.
pub(crate) async fn close_role_menu(
    State(state): State<AppState>,
    AuthenticatedUser(user): AuthenticatedUser,
    ApiPath((channel_id, message_id)): ApiPath<(Snowflake, Snowflake)>,
) -> Result<Json<RoleMenu>, ApiError> {
    limit_reaction_writes(&state, user.id, channel_id)?;
    Ok(Json(
        state
            .messages
            .set_role_menu_closed(user.id, channel_id, message_id, true)
            .await?,
    ))
}

/// `DELETE …/messages/{message_id}/role-menu/closed`: opens the menu again.
pub(crate) async fn open_role_menu(
    State(state): State<AppState>,
    AuthenticatedUser(user): AuthenticatedUser,
    ApiPath((channel_id, message_id)): ApiPath<(Snowflake, Snowflake)>,
) -> Result<Json<RoleMenu>, ApiError> {
    limit_reaction_writes(&state, user.id, channel_id)?;
    Ok(Json(
        state
            .messages
            .set_role_menu_closed(user.id, channel_id, message_id, false)
            .await?,
    ))
}

/// `PUT …/messages/{message_id}/role-menu/roles/{role_id}`: takes the role; answers the
/// member's roles afterwards.
pub(crate) async fn take_menu_role(
    State(state): State<AppState>,
    AuthenticatedUser(user): AuthenticatedUser,
    ApiPath((channel_id, message_id, role_id)): ApiPath<(Snowflake, Snowflake, Snowflake)>,
) -> Result<Json<MemberRoles>, ApiError> {
    limit_reaction_writes(&state, user.id, channel_id)?;
    Ok(Json(
        state
            .messages
            .choose_menu_role(user.id, channel_id, message_id, role_id, true)
            .await?,
    ))
}

/// `DELETE …/messages/{message_id}/role-menu/roles/{role_id}`: gives the role back.
pub(crate) async fn give_back_menu_role(
    State(state): State<AppState>,
    AuthenticatedUser(user): AuthenticatedUser,
    ApiPath((channel_id, message_id, role_id)): ApiPath<(Snowflake, Snowflake, Snowflake)>,
) -> Result<Json<MemberRoles>, ApiError> {
    limit_reaction_writes(&state, user.id, channel_id)?;
    Ok(Json(
        state
            .messages
            .choose_menu_role(user.id, channel_id, message_id, role_id, false)
            .await?,
    ))
}

/// `GET /api/v1/channels/{channel_id}/pins`.
pub(crate) async fn list_pins(
    State(state): State<AppState>,
    AuthenticatedUser(user): AuthenticatedUser,
    ApiPath(channel_id): ApiPath<Snowflake>,
) -> Result<Json<Vec<Message>>, ApiError> {
    Ok(Json(state.messages.list_pins(user.id, channel_id).await?))
}

/// `PUT /api/v1/channels/{channel_id}/pins/{message_id}`. Counts as a message write.
pub(crate) async fn pin_message(
    State(state): State<AppState>,
    AuthenticatedUser(user): AuthenticatedUser,
    ApiPath((channel_id, message_id)): ApiPath<(Snowflake, Snowflake)>,
) -> Result<StatusCode, ApiError> {
    limit_message_writes(&state, user.id)?;
    state
        .messages
        .pin(user.id, channel_id, message_id, now_unix_milliseconds())
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// `DELETE /api/v1/channels/{channel_id}/pins/{message_id}`. Counts as a message write.
pub(crate) async fn unpin_message(
    State(state): State<AppState>,
    AuthenticatedUser(user): AuthenticatedUser,
    ApiPath((channel_id, message_id)): ApiPath<(Snowflake, Snowflake)>,
) -> Result<StatusCode, ApiError> {
    limit_message_writes(&state, user.id)?;
    state
        .messages
        .unpin(user.id, channel_id, message_id)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// `POST /api/v1/users/@me/channels`: the conversation with that user, opened if needed.
pub(crate) async fn open_direct_message(
    State(state): State<AppState>,
    AuthenticatedUser(user): AuthenticatedUser,
    ApiJson(request): ApiJson<OpenDirectMessageRequest>,
) -> Result<Json<DirectMessageChannel>, ApiError> {
    limit_conversation_opens(&state, user.id)?;
    Ok(Json(
        state
            .messages
            .open_direct_message(user.id, request, now_unix_milliseconds())
            .await?,
    ))
}

/// Shares the conversation-opening budgets: each group is a stored channel, kept for good.
pub(crate) async fn create_group_conversation(
    State(state): State<AppState>,
    AuthenticatedUser(user): AuthenticatedUser,
    ApiJson(request): ApiJson<CreateGroupConversationRequest>,
) -> Result<(StatusCode, Json<DirectMessageChannel>), ApiError> {
    limit_conversation_opens(&state, user.id)?;
    Ok((
        StatusCode::CREATED,
        Json(
            state
                .messages
                .create_group_conversation(user.id, request, now_unix_milliseconds())
                .await?,
        ),
    ))
}

fn limit_group_writes(state: &AppState, user_id: Snowflake) -> Result<(), ApiError> {
    if state.rate_limiter.record_event(
        &format!("group-conversation-write:{user_id}"),
        GROUP_CONVERSATION_WRITES_PER_USER,
        Instant::now(),
    ) {
        Ok(())
    } else {
        Err(ApiError::rate_limited())
    }
}

pub(crate) async fn rename_group_conversation(
    State(state): State<AppState>,
    AuthenticatedUser(user): AuthenticatedUser,
    ApiPath(channel_id): ApiPath<Snowflake>,
    ApiJson(request): ApiJson<UpdateGroupConversationRequest>,
) -> Result<Json<DirectMessageChannel>, ApiError> {
    limit_group_writes(&state, user.id)?;
    Ok(Json(
        state
            .messages
            .rename_group_conversation(user.id, channel_id, request)
            .await?,
    ))
}

pub(crate) async fn add_group_participant(
    State(state): State<AppState>,
    AuthenticatedUser(user): AuthenticatedUser,
    ApiPath((channel_id, participant_id)): ApiPath<(Snowflake, Snowflake)>,
) -> Result<Json<DirectMessageChannel>, ApiError> {
    limit_group_writes(&state, user.id)?;
    Ok(Json(
        state
            .messages
            .add_group_participant(user.id, channel_id, participant_id)
            .await?,
    ))
}

/// Removing oneself leaves the group.
pub(crate) async fn remove_group_participant(
    State(state): State<AppState>,
    AuthenticatedUser(user): AuthenticatedUser,
    ApiPath((channel_id, participant_id)): ApiPath<(Snowflake, Snowflake)>,
) -> Result<StatusCode, ApiError> {
    limit_group_writes(&state, user.id)?;
    state
        .messages
        .remove_group_participant(user.id, channel_id, participant_id)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// `DELETE /api/v1/conversations/{channel_id}`: deletes the conversation for everyone, with its
/// messages and files (ADR-0070). In a group, only its owner may; anyone else leaves it instead.
/// `202 Accepted` once allowed: the deletion goes on in the background, and a repeated request
/// while it runs gets the same answer.
pub(crate) async fn delete_conversation(
    State(state): State<AppState>,
    AuthenticatedUser(user): AuthenticatedUser,
    ApiPath(channel_id): ApiPath<Snowflake>,
) -> Result<StatusCode, ApiError> {
    limit_group_writes(&state, user.id)?;
    state
        .attachments
        .start_conversation_deletion(user.id, channel_id)
        .await?;
    Ok(StatusCode::ACCEPTED)
}

/// `PUT /api/v1/conversations/{channel_id}/archive`: archives it for the caller alone (ADR-0070).
pub(crate) async fn archive_conversation(
    State(state): State<AppState>,
    AuthenticatedUser(user): AuthenticatedUser,
    ApiPath(channel_id): ApiPath<Snowflake>,
) -> Result<StatusCode, ApiError> {
    set_conversation_archived(&state, user.id, channel_id, true).await
}

/// `DELETE /api/v1/conversations/{channel_id}/archive`: brings it back among the recent ones.
pub(crate) async fn unarchive_conversation(
    State(state): State<AppState>,
    AuthenticatedUser(user): AuthenticatedUser,
    ApiPath(channel_id): ApiPath<Snowflake>,
) -> Result<StatusCode, ApiError> {
    set_conversation_archived(&state, user.id, channel_id, false).await
}

async fn set_conversation_archived(
    state: &AppState,
    user_id: Snowflake,
    channel_id: Snowflake,
    is_archived: bool,
) -> Result<StatusCode, ApiError> {
    limit_group_writes(state, user_id)?;
    state
        .messages
        .set_conversation_archived(user_id, channel_id, is_archived)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

pub(crate) async fn send_message(
    State(state): State<AppState>,
    AuthenticatedUser(user): AuthenticatedUser,
    ApiPath(channel_id): ApiPath<Snowflake>,
    ApiJson(request): ApiJson<SendMessageRequest>,
) -> Result<(StatusCode, Json<Message>), ApiError> {
    limit_message_writes(&state, user.id)?;
    if !state.rate_limiter.record_event(
        &format!("message-channel:{channel_id}"),
        MESSAGES_PER_CHANNEL,
        Instant::now(),
    ) {
        return Err(ApiError::rate_limited());
    }
    let message = state
        .messages
        .send(user.id, channel_id, request, now_unix_milliseconds())
        .await?;
    Ok((StatusCode::CREATED, Json(message)))
}

pub(crate) async fn list_messages(
    State(state): State<AppState>,
    AuthenticatedUser(user): AuthenticatedUser,
    ApiPath(channel_id): ApiPath<Snowflake>,
    ApiQuery(query): ApiQuery<MessageHistoryQuery>,
) -> Result<Json<Vec<Message>>, ApiError> {
    Ok(Json(
        state
            .messages
            .list_messages(user.id, channel_id, query)
            .await?,
    ))
}

fn limit_message_searches(state: &AppState, user_id: Snowflake) -> Result<(), ApiError> {
    if state.rate_limiter.record_event(
        &format!("message-search:{user_id}"),
        MESSAGE_SEARCHES_PER_USER,
        Instant::now(),
    ) {
        Ok(())
    } else {
        Err(ApiError::rate_limited())
    }
}

/// `POST /api/v1/guilds/{guild_id}/messages/search` (ADR-0029): a POST so the query text stays
/// out of URLs, which reverse proxies log.
pub(crate) async fn search_guild_messages(
    State(state): State<AppState>,
    AuthenticatedUser(user): AuthenticatedUser,
    ApiPath(guild_id): ApiPath<Snowflake>,
    ApiJson(query): ApiJson<MessageSearchQuery>,
) -> Result<Json<MessageSearchResults>, ApiError> {
    limit_message_searches(&state, user.id)?;
    Ok(Json(
        state
            .messages
            .search_guild_messages(user.id, guild_id, &query)
            .await?,
    ))
}

/// `POST /api/v1/users/@me/messages/search`: the requester's conversations and groups.
pub(crate) async fn search_my_conversation_messages(
    State(state): State<AppState>,
    AuthenticatedUser(user): AuthenticatedUser,
    ApiJson(query): ApiJson<MessageSearchQuery>,
) -> Result<Json<MessageSearchResults>, ApiError> {
    limit_message_searches(&state, user.id)?;
    Ok(Json(
        state
            .messages
            .search_my_conversation_messages(user.id, &query)
            .await?,
    ))
}

pub(crate) async fn edit_message(
    State(state): State<AppState>,
    AuthenticatedUser(user): AuthenticatedUser,
    ApiPath((channel_id, message_id)): ApiPath<(Snowflake, Snowflake)>,
    ApiJson(request): ApiJson<EditMessageRequest>,
) -> Result<Json<Message>, ApiError> {
    limit_message_writes(&state, user.id)?;
    Ok(Json(
        state
            .messages
            .edit(
                user.id,
                channel_id,
                message_id,
                request,
                now_unix_milliseconds(),
            )
            .await?,
    ))
}

pub(crate) async fn delete_message(
    State(state): State<AppState>,
    AuthenticatedUser(user): AuthenticatedUser,
    ApiPath((channel_id, message_id)): ApiPath<(Snowflake, Snowflake)>,
) -> Result<StatusCode, ApiError> {
    limit_message_writes(&state, user.id)?;
    state
        .messages
        .delete(user.id, channel_id, message_id)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// `POST /api/v1/channels/{channel_id}/messages/purge` (ADR-0068, `/clear`): previews and purges
/// have their own budgets, so a dialog's previews never use up the purge itself.
pub(crate) async fn purge_messages(
    State(state): State<AppState>,
    AuthenticatedUser(user): AuthenticatedUser,
    ApiPath(channel_id): ApiPath<Snowflake>,
    ApiJson(request): ApiJson<PurgeMessagesRequest>,
) -> Result<Json<PurgeMessagesResult>, ApiError> {
    let (key, limit) = if request.dry_run {
        ("message-purge-preview", MESSAGE_PURGE_PREVIEWS_PER_USER)
    } else {
        ("message-purge", MESSAGE_PURGES_PER_USER)
    };
    if !state
        .rate_limiter
        .record_event(&format!("{key}:{}", user.id), limit, Instant::now())
    {
        return Err(ApiError::rate_limited());
    }
    Ok(Json(
        state.messages.purge(user.id, channel_id, &request).await?,
    ))
}

pub(crate) async fn acknowledge_read_state(
    State(state): State<AppState>,
    AuthenticatedUser(user): AuthenticatedUser,
    ApiPath(channel_id): ApiPath<Snowflake>,
    ApiJson(request): ApiJson<AcknowledgeRequest>,
) -> Result<StatusCode, ApiError> {
    if !state.rate_limiter.record_event(
        &format!("read-state:{}", user.id),
        READ_STATE_WRITES_PER_USER,
        Instant::now(),
    ) {
        return Err(ApiError::rate_limited());
    }
    state
        .messages
        .acknowledge_read_state(user.id, channel_id, request)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

pub(crate) async fn list_my_read_states(
    State(state): State<AppState>,
    AuthenticatedUser(user): AuthenticatedUser,
) -> Result<Json<Vec<ReadState>>, ApiError> {
    Ok(Json(state.messages.list_my_read_states(user.id).await?))
}

/// Rate limited per user: typing indicators are frequent but cheap to throttle.
pub(crate) async fn start_typing(
    State(state): State<AppState>,
    AuthenticatedUser(user): AuthenticatedUser,
    ApiPath(channel_id): ApiPath<Snowflake>,
) -> Result<StatusCode, ApiError> {
    if !state.rate_limiter.record_event(
        &format!("typing:{}", user.id),
        TYPING_INDICATORS_PER_USER,
        Instant::now(),
    ) {
        return Err(ApiError::rate_limited());
    }
    state.messages.start_typing(user.id, channel_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod conversation_tests;
#[cfg(test)]
mod tests;

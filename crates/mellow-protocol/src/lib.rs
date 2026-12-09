//! Wire types shared by the Mellow server and clients. No I/O lives here (ADR-0001).

mod accounts;
mod calls;
mod canonical_decimal;
mod direct_messages;
mod gateway;
mod gifs;
mod guilds;
mod health;
mod messages;
mod permissions;
mod profiles;
mod relationships;
mod search;
mod snowflake;
mod two_factor;

pub use accounts::{
    ApiErrorBody, ApiErrorCode, ChangePasswordRequest, ChosenStatus, CurrentUser, LoginRequest,
    MAXIMUM_CUSTOM_STATUS_LENGTH, NameAvailability, RegisterRequest, SessionCreated,
    UpdateCurrentUserRequest, UpdatePresenceRequest,
};
pub use calls::{CALL_RING_TIMEOUT_MILLISECONDS, Call, CallParticipant, MessageCall};
pub use direct_messages::{
    CreateGroupConversationRequest, DirectMessageChannel, MAXIMUM_GROUP_CONVERSATION_NAME_LENGTH,
    MAXIMUM_GROUP_CONVERSATION_PARTICIPANTS, OpenDirectMessageRequest,
    UpdateGroupConversationRequest,
};
pub use gateway::{
    CANONICAL_SOUND_FORMAT_CHUNK, ClientFrame, GATEWAY_VERSION, GatewayEvent, Hello,
    MAXIMUM_SCREEN_SOUND_RECEIVE_SLOTS, MAXIMUM_SOUND_DURATION_MILLISECONDS, MAXIMUM_SOUND_SAMPLES,
    MAXIMUM_VIDEO_RECEIVE_SLOTS, MAXIMUM_VOICE_OFFER_BYTES, MAXIMUM_VOICE_RECEIVE_SLOTS,
    MINIMUM_MILLISECONDS_BETWEEN_SOUNDS, MessageReaction, PollVote, Presence, PresenceStatus,
    Ready, SOUND_SAMPLE_RATE_HERTZ, ServerFrame, SimulcastLayer, VideoCodec, VideoTileSize,
    VoiceDisconnectReason, VoiceJoinRefusal, VoiceState, VoiceVideoRefusal, WatchedCamera,
};
pub use gifs::{GifSettings, MAXIMUM_GIF_FAVOURITES};
pub use guilds::{
    AuditAction, AuditChange, AuditChangeKey, AuditLogEntry, AuditLogQuery, Ban, BannerCropQuery,
    Channel, ChannelKind, ChannelPlacement, CreateBanRequest, CreateChannelRequest,
    CreateEmojiQuery, CreateGuildRequest, CreateInviteRequest, CreateRoleRequest, CreateSoundQuery,
    CustomEmoji, DEFAULT_VOICE_BITRATE, Guild, GuildInvite, GuildSummary, IconCropQuery,
    InitialCategory, InitialTextChannel, Invite, InvitePreview, JoinRoles, MAXIMUM_JOIN_ROLES,
    MAXIMUM_VOICE_BITRATE, MAXIMUM_VOICE_CHANNEL_PARTICIPANTS, MINIMUM_VOICE_BITRATE, Member,
    OverwriteKind, PermissionOverwrite, ProfileImage, PublicUser, ReorderChannelsRequest,
    ReorderRolesRequest, Role, SetJoinSoundRequest, SetPermissionOverwriteRequest, SoundboardSound,
    UpdateChannelRequest, UpdateEmojiRequest, UpdateGuildRequest, UpdateRoleRequest,
    UpdateSoundRequest, UserLimitChange,
};
pub use health::{HealthResponse, HealthStatus};
pub use messages::{
    AcknowledgeRequest, Attachment, ChannelUnread, Checklist, ChecklistItem, ChecklistItemRequest,
    ChecklistTick, EditMessageRequest, ForwardOrigin, GitHubIssueEmbed, GitHubIssueState,
    GitHubRepositoryEmbed, LinkEmbed, LinkPreview, LinkPreviewImage, MAXIMUM_CHECKLIST_ITEM_LENGTH,
    MAXIMUM_CHECKLIST_ITEMS, MAXIMUM_CHECKLIST_TITLE_LENGTH, MAXIMUM_COUNTED_UNREAD_MENTIONS,
    MAXIMUM_POLL_ANSWER_LENGTH, MAXIMUM_POLL_ANSWERS, MAXIMUM_POLL_QUESTION_LENGTH,
    MAXIMUM_PROGRESS_BAR_LABEL_LENGTH, MAXIMUM_PROGRESS_BAR_MAXIMUM, MAXIMUM_PURGE_CONTAINS_LENGTH,
    MAXIMUM_PURGED_MESSAGES, MAXIMUM_ROLE_MENU_DESCRIPTION_LENGTH,
    MAXIMUM_ROLE_MENU_OPTION_LABEL_LENGTH, MAXIMUM_ROLE_MENU_OPTIONS,
    MAXIMUM_ROLE_MENU_TITLE_LENGTH, MINIMUM_POLL_ANSWERS, MemberRoles, Message,
    MessageHistoryQuery, MusicEmbed, MusicItem, MusicProvider, NewChecklist, NewPoll,
    NewProgressBar, NewRoleMenu, POLL_DURATIONS_IN_HOURS, Poll, PollAnswer, ProgressBar,
    PurgeMessagesRequest, PurgeMessagesResult, ReactionSummary, ReactionUsersQuery, ReadState,
    RoleMenu, RoleMenuMode, RoleMenuOption, SendMessageRequest, TwitchEmbed, TwitchItem,
    VimeoVideoEmbed, WikipediaArticleEmbed, YouTubeMusicTrackEmbed, YouTubeVideoEmbed,
};
pub use permissions::{
    Permissions, SelfServiceCandidate, compute_channel_permissions, compute_guild_permissions,
    highest_role_position, is_self_service_role, is_staff_role, ranks_below_every_staff_role,
};
pub use profiles::{
    MAXIMUM_ABOUT_ME_LENGTH, MAXIMUM_PROFILE_LINK_LABEL_LENGTH, MAXIMUM_PROFILE_LINK_URL_LENGTH,
    MAXIMUM_PROFILE_LINKS, NewProfileLink, ProfileLink, SetRoleEmojiRequest,
    UpdateUserProfileRequest, UserProfile,
};
pub use relationships::{
    MAXIMUM_RELATIONSHIPS_PER_USER, Relationship, RelationshipKind, SendFriendRequest,
    SetRelationshipKind, SetRelationshipRequest,
};
pub use search::{
    AuthorSearchFacet, ChannelSearchFacet, HighlightRange, MAXIMUM_COUNTED_SEARCH_MATCHES,
    MAXIMUM_REACHABLE_SEARCH_RESULTS, MAXIMUM_SEARCH_FACETS, MAXIMUM_SEARCH_QUERY_LENGTH,
    MAXIMUM_SEARCH_QUERY_PARTS, MAXIMUM_SEARCH_RESULTS_PER_PAGE, MessageSearchHit,
    MessageSearchQuery, MessageSearchResults, MessageSearchSort,
};
pub use snowflake::{
    MAXIMUM_SEQUENCE, MAXIMUM_TIMESTAMP_MILLISECONDS_SINCE_EPOCH, MELLOW_EPOCH_UNIX_MILLISECONDS,
    Snowflake, SnowflakeError,
};
pub use two_factor::{
    CompleteTwoFactorSignInRequest, EnableTwoFactorRequest, ProveTwoFactorRequest,
    StartTwoFactorEnrolmentRequest, TwoFactorChallenge, TwoFactorEnrolment, TwoFactorRecoveryCodes,
    TwoFactorStatus,
};

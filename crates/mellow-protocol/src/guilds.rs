use serde::{Deserialize, Serialize};

use crate::{Permissions, Snowflake};

/// Body of `POST /api/v1/guilds`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateGuildRequest {
    pub name: String,
    /// The categories and channels the server starts with, in order, so clients can offer
    /// templates in their own language. Absent: one "Text channels" category holding `general`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub initial_categories: Option<Vec<InitialCategory>>,
}

/// A category a new server starts with, and its text channels in order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InitialCategory {
    pub name: String,
    pub channels: Vec<InitialTextChannel>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InitialTextChannel {
    pub name: String,
    #[serde(default)]
    pub topic: String,
}

/// Body of `PATCH /api/v1/guilds/{guild_id}`; absent fields are unchanged.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateGuildRequest {
    pub name: Option<String>,
}

/// A guild ("server" in the UI) with its channels, as returned to a member.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Guild {
    pub id: Snowflake,
    pub name: String,
    pub owner_id: Snowflake,
    /// Absent when the guild has none, and from older servers' payloads.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<ProfileImage>,
    /// What the requesting member may do here (ADR-0007), so clients can hide unusable actions.
    pub my_permissions: Permissions,
    /// The requesting member's roles, without `@everyone` (every member has it).
    pub my_role_ids: Vec<Snowflake>,
    /// Sorted by `position`, `@everyone` first (its id is the guild's id, position 0).
    pub roles: Vec<Role>,
    /// Sorted by `position`; categories and channels interleaved, children reference `parent_id`.
    pub channels: Vec<Channel>,
    /// The guild's custom emoji, oldest first (ADR-0028). Absent from older servers' payloads.
    #[serde(default)]
    pub emojis: Vec<CustomEmoji>,
    /// The guild's soundboard sounds, oldest first (ADR-0032). Absent from older servers'
    /// payloads.
    #[serde(default)]
    pub sounds: Vec<SoundboardSound>,
    /// The sound the requesting member chose to play when they join a voice channel here
    /// (ADR-0032). Absent when none, and from older servers' payloads.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub my_join_sound_id: Option<Snowflake>,
}

/// A guild's custom emoji (ADR-0028). Its picture is served like an icon, at
/// `GET /api/v1/icons/{id}` (and `/icons/{id}/still` when animated), to the guild's members.
/// Messages write it `<:name:id>` (`<a:name:id>` when animated); reactions key it `:id`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomEmoji {
    pub id: Snowflake,
    /// 2 to 32 ASCII letters, digits and `_`, unique in its guild whatever the case.
    pub name: String,
    #[serde(default)]
    pub is_animated: bool,
}

/// Query of `POST /api/v1/guilds/{guild_id}/emojis`, whose body is the picture.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateEmojiQuery {
    pub name: String,
}

/// Body of `PATCH /api/v1/guilds/{guild_id}/emojis/{emoji_id}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateEmojiRequest {
    pub name: String,
}

/// A guild's soundboard sound (ADR-0032). Its samples, a canonical PCM WAV (mono, 48 kHz,
/// 16-bit), are served at `GET /api/v1/sounds/{id}` to the guild's members.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SoundboardSound {
    pub id: Snowflake,
    /// 2 to 32 characters, not unique.
    pub name: String,
    /// A reaction key (ADR-0028): a Unicode emoji, or `:id` of one of the guild's custom emoji.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub emoji: Option<String>,
    pub duration_milliseconds: u32,
}

/// Query of `POST /api/v1/guilds/{guild_id}/sounds`, whose body is the WAV file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateSoundQuery {
    pub name: String,
    #[serde(default)]
    pub emoji: Option<String>,
}

/// Body of `PATCH /api/v1/guilds/{guild_id}/sounds/{sound_id}`: replaces both fields.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateSoundRequest {
    pub name: String,
    #[serde(default)]
    pub emoji: Option<String>,
}

/// Body of `PATCH /api/v1/guilds/{guild_id}/members/@me/join-sound`; `null` clears it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetJoinSoundRequest {
    pub sound_id: Option<Snowflake>,
}

/// A guild role. Higher `position` ranks higher: a member manages only roles below their highest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Role {
    pub id: Snowflake,
    pub name: String,
    /// `0xRRGGBB`; `0` means no colour, as on Discord.
    pub color: u32,
    pub position: u32,
    pub permissions: Permissions,
    /// Its members are listed under the role's name, above everyone else, in the member list
    /// (Discord's "hoist"). Never set on `@everyone`. Added after `v0.28.0`.
    #[serde(default)]
    pub is_displayed_separately: bool,
    /// Anyone who can send in a channel may mention it (`<@&id>`) and notify its members;
    /// otherwise only members holding `MENTION_EVERYONE` there (ADR-0040). Never set on
    /// `@everyone`. Added after `v0.39.0`.
    #[serde(default)]
    pub is_mentionable: bool,
    /// A small picture shown next to its members' names (ADR-0050), served like an icon at
    /// `GET /api/v1/icons/{id}` to the guild's members. Never on `@everyone`; never with
    /// `unicode_emoji`. Added after `v0.47.0`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<ProfileImage>,
    /// A Unicode emoji shown in the picture's place (ADR-0050). Added after `v0.47.0`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unicode_emoji: Option<String>,
}

/// Body of `POST /api/v1/guilds/{guild_id}/roles`. The role is created just above `@everyone`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateRoleRequest {
    pub name: String,
    #[serde(default)]
    pub color: u32,
    #[serde(default)]
    pub permissions: Permissions,
    /// Left out when off, so an instance from before it (`deny_unknown_fields`) still accepts it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_displayed_separately: bool,
    /// Left out when off, so an instance from before it still accepts it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_mentionable: bool,
}

/// Body of `PATCH /api/v1/guilds/{guild_id}/roles/{role_id}`; absent fields are unchanged.
/// `@everyone` accepts only `permissions`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateRoleRequest {
    pub name: Option<String>,
    pub color: Option<u32>,
    pub permissions: Option<Permissions>,
    /// Left out when unchanged, so an instance from before it still accepts the request.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_displayed_separately: Option<bool>,
    /// Left out when unchanged, so an instance from before it still accepts the request.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_mentionable: Option<bool>,
}

/// The roles every new member gets when they join through an invite (ADR-0069): the answer to
/// `GET /api/v1/guilds/{guild_id}/join-roles` and the body of `PUT` there, which replaces them.
/// Both need `MANAGE_ROLES`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JoinRoles {
    /// At most `MAXIMUM_JOIN_ROLES` different named roles, by position.
    pub role_ids: Vec<Snowflake>,
}

pub const MAXIMUM_JOIN_ROLES: usize = 10;

/// Body of `PUT /api/v1/guilds/{guild_id}/roles/order`: every role of the guild except
/// `@everyone`, once each, from lowest to highest. The answer is the guild's new role list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReorderRolesRequest {
    pub role_ids: Vec<Snowflake>,
}

/// Body of `PUT /api/v1/guilds/{guild_id}/channels/order`: every channel the requester can view,
/// once each, in their new order, each with its category. Channels hidden from the requester
/// keep their places. The answer is the guild's channels as the requester sees them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReorderChannelsRequest {
    pub channels: Vec<ChannelPlacement>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChannelPlacement {
    pub id: Snowflake,
    /// `None` for categories and uncategorised channels.
    pub parent_id: Option<Snowflake>,
}

/// Body of `PUT /api/v1/guilds/{guild_id}/bans/{user_id}`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateBanRequest {
    /// Shown to moderators only.
    #[serde(default)]
    pub reason: String,
}

/// Entry of `GET /api/v1/guilds/{guild_id}/bans`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ban {
    pub user: PublicUser,
    pub reason: String,
    pub created_at_unix_milliseconds: u64,
}

/// What a moderator or administrator did, in the guild's audit log.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuditAction {
    ChannelCreate,
    ChannelUpdate,
    ChannelDelete,
    /// `target_id` is the role or member, `context_id` the channel.
    OverwriteSet,
    /// `target_id` is the role or member, `context_id` the channel.
    OverwriteDelete,
    RoleCreate,
    RoleUpdate,
    RoleDelete,
    /// No `target_id`: the whole order changed.
    RolesReorder,
    /// No `target_id`: channels moved or changed category.
    ChannelsReorder,
    /// `target_id` is the member, `context_id` the role.
    MemberRoleAdd,
    /// `target_id` is the member, `context_id` the role.
    MemberRoleRemove,
    MemberKick,
    MemberBanAdd,
    MemberBanRemove,
    /// A moderator deleted someone else's message: `target_id` is its author, `context_id` the
    /// channel. Authors deleting their own messages are not recorded.
    MessageDelete,
    /// A moderator purged several messages at once (ADR-0068): `context_id` is the channel,
    /// `target_id` the author the purge was limited to (none otherwise), and the `count` change's
    /// new value how many went. Added after `v0.58.0`.
    MessageBulkDelete,
    /// `target_id` is the message, `context_id` the channel.
    MessagePin,
    /// `target_id` is the message, `context_id` the channel.
    MessageUnpin,
    /// A moderator removed reactions (someone's, one emoji's or all): `target_id` is the message,
    /// `context_id` the channel.
    MessageReactionRemove,
    /// The server's settings changed (its name).
    GuildUpdate,
    /// No `target_id`: the invite's code is the `code` change's new value.
    InviteCreate,
    /// No `target_id`: the invite's code is the `code` change's old value.
    InviteDelete,
    /// `target_id` is the emoji; its name is the `name` change's new value.
    EmojiCreate,
    /// `target_id` is the emoji: it was renamed (`name` change).
    EmojiUpdate,
    /// `target_id` is the emoji; its name is the `name` change's old value.
    EmojiDelete,
    /// `target_id` is the sound; its name is the `name` change's new value.
    SoundCreate,
    /// `target_id` is the sound: `name` and `emoji` changes (the emoji's key, empty for none).
    SoundUpdate,
    /// `target_id` is the sound; its name is the `name` change's old value.
    SoundDelete,
    /// A role menu was sent (ADR-0069): `target_id` is the message, `context_id` the channel.
    /// Added after `v0.58.0`.
    RoleMenuCreate,
    /// A role menu was edited, closed or opened again: `target_id` is the message, `context_id`
    /// the channel. Added after `v0.58.0`.
    RoleMenuUpdate,
    /// The roles given to new members changed (ADR-0069); no `target_id`. Added after `v0.58.0`.
    JoinRolesUpdate,
    /// An action added by a newer server; never written, only read by older clients.
    #[serde(other)]
    Unknown,
}

/// A field an audited update changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuditChangeKey {
    Name,
    Topic,
    Color,
    Permissions,
    /// Of a channel overwrite.
    Allow,
    /// Of a channel overwrite.
    Deny,
    /// Of an invite.
    Code,
    /// Of a guild or channel: the icon's id, empty for none.
    Icon,
    /// Of a channel: its category's id, empty for none.
    Parent,
    /// Of a voice channel: its user limit, empty for none. Added after `v0.22.0`.
    UserLimit,
    /// Of a soundboard sound: its emoji's key, empty for none. Added after `v0.25.0`.
    Emoji,
    /// Of a role: `true` or `false`. Added after `v0.28.0`.
    DisplayedSeparately,
    /// Of a role: `true` or `false`. Added after `v0.39.0`.
    Mentionable,
    /// Of a voice channel: its bitrate in bits per second, empty for the default. Added after
    /// `v0.56.0`.
    Bitrate,
    /// Of a role menu or the roles given on joining (ADR-0069): role ids in decimal, separated by
    /// commas, empty for none. Added after `v0.58.0`.
    Roles,
    /// Of a purge: how many messages went, the old value empty. Added after `v0.58.0`.
    Count,
    /// A field added by a newer server.
    #[serde(other)]
    Unknown,
}

/// One changed field, with its values as text: permissions and colours in decimal, as on the
/// wire elsewhere.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuditChange {
    pub key: AuditChangeKey,
    pub old_value: String,
    pub new_value: String,
}

/// Entry of `GET /api/v1/guilds/{guild_id}/audit-log`, newest first. Its id encodes when it
/// happened.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuditLogEntry {
    pub id: Snowflake,
    /// `None` once that account no longer exists.
    pub actor_id: Option<Snowflake>,
    pub action: AuditAction,
    pub target_id: Option<Snowflake>,
    pub context_id: Option<Snowflake>,
    /// The ban reason, empty otherwise.
    pub reason: String,
    /// What an update changed (channel, role or overwrite updates), empty otherwise.
    pub changes: Vec<AuditChange>,
}

/// Query of `GET /api/v1/guilds/{guild_id}/audit-log`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AuditLogQuery {
    /// Entries strictly older than this id.
    pub before: Option<Snowflake>,
    /// 1 to 100; defaults to 50.
    pub limit: Option<u32>,
}

/// Entry of `GET /api/v1/users/@me/guilds`, the server rail.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuildSummary {
    pub id: Snowflake,
    pub name: String,
    /// The current icon: absent means none, also in `GUILD_UPDATE`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<ProfileImage>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChannelKind {
    Category,
    Text,
    /// Audio rooms relayed by the server (ADR-0030). They hold no messages and no topic. Older
    /// clients cannot parse the kind and skip the guild's payload.
    Voice,
}

/// The most people a voice channel may hold, whatever its `user_limit` (ADR-0030).
pub const MAXIMUM_VOICE_CHANNEL_PARTICIPANTS: u8 = 25;

/// The Opus bitrate a voice channel's voices are sent at unless its managers chose another, in
/// bits per second (ADR-0066): the voice bench's closest to a clean voice.
pub const DEFAULT_VOICE_BITRATE: u32 = 64_000;
/// The lowest bitrate a voice channel may be set to, in bits per second.
pub const MINIMUM_VOICE_BITRATE: u32 = 24_000;
/// The highest bitrate a voice channel may be set to, in bits per second.
pub const MAXIMUM_VOICE_BITRATE: u32 = 128_000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Channel {
    pub id: Snowflake,
    pub guild_id: Snowflake,
    pub kind: ChannelKind,
    pub name: String,
    pub topic: String,
    /// The category this channel sits in; always `None` for categories.
    pub parent_id: Option<Snowflake>,
    pub position: u32,
    /// Never animated. Absent when the channel has none, and from older servers' payloads.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<ProfileImage>,
    /// Applied on top of guild permissions in this channel only (ADR-0007 step 4).
    pub permission_overwrites: Vec<PermissionOverwrite>,
    /// Voice channels only: how many people may be connected at once, 1 to
    /// `MAXIMUM_VOICE_CHANNEL_PARTICIPANTS`. Absent means the hard cap alone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_limit: Option<u8>,
    /// Voice channels only: the Opus bitrate its voices are sent at, in bits per second,
    /// `MINIMUM_VOICE_BITRATE` to `MAXIMUM_VOICE_BITRATE` (ADR-0066). Absent on other kinds and
    /// from older servers, which means `DEFAULT_VOICE_BITRATE`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bitrate: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OverwriteKind {
    /// `id` is a role of the guild; the guild's id targets `@everyone`.
    Role,
    /// `id` is a member's user id.
    Member,
}

/// Permissions `allow`ed and `deny`ed to one role or member in one channel; never both for a bit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PermissionOverwrite {
    pub id: Snowflake,
    pub kind: OverwriteKind,
    pub allow: Permissions,
    pub deny: Permissions,
}

/// Body of `PUT /api/v1/channels/{channel_id}/permissions/{target_id}`: creates or replaces the
/// overwrite of that role or member.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetPermissionOverwriteRequest {
    pub kind: OverwriteKind,
    #[serde(default)]
    pub allow: Permissions,
    #[serde(default)]
    pub deny: Permissions,
}

/// Body of `POST /api/v1/guilds/{guild_id}/channels`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateChannelRequest {
    pub kind: ChannelKind,
    pub name: String,
    /// Ignored for voice channels and categories.
    #[serde(default)]
    pub topic: String,
    pub parent_id: Option<Snowflake>,
    /// Voice channels only, 1 to `MAXIMUM_VOICE_CHANNEL_PARTICIPANTS`; refused on other kinds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_limit: Option<u8>,
}

/// Body of `PATCH /api/v1/channels/{channel_id}`; absent fields are unchanged.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateChannelRequest {
    pub name: Option<String>,
    /// Ignored for voice channels.
    pub topic: Option<String>,
    /// Voice channels only: absent keeps the limit, `null` removes it, a number (1 to
    /// `MAXIMUM_VOICE_CHANNEL_PARTICIPANTS`) sets it.
    #[serde(default, skip_serializing_if = "UserLimitChange::is_keep")]
    pub user_limit: UserLimitChange,
    /// Voice channels only: absent keeps the bitrate, a number (`MINIMUM_VOICE_BITRATE` to
    /// `MAXIMUM_VOICE_BITRATE`, bits per second) sets it (ADR-0066).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bitrate: Option<u32>,
}

/// The `user_limit` field of a channel update: absent, `null`, or a number on the wire.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum UserLimitChange {
    #[default]
    Keep,
    Clear,
    Set(u8),
}

impl UserLimitChange {
    #[must_use]
    pub const fn is_keep(&self) -> bool {
        matches!(self, Self::Keep)
    }
}

impl Serialize for UserLimitChange {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Keep | Self::Clear => serializer.serialize_none(),
            Self::Set(limit) => serializer.serialize_u8(*limit),
        }
    }
}

/// Only reached when the field is present; an absent field is `Keep` through `default`.
impl<'de> Deserialize<'de> for UserLimitChange {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Ok(Option::<u8>::deserialize(deserializer)?.map_or(Self::Clear, Self::Set))
    }
}

/// Query of `PUT /api/v1/guilds/{guild_id}/icon`, `PUT /api/v1/channels/{channel_id}/icon` and
/// (added after `v0.28.0`) `PUT /api/v1/users/@me/avatar`, whose body is the picture: the square
/// to keep, in pixels of the picture as browsers show it
/// (EXIF orientation applied). All three or none; none keeps the centred square, a square
/// reaching past the picture is cut at its edges, and one starting outside it (the picture was
/// smaller than the client thought) keeps the centred square too.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IconCropQuery {
    pub crop_x: Option<u32>,
    pub crop_y: Option<u32>,
    pub crop_size: Option<u32>,
}

/// Query of `PUT /api/v1/users/@me/banner` (added after `v0.28.0`), whose body is the picture:
/// the band to keep, `crop_width` wide and as tall as the profile card's 5:2 band, in pixels of
/// the picture as browsers show it. All three or none, with the same edge rules as
/// [`IconCropQuery`]; none keeps the largest centred band.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BannerCropQuery {
    pub crop_x: Option<u32>,
    pub crop_y: Option<u32>,
    pub crop_width: Option<u32>,
}

/// Body of `POST /api/v1/guilds/{guild_id}/invites`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateInviteRequest {
    /// `None` means unlimited.
    pub max_uses: Option<u32>,
    /// `None` means the invite never expires.
    pub expires_in_seconds: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Invite {
    pub code: String,
    pub guild_id: Snowflake,
    pub uses: u32,
    pub max_uses: Option<u32>,
    pub expires_at_unix_milliseconds: Option<u64>,
}

/// `GET /api/v1/invites/{code}`: the guild a usable invite opens, shown before joining it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InvitePreview {
    pub guild_id: Snowflake,
    pub guild_name: String,
    /// The guild's icon, served to whoever holds the code at
    /// `GET /api/v1/invites/{code}/icons/{id}` (and `/still`), not at the members' icon route.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<ProfileImage>,
    pub member_count: u32,
    /// Members online now, invisible ones left out.
    pub online_count: u32,
    /// Joining then only opens the guild.
    pub is_member: bool,
}

/// Entry of `GET /api/v1/guilds/{guild_id}/invites`: a usable invite, newest first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuildInvite {
    pub code: String,
    pub creator: PublicUser,
    pub uses: u32,
    pub max_uses: Option<u32>,
    pub expires_at_unix_milliseconds: Option<u64>,
    pub created_at_unix_milliseconds: u64,
}

/// What other members may see about a user (never the email).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicUser {
    pub id: Snowflake,
    pub username: String,
    pub display_name: String,
    /// Absent when the user has none, and from older servers' payloads (ADR-0021).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub avatar: Option<ProfileImage>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub banner: Option<ProfileImage>,
}

/// An avatar or a profile banner, served at `GET /api/v1/profile-images/{id}` (and
/// `/profile-images/{id}/still`, its first frame, when animated); a guild or channel icon, at
/// `GET /api/v1/icons/{id}` (and `/icons/{id}/still`). Each version has its own id, so clients
/// cache it forever (ADR-0021).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileImage {
    pub id: Snowflake,
    #[serde(default)]
    pub is_animated: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Member {
    pub user: PublicUser,
    /// Without `@everyone`.
    pub role_ids: Vec<Snowflake>,
    pub joined_at_unix_milliseconds: u64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn role_requests_leave_out_display_separately_unless_set() {
        let create = CreateRoleRequest {
            name: "Helpers".into(),
            color: 0,
            permissions: Permissions::empty(),
            is_displayed_separately: false,
            is_mentionable: false,
        };
        let created = serde_json::to_value(&create).unwrap();
        assert!(created.get("is_displayed_separately").is_none());
        let unchanged = serde_json::to_value(UpdateRoleRequest::default()).unwrap();
        assert!(unchanged.get("is_displayed_separately").is_none());
        let shown = serde_json::to_value(UpdateRoleRequest {
            is_displayed_separately: Some(true),
            ..UpdateRoleRequest::default()
        })
        .unwrap();
        assert_eq!(shown["is_displayed_separately"], true);
    }

    #[test]
    fn unknown_audit_actions_and_change_keys_still_parse() {
        let entry: AuditLogEntry = serde_json::from_str(
            r#"{"id":"1","actor_id":null,"action":"guild_rename","target_id":null,
               "context_id":null,"reason":"",
               "changes":[{"key":"banner","old_value":"a","new_value":"b"}]}"#,
        )
        .unwrap();
        assert_eq!(entry.action, AuditAction::Unknown);
        assert_eq!(entry.changes[0].key, AuditChangeKey::Unknown);
    }

    #[test]
    fn wire_format_uses_string_ids_and_snake_case_kinds() {
        let channel = Channel {
            id: Snowflake::from_raw(42),
            guild_id: Snowflake::from_raw(7),
            kind: ChannelKind::Text,
            name: "general".into(),
            topic: String::new(),
            parent_id: None,
            position: 1,
            icon: None,
            permission_overwrites: Vec::new(),
            user_limit: None,
            bitrate: None,
        };
        let json = serde_json::to_value(&channel).unwrap();
        assert!(json.get("user_limit").is_none(), "absent unless set");
        assert_eq!(json["id"], "42");
        assert_eq!(json["kind"], "text");
        assert_eq!(json["parent_id"], serde_json::Value::Null);

        let guild = Guild {
            id: Snowflake::from_raw(7),
            name: "Club".into(),
            owner_id: Snowflake::from_raw(1),
            icon: None,
            my_permissions: Permissions::DEFAULT_EVERYONE,
            my_role_ids: Vec::new(),
            roles: Vec::new(),
            channels: vec![channel],
            emojis: Vec::new(),
            sounds: Vec::new(),
            my_join_sound_id: None,
        };
        let json = serde_json::to_value(&guild).unwrap();
        assert_eq!(
            json["my_permissions"],
            Permissions::DEFAULT_EVERYONE.bits().to_string()
        );
        assert!(
            serde_json::from_str::<CreateChannelRequest>(
                r#"{"kind":"forum","name":"x","parent_id":null}"#
            )
            .is_err()
        );
    }

    #[test]
    fn voice_channels_carry_their_user_limit() {
        let channel = Channel {
            id: Snowflake::from_raw(42),
            guild_id: Snowflake::from_raw(7),
            kind: ChannelKind::Voice,
            name: "Lounge".into(),
            topic: String::new(),
            parent_id: None,
            position: 2,
            icon: None,
            permission_overwrites: Vec::new(),
            user_limit: Some(5),
            bitrate: Some(DEFAULT_VOICE_BITRATE),
        };
        let json = serde_json::to_value(&channel).unwrap();
        assert_eq!(json["kind"], "voice");
        assert_eq!(json["user_limit"], 5);
        assert_eq!(json["bitrate"], 64_000);
        assert_eq!(serde_json::from_value::<Channel>(json).unwrap(), channel);

        let create: CreateChannelRequest = serde_json::from_str(
            r#"{"kind":"voice","name":"Lounge","parent_id":null,"user_limit":10}"#,
        )
        .unwrap();
        assert_eq!(create.kind, ChannelKind::Voice);
        assert_eq!(create.user_limit, Some(10));
        assert!(
            serde_json::from_str::<CreateChannelRequest>(
                r#"{"kind":"voice","name":"x","parent_id":null,"user_limit":300}"#
            )
            .is_err(),
            "a limit must fit in a byte"
        );
    }

    #[test]
    fn a_channel_update_sets_a_bitrate_or_keeps_it() {
        let absent: UpdateChannelRequest = serde_json::from_str(r#"{"name":"x"}"#).unwrap();
        assert_eq!(absent.bitrate, None);
        let set: UpdateChannelRequest = serde_json::from_str(r#"{"bitrate":96000}"#).unwrap();
        assert_eq!(set.bitrate, Some(96_000));
        assert!(
            serde_json::to_value(&absent)
                .unwrap()
                .get("bitrate")
                .is_none()
        );
    }

    #[test]
    fn channel_updates_tell_an_absent_limit_from_a_cleared_one() {
        let absent: UpdateChannelRequest = serde_json::from_str(r#"{"name":"x"}"#).unwrap();
        assert_eq!(absent.user_limit, UserLimitChange::Keep);
        let cleared: UpdateChannelRequest = serde_json::from_str(r#"{"user_limit":null}"#).unwrap();
        assert_eq!(cleared.user_limit, UserLimitChange::Clear);
        let set: UpdateChannelRequest = serde_json::from_str(r#"{"user_limit":4}"#).unwrap();
        assert_eq!(set.user_limit, UserLimitChange::Set(4));
        for request in [absent, cleared, set] {
            let json = serde_json::to_string(&request).unwrap();
            assert_eq!(
                serde_json::from_str::<UpdateChannelRequest>(&json).unwrap(),
                request
            );
        }
    }
}

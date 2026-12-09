// REST client for `/api/v1` on the origin that served this page (ADR-0019). The session is an
// HttpOnly cookie the instance sets at sign-in: page scripts never see the token.

import {
  AUDIT_LOG_PAGE_SIZE,
  type ApiErrorCode,
  type Attachment,
  type AuditLogEntry,
  type Ban,
  type Call,
  type Channel,
  type ChannelKind,
  type ChannelPlacement,
  type InitialCategory,
  type ChosenStatus,
  type CurrentUser,
  type CustomEmoji,
  type DirectMessageChannel,
  type ForwardOrigin,
  type GifSettings,
  type Guild,
  type GuildInvite,
  type Invite,
  type InvitePreview,
  type Member,
  type Message,
  type NameAvailability,
  type MessageSearchQuery,
  type MessageSearchResults,
  type Checklist,
  type NewChecklist,
  type NewPoll,
  type NewProgressBar,
  type NewRoleMenu,
  type ProgressBar,
  type JoinRoles,
  type MemberRoles,
  type PermissionBits,
  type PermissionOverwrite,
  type PublicUser,
  type PurgeMessagesRequest,
  type PurgeMessagesResult,
  type Relationship,
  type Role,
  type RoleMenu,
  type SendMessageRequest,
  type SessionCreated,
  type Snowflake,
  type SoundboardSound,
  type UpdateUserProfileRequest,
  type UserProfile,
  reactionsPath,
} from "./protocol";
import type { TwoFactorChallenge, TwoFactorEnrolment, TwoFactorRecoveryCodes, TwoFactorStatus } from "./protocol";

export const HISTORY_PAGE_SIZE = 50;
/** The largest history page the instance gives (`MAXIMUM_HISTORY_PAGE_SIZE` on the server). */
export const MAXIMUM_HISTORY_PAGE_SIZE = 100;
/** One page of "who reacted": the most the instance gives at once. */
export const REACTING_USERS_PAGE_SIZE = 100;
/** One page of a poll answer's voters: the most the instance gives at once (ADR-0043). */
export const POLL_VOTERS_PAGE_SIZE = 100;
/** The path segment of `/users/@me/{kind}` (ADR-0021). */
export type ProfileImageKind = "avatar" | "banner";

/** Who a friend request is for: an account's name (any case), or its friend code (ADR-0048). */
export type FriendRequestTarget = { readonly username: string } | { readonly friend_code: string };

/** What `POST /guilds/{id}/invites` accepts: up to 10 000 uses and 30 days, `null` for no limit. */
export interface InviteLimits {
  readonly maxUses: number | null;
  readonly expiresInSeconds: number | null;
}

const DEVICE_NAME = "Web browser";
/** JSON requests only: uploads may take longer on a slow link. */
const REQUEST_TIMEOUT_MILLISECONDS = 30_000;
/** Also sent by `startup-guard.js`, which asks for the session before the client arrives. */
export const SESSION_TRANSPORT_HEADER = "X-Mellow-Session-Transport";
/** What any upload gets, for the instance to answer (pictures are re-encoded before the answer). */
const UPLOAD_BASE_TIMEOUT_MILLISECONDS = 60_000;
/** About 256 kbit/s: an upload slower than this on average is taken as stalled. */
const UPLOAD_SLOWEST_BYTES_PER_MILLISECOND = 32;

/**
 * How long an upload of `bytes` may take before it is given up as stalled.
 * shortcut: `fetch` does not report upload progress, so the deadline grows with the size rather
 * than restarting on each sent chunk; switch to an inactivity timer if uploads move to XHR.
 */
export function uploadTimeoutMilliseconds(bytes: number): number {
  return UPLOAD_BASE_TIMEOUT_MILLISECONDS + Math.ceil(bytes / UPLOAD_SLOWEST_BYTES_PER_MILLISECOND);
}

/** The fields of a role to change, as `PATCH /guilds/{id}/roles/{id}` takes them. */
export interface RoleChanges {
  name?: string;
  color?: number;
  permissions?: PermissionBits;
  is_displayed_separately?: boolean;
  is_mentionable?: boolean;
}

/** A refusal from the instance. Its `message` is the instance's own text: never shown as is. */
export class ApiError extends Error {
  constructor(
    readonly status: number,
    readonly code: ApiErrorCode | "NETWORK" | "FILE_TOO_LARGE",
  ) {
    super(`request failed: ${code}`);
    this.name = "ApiError";
  }

  get needsNewLogin(): boolean {
    return this.code === "UNAUTHORIZED";
  }
}

export class RestClient {
  private async request<T>(method: string, path: string, body?: unknown, options: { keepalive?: boolean } = {}): Promise<T> {
    const headers: Record<string, string> = { [SESSION_TRANSPORT_HEADER]: "cookie" };
    if (body !== undefined) {
      headers["Content-Type"] = "application/json";
    }
    return this.read<T>(
      fetch(`/api/v1/${path}`, {
        method,
        headers,
        body: body === undefined ? undefined : JSON.stringify(body),
        credentials: "same-origin",
        // A silently dead connection would otherwise leave a send "Sending…" for minutes, with no
        // way to retry; sends carry a nonce, so retrying after a timeout never duplicates them.
        signal: AbortSignal.timeout(REQUEST_TIMEOUT_MILLISECONDS),
        keepalive: options.keepalive,
      }),
    );
  }

  /** The answer to a request, as a value or an `ApiError`. */
  private async read<T>(answer: Promise<Response>): Promise<T> {
    let response: Response;
    try {
      response = await answer;
    } catch {
      throw new ApiError(0, "NETWORK");
    }
    if (!response.ok) {
      const code = await response
        .json()
        .then((error: { code?: ApiErrorCode }) => error.code ?? "INTERNAL")
        .catch(() => "INTERNAL" as const);
      throw new ApiError(response.status, code);
    }
    // 202: accepted, going on in the background, with nothing to say yet (deleting a conversation).
    if (response.status === 204 || response.status === 202) {
      return undefined as T;
    }
    return (await response.json()) as T;
  }

  /** A challenge instead of a session when the account has two-factor sign-in on (ADR-0049). */
  login(login: string, password: string): Promise<SessionCreated | TwoFactorChallenge> {
    return this.request("POST", "auth/login", {
      login,
      password,
      device_name: DEVICE_NAME,
    });
  }

  /** The second sign-in step: a code from the authenticator app, or a recovery code. */
  completeTwoFactorSignIn(twoFactorToken: string, code: string): Promise<SessionCreated> {
    return this.request("POST", "auth/login/two-factor", { two_factor_token: twoFactorToken, code });
  }

  twoFactorStatus(): Promise<TwoFactorStatus> {
    return this.request("GET", "users/@me/two-factor");
  }

  /** A new secret; two-factor sign-in turns on only once `enableTwoFactor` confirms a code. */
  startTwoFactorEnrolment(currentPassword: string): Promise<TwoFactorEnrolment> {
    return this.request("POST", "users/@me/two-factor/enrolment", { current_password: currentPassword });
  }

  enableTwoFactor(code: string): Promise<TwoFactorRecoveryCodes> {
    return this.request("POST", "users/@me/two-factor/enable", { code });
  }

  disableTwoFactor(currentPassword: string, code: string): Promise<void> {
    return this.request("POST", "users/@me/two-factor/disable", { current_password: currentPassword, code });
  }

  regenerateRecoveryCodes(currentPassword: string, code: string): Promise<TwoFactorRecoveryCodes> {
    return this.request("POST", "users/@me/two-factor/recovery-codes", { current_password: currentPassword, code });
  }

  /** `username` is only the deprecated alias of the name (ADR-0048). */
  register(name: string, email: string, password: string): Promise<SessionCreated> {
    return this.request<SessionCreated>("POST", "auth/register", {
      username: name,
      display_name: name,
      email,
      password,
      device_name: DEVICE_NAME,
    });
  }

  logout(): Promise<void> {
    return this.request<void>("POST", "auth/logout");
  }

  /** `earlyAnswer`: the same request, already sent by the startup script at launch. */
  currentUser(earlyAnswer?: Promise<Response>): Promise<CurrentUser> {
    return earlyAnswer ? this.read(earlyAnswer) : this.request("GET", "users/@me");
  }

  /** Renames the account; `USERNAME_TAKEN` when another account has the name (ADR-0048). */
  updateCurrentUser(changes: { display_name: string }): Promise<CurrentUser> {
    return this.request("PATCH", "users/@me", changes);
  }

  /** Whether the signed-in user could take `name`; `VALIDATION_FAILED` when it breaks the rules. */
  nameAvailability(name: string): Promise<NameAvailability> {
    return this.request("GET", `users/name-availability?name=${encodeURIComponent(name)}`);
  }

  /** Replaces both; a blank or absent custom status clears it. */
  updatePresence(status: ChosenStatus, customStatus: string | null): Promise<CurrentUser> {
    return this.request("PUT", "users/@me/presence", { status, custom_status: customStatus });
  }

  /** Signs out the user's other sessions; this one stays. */
  changePassword(currentPassword: string, newPassword: string): Promise<void> {
    return this.request("POST", "users/@me/password", {
      current_password: currentPassword,
      new_password: newPassword,
    });
  }

  /** Without `initialCategories`, the instance adds an English "Text channels" with "general". */
  createGuild(name: string, initialCategories?: readonly InitialCategory[]): Promise<Guild> {
    return this.request("POST", "guilds", { name, initial_categories: initialCategories });
  }

  /** The guild a code opens, before joining it: refused (`INVALID_INVITE`, `BANNED`) as joining is. */
  previewInvite(typedCode: string): Promise<InvitePreview> {
    const code = typedCode.replace(/\s+/g, "");
    if (!/^[A-Za-z0-9-]+$/.test(code)) {
      return Promise.reject(new ApiError(404, "INVALID_INVITE"));
    }
    return this.request("GET", `invites/${code}`);
  }

  /** The instance reads `ae8c 78a9` as `AE8C-78A9`; spaces are dropped here, dashes kept. */
  joinWithInvite(typedCode: string): Promise<Guild> {
    const code = typedCode.replace(/\s+/g, "");
    // The code becomes a path segment: refuse anything that is not a plain code.
    if (!/^[A-Za-z0-9-]+$/.test(code)) {
      return Promise.reject(new ApiError(404, "INVALID_INVITE"));
    }
    return this.request("POST", `invites/${code}`);
  }

  /** `null` limits mean unlimited uses and an invite that never expires. */
  createInvite(guildId: Snowflake, limits: InviteLimits): Promise<Invite> {
    return this.request("POST", `guilds/${guildId}/invites`, {
      max_uses: limits.maxUses,
      expires_in_seconds: limits.expiresInSeconds,
    });
  }

  /** `categoryId` puts a text channel in that category; null leaves it uncategorised. */
  createChannel(
    guildId: Snowflake,
    kind: ChannelKind,
    name: string,
    topic = "",
    categoryId: Snowflake | null = null,
    userLimit: number | null = null,
  ): Promise<Channel> {
    return this.request("POST", `guilds/${guildId}/channels`, {
      kind,
      name,
      topic,
      parent_id: categoryId,
      ...(kind === "voice" && userLimit !== null ? { user_limit: userLimit } : {}),
    });
  }

  /** A deleted category's channels stay, uncategorised. */
  deleteChannel(channelId: Snowflake): Promise<void> {
    return this.request("DELETE", `channels/${channelId}`);
  }

  /** Every channel the user can view, once each, in their new order; answers the new list. */
  reorderChannels(guildId: Snowflake, placements: readonly ChannelPlacement[]): Promise<Channel[]> {
    return this.request("PUT", `guilds/${guildId}/channels/order`, { channels: placements });
  }

  // --- Server settings (DESIGN.md §5.8) -----------------------------------------------------

  renameGuild(guildId: Snowflake, name: string): Promise<Guild> {
    return this.request("PATCH", `guilds/${guildId}`, { name });
  }

  /** The picture as the raw body, never re-encoded here: the instance crops and compresses it (animated GIFs stay animated). */
  setGuildIcon(guildId: Snowflake, file: File, crop: PictureCrop | null): Promise<Guild> {
    return this.sendFile("PUT", `guilds/${guildId}/icon${pictureCropQuery(crop, "square")}`, file);
  }

  removeGuildIcon(guildId: Snowflake): Promise<Guild> {
    return this.request("DELETE", `guilds/${guildId}/icon`);
  }

  /** Text channels only; always stored still. */
  setChannelIcon(channelId: Snowflake, file: File, crop: PictureCrop | null): Promise<Channel> {
    return this.sendFile("PUT", `channels/${channelId}/icon${pictureCropQuery(crop, "square")}`, file);
  }

  removeChannelIcon(channelId: Snowflake): Promise<Channel> {
    return this.request("DELETE", `channels/${channelId}/icon`);
  }

  // --- Custom emoji (ADR-0028) --------------------------------------------------------------

  listEmojis(guildId: Snowflake): Promise<CustomEmoji[]> {
    return this.request("GET", `guilds/${guildId}/emojis`);
  }

  /** The picture as the raw body (at most `MAXIMUM_EMOJI_UPLOAD_BYTES`); the instance keeps its centred square. */
  createEmoji(guildId: Snowflake, name: string, file: File): Promise<CustomEmoji> {
    return this.sendFile("POST", `guilds/${guildId}/emojis?name=${encodeURIComponent(name)}`, file);
  }

  renameEmoji(guildId: Snowflake, emojiId: Snowflake, name: string): Promise<CustomEmoji> {
    return this.request("PATCH", `guilds/${guildId}/emojis/${emojiId}`, { name });
  }

  deleteEmoji(guildId: Snowflake, emojiId: Snowflake): Promise<void> {
    return this.request("DELETE", `guilds/${guildId}/emojis/${emojiId}`);
  }

  // --- Soundboard (ADR-0032) -----------------------------------------------------------------

  /** The canonical WAV as the raw body (`encodeWav`); `emoji` is a reaction key, or `null` for none. */
  createSound(guildId: Snowflake, name: string, emoji: string | null, wav: Blob): Promise<SoundboardSound> {
    const query = new URLSearchParams({ name, ...(emoji === null ? {} : { emoji }) });
    return this.sendFile("POST", `guilds/${guildId}/sounds?${query.toString()}`, wav, { "Content-Type": "audio/wav" });
  }

  /** Replaces both: `emoji: null` removes the sound's emoji. */
  updateSound(guildId: Snowflake, soundId: Snowflake, name: string, emoji: string | null): Promise<SoundboardSound> {
    return this.request("PATCH", `guilds/${guildId}/sounds/${soundId}`, { name, emoji });
  }

  deleteSound(guildId: Snowflake, soundId: Snowflake): Promise<void> {
    return this.request("DELETE", `guilds/${guildId}/sounds/${soundId}`);
  }

  /** `null` clears it; a sound of another server is `NOT_FOUND`. */
  setJoinSound(guildId: Snowflake, soundId: Snowflake | null): Promise<void> {
    return this.request("PATCH", `guilds/${guildId}/members/@me/join-sound`, { sound_id: soundId });
  }

  /** Absent fields stay unchanged. */
  /** `user_limit: null` clears a voice channel's limit. */
  updateChannel(
    channelId: Snowflake,
    changes: { name?: string; topic?: string; user_limit?: number | null; bitrate?: number },
  ): Promise<Channel> {
    return this.request("PATCH", `channels/${channelId}`, changes);
  }

  setPermissionOverwrite(
    channelId: Snowflake,
    targetId: Snowflake,
    overwrite: { kind: PermissionOverwrite["kind"]; allow: PermissionBits; deny: PermissionBits },
  ): Promise<Channel> {
    return this.request("PUT", `channels/${channelId}/permissions/${targetId}`, overwrite);
  }

  deletePermissionOverwrite(channelId: Snowflake, targetId: Snowflake): Promise<Channel> {
    return this.request("DELETE", `channels/${channelId}/permissions/${targetId}`);
  }

  /** The owner only. */
  deleteGuild(guildId: Snowflake): Promise<void> {
    return this.request("DELETE", `guilds/${guildId}`);
  }

  createRole(guildId: Snowflake, name: string): Promise<Role> {
    return this.request("POST", `guilds/${guildId}/roles`, { name });
  }

  /** Absent fields stay unchanged; `@everyone` takes permissions only. */
  updateRole(guildId: Snowflake, roleId: Snowflake, changes: RoleChanges): Promise<Role> {
    return this.request("PATCH", `guilds/${guildId}/roles/${roleId}`, changes);
  }

  deleteRole(guildId: Snowflake, roleId: Snowflake): Promise<void> {
    return this.request("DELETE", `guilds/${guildId}/roles/${roleId}`);
  }

  /** Every role but `@everyone`, lowest to highest; answers the guild's new role list. */
  reorderRoles(guildId: Snowflake, roleIds: readonly Snowflake[]): Promise<Role[]> {
    return this.request("PUT", `guilds/${guildId}/roles/order`, { role_ids: roleIds });
  }

  addMemberRole(guildId: Snowflake, userId: Snowflake, roleId: Snowflake): Promise<void> {
    return this.request("PUT", `guilds/${guildId}/members/${userId}/roles/${roleId}`);
  }

  removeMemberRole(guildId: Snowflake, userId: Snowflake, roleId: Snowflake): Promise<void> {
    return this.request("DELETE", `guilds/${guildId}/members/${userId}/roles/${roleId}`);
  }

  /** The roles every member joining through an invite receives (ADR-0069). */
  getJoinRoles(guildId: Snowflake): Promise<JoinRoles> {
    return this.request("GET", `guilds/${guildId}/join-roles`);
  }

  /** `MANAGE_ROLES`; every role must be one the user may hand out without moderation. */
  setJoinRoles(guildId: Snowflake, roleIds: readonly Snowflake[]): Promise<JoinRoles> {
    const body: JoinRoles = { role_ids: [...roleIds] };
    return this.request("PUT", `guilds/${guildId}/join-roles`, body);
  }

  kickMember(guildId: Snowflake, userId: Snowflake): Promise<void> {
    return this.request("DELETE", `guilds/${guildId}/members/${userId}`);
  }

  banMember(guildId: Snowflake, userId: Snowflake, reason: string): Promise<void> {
    return this.request("PUT", `guilds/${guildId}/bans/${userId}`, { reason });
  }

  unbanMember(guildId: Snowflake, userId: Snowflake): Promise<void> {
    return this.request("DELETE", `guilds/${guildId}/bans/${userId}`);
  }

  listBans(guildId: Snowflake): Promise<Ban[]> {
    return this.request("GET", `guilds/${guildId}/bans`);
  }

  listInvites(guildId: Snowflake): Promise<GuildInvite[]> {
    return this.request("GET", `guilds/${guildId}/invites`);
  }

  revokeInvite(code: string): Promise<void> {
    // The code becomes a path segment: refuse anything that is not a plain code.
    if (!/^[A-Za-z0-9]+$/.test(code)) {
      return Promise.reject(new ApiError(404, "NOT_FOUND"));
    }
    return this.request("DELETE", `invites/${code}`);
  }

  /** Newest first; `before` pages back from an entry id. */
  listAuditLog(guildId: Snowflake, before?: Snowflake): Promise<AuditLogEntry[]> {
    const query = new URLSearchParams({ limit: String(AUDIT_LOG_PAGE_SIZE) });
    if (before) {
      query.set("before", before);
    }
    return this.request("GET", `guilds/${guildId}/audit-log?${query}`);
  }

  leaveGuild(guildId: Snowflake): Promise<void> {
    return this.request("DELETE", `guilds/${guildId}/members/@me`);
  }

  listMembers(guildId: Snowflake): Promise<Member[]> {
    return this.request("GET", `guilds/${guildId}/members`);
  }

  listMessages(channelId: Snowflake, before?: Snowflake, limit = HISTORY_PAGE_SIZE): Promise<Message[]> {
    const query = new URLSearchParams({ limit: String(limit) });
    if (before) {
      query.set("before", before);
    }
    return this.request("GET", `channels/${channelId}/messages?${query}`);
  }

  sendMessage(
    channelId: Snowflake,
    content: string,
    nonce: string,
    replyToId: Snowflake | null = null,
    attachmentIds: readonly Snowflake[] = [],
    poll: NewPoll | null = null,
    checklist: NewChecklist | null = null,
    progressBar: NewProgressBar | null = null,
    roleMenu: NewRoleMenu | null = null,
  ): Promise<Message> {
    const body: SendMessageRequest = {
      content,
      reply_to_id: replyToId,
      nonce,
      ...(attachmentIds.length > 0 ? { attachment_ids: [...attachmentIds] } : {}),
      ...(poll ? { poll } : {}),
      ...(checklist ? { checklist } : {}),
      ...(progressBar ? { progress_bar: progressBar } : {}),
      ...(roleMenu ? { role_menu: roleMenu } : {}),
    };
    return this.request("POST", `channels/${channelId}/messages`, body);
  }

  /** A copy of `origin` posted in `channelId` (ADR-0039); the instance fills its content and files. */
  forwardMessage(channelId: Snowflake, origin: ForwardOrigin, nonce: string): Promise<Message> {
    const body: SendMessageRequest = { content: "", forwarded_from: origin, nonce };
    return this.request("POST", `channels/${channelId}/messages`, body);
  }

  /** One file, sent as the raw body; its id goes into a message within the hour (ADR-0020). */
  uploadAttachment(channelId: Snowflake, file: File, signal: AbortSignal): Promise<Attachment> {
    // The name travels in a header, never in the URL: proxy logs must not hold file names.
    return this.sendFile(
      "POST",
      `channels/${channelId}/attachments`,
      file,
      { "X-Mellow-File-Name": encodeURIComponent(file.name) },
      signal,
    );
  }

  /** The picture as the raw body; the instance resizes and compresses it before answering (ADR-0021). */
  setProfileImage(kind: ProfileImageKind, file: File, crop: PictureCrop | null): Promise<CurrentUser> {
    const query = pictureCropQuery(crop, kind === "banner" ? "banner" : "square");
    return this.sendFile("PUT", `users/@me/${kind}${query}`, file);
  }

  removeProfileImage(kind: ProfileImageKind): Promise<CurrentUser> {
    return this.request("DELETE", `users/@me/${kind}`);
  }

  /** "About me" and links (ADR-0050); `NOT_FOUND` for someone the reader shares nothing with. */
  userProfile(userId: Snowflake): Promise<UserProfile> {
    return this.request("GET", `users/${userId}/profile`);
  }

  updateMyProfile(request: UpdateUserProfileRequest): Promise<UserProfile> {
    return this.request("PUT", "users/@me/profile", request);
  }

  /** The picture as the raw body, its centred square kept; it replaces an emoji (ADR-0050). */
  setRoleIconPicture(guildId: Snowflake, roleId: Snowflake, file: File): Promise<Role> {
    return this.sendFile("PUT", `guilds/${guildId}/roles/${roleId}/icon`, file);
  }

  setRoleIconEmoji(guildId: Snowflake, roleId: Snowflake, emoji: string): Promise<Role> {
    return this.request("PUT", `guilds/${guildId}/roles/${roleId}/icon/emoji`, { unicode_emoji: emoji });
  }

  removeRoleIcon(guildId: Snowflake, roleId: Snowflake): Promise<Role> {
    return this.request("DELETE", `guilds/${guildId}/roles/${roleId}/icon`);
  }

  /**
   * `extraHeaders` may replace the generic `Content-Type`. Fails with `NETWORK` when `signal`
   * aborts or the upload outlives `uploadTimeoutMilliseconds`.
   */
  private async sendFile<T>(
    method: string,
    path: string,
    file: Blob,
    extraHeaders: Record<string, string> = {},
    signal?: AbortSignal,
  ): Promise<T> {
    // `AbortSignal.any` is too recent for the browsers Vite builds for: joined by hand, as in klipy.ts.
    const request = new AbortController();
    const abortRequest = () => request.abort();
    signal?.addEventListener("abort", abortRequest, { once: true });
    const timeout = setTimeout(abortRequest, uploadTimeoutMilliseconds(file.size));
    try {
      return await this.sendFileWithSignal<T>(method, path, file, extraHeaders, request.signal);
    } finally {
      clearTimeout(timeout);
      signal?.removeEventListener("abort", abortRequest);
    }
  }

  private async sendFileWithSignal<T>(
    method: string,
    path: string,
    file: Blob,
    extraHeaders: Record<string, string>,
    signal: AbortSignal,
  ): Promise<T> {
    let response: Response;
    try {
      response = await fetch(`/api/v1/${path}`, {
        method,
        headers: {
          [SESSION_TRANSPORT_HEADER]: "cookie",
          "Content-Type": "application/octet-stream",
          ...extraHeaders,
        },
        body: file,
        credentials: "same-origin",
        signal,
      });
    } catch {
      throw new ApiError(0, "NETWORK");
    }
    if (response.status === 413) {
      throw new ApiError(413, "FILE_TOO_LARGE");
    }
    if (!response.ok) {
      const code = await response
        .json()
        .then((error: { code?: ApiErrorCode }) => error.code ?? "INTERNAL")
        .catch(() => "INTERNAL" as const);
      throw new ApiError(response.status, code);
    }
    return (await response.json()) as T;
  }

  editMessage(channelId: Snowflake, messageId: Snowflake, content: string): Promise<Message> {
    return this.request("PATCH", `channels/${channelId}/messages/${messageId}`, { content });
  }

  deleteMessage(channelId: Snowflake, messageId: Snowflake): Promise<void> {
    return this.request("DELETE", `channels/${channelId}/messages/${messageId}`);
  }

  /** Deletes the channel's newest messages passing the filters, or with `dry_run` counts them (ADR-0068). */
  purgeMessages(channelId: Snowflake, request: PurgeMessagesRequest): Promise<PurgeMessagesResult> {
    return this.request("POST", `channels/${channelId}/messages/purge`, request);
  }

  /** Idempotent: reacting twice with one emoji changes nothing. */
  addReaction(channelId: Snowflake, messageId: Snowflake, emoji: string): Promise<void> {
    return this.request("PUT", `${reactionsPath(channelId, messageId, emoji)}/@me`);
  }

  removeOwnReaction(channelId: Snowflake, messageId: Snowflake, emoji: string): Promise<void> {
    return this.request("DELETE", `${reactionsPath(channelId, messageId, emoji)}/@me`);
  }

  /** A moderator removes someone else's reaction. */
  removeUserReaction(channelId: Snowflake, messageId: Snowflake, emoji: string, userId: Snowflake): Promise<void> {
    return this.request("DELETE", `${reactionsPath(channelId, messageId, emoji)}/${userId}`);
  }

  /** A moderator removes every reaction of the message. */
  removeAllReactions(channelId: Snowflake, messageId: Snowflake): Promise<void> {
    return this.request("DELETE", reactionsPath(channelId, messageId));
  }

  /** Who reacted with this emoji, by ascending id: the first page only. */
  listReactingUsers(channelId: Snowflake, messageId: Snowflake, emoji: string): Promise<PublicUser[]> {
    const query = new URLSearchParams({ limit: String(REACTING_USERS_PAGE_SIZE) });
    return this.request("GET", `${reactionsPath(channelId, messageId, emoji)}?${query}`);
  }

  /** Idempotent; a single-choice poll moves the vote here (ADR-0043). */
  addPollVote(channelId: Snowflake, messageId: Snowflake, answerId: number): Promise<void> {
    return this.request("PUT", `${pollAnswerPath(channelId, messageId, answerId)}/votes/@me`);
  }

  removePollVote(channelId: Snowflake, messageId: Snowflake, answerId: number): Promise<void> {
    return this.request("DELETE", `${pollAnswerPath(channelId, messageId, answerId)}/votes/@me`);
  }

  /** Who voted for this answer, by ascending id, after `after` when given. */
  listPollVoters(channelId: Snowflake, messageId: Snowflake, answerId: number, after?: Snowflake): Promise<PublicUser[]> {
    const query = new URLSearchParams({ limit: String(POLL_VOTERS_PAGE_SIZE) });
    if (after) {
      query.set("after", after);
    }
    return this.request("GET", `${pollAnswerPath(channelId, messageId, answerId)}/voters?${query}`);
  }

  /** Its author ends the poll now; the instance's `MESSAGE_UPDATE` carries `ended_at`. */
  endPoll(channelId: Snowflake, messageId: Snowflake): Promise<void> {
    return this.request("POST", `channels/${channelId}/messages/${messageId}/poll/end`);
  }

  /** Ticks or unticks an item (ADR-0047); idempotent. Answers the checklist as it is now. */
  setChecklistItemTicked(
    channelId: Snowflake,
    messageId: Snowflake,
    itemId: number,
    isTicked: boolean,
  ): Promise<Checklist> {
    return this.request(isTicked ? "PUT" : "DELETE", `${checklistItemPath(channelId, messageId, itemId)}/check`);
  }

  /** Its author or a moderator adds an item at the end. */
  addChecklistItem(channelId: Snowflake, messageId: Snowflake, text: string): Promise<Checklist> {
    return this.request("POST", `channels/${channelId}/messages/${messageId}/checklist/items`, { text });
  }

  renameChecklistItem(channelId: Snowflake, messageId: Snowflake, itemId: number, text: string): Promise<Checklist> {
    return this.request("PATCH", checklistItemPath(channelId, messageId, itemId), { text });
  }

  /** Never the last item: the instance refuses it. */
  removeChecklistItem(channelId: Snowflake, messageId: Snowflake, itemId: number): Promise<Checklist> {
    return this.request("DELETE", checklistItemPath(channelId, messageId, itemId));
  }

  /** Its author or a moderator replaces the label and value (ADR-0047). */
  updateProgressBar(channelId: Snowflake, messageId: Snowflake, bar: NewProgressBar): Promise<ProgressBar> {
    return this.request("PATCH", `channels/${channelId}/messages/${messageId}/progress-bar`, bar);
  }

  /** A manager replaces the whole role menu (ADR-0069) and becomes its granter. Answers it as it is now. */
  updateRoleMenu(channelId: Snowflake, messageId: Snowflake, roleMenu: NewRoleMenu): Promise<RoleMenu> {
    return this.request("PUT", `channels/${channelId}/messages/${messageId}/role-menu`, roleMenu);
  }

  /** A manager closes the menu, or opens it again. */
  setRoleMenuClosed(channelId: Snowflake, messageId: Snowflake, isClosed: boolean): Promise<RoleMenu> {
    return this.request(isClosed ? "PUT" : "DELETE", `channels/${channelId}/messages/${messageId}/role-menu/closed`);
  }

  /** The reader takes (`isTaken`) or gives back one of the menu's roles; idempotent. Answers their roles after. */
  setRoleMenuRoleTaken(channelId: Snowflake, messageId: Snowflake, roleId: Snowflake, isTaken: boolean): Promise<MemberRoles> {
    return this.request(isTaken ? "PUT" : "DELETE", `channels/${channelId}/messages/${messageId}/role-menu/roles/${roleId}`);
  }

  /** Searches a server's channels the user can read, or with `guildId` null their conversations. */
  searchMessages(guildId: Snowflake | null, query: MessageSearchQuery): Promise<MessageSearchResults> {
    // A POST, so the query text never shows in URLs and access logs.
    const path = guildId === null ? "users/@me/messages/search" : `guilds/${guildId}/messages/search`;
    return this.request("POST", path, query);
  }

  /** The most recently pinned first. */
  listPins(channelId: Snowflake): Promise<Message[]> {
    return this.request("GET", `channels/${channelId}/pins`);
  }

  pinMessage(channelId: Snowflake, messageId: Snowflake): Promise<void> {
    return this.request("PUT", `channels/${channelId}/pins/${messageId}`);
  }

  unpinMessage(channelId: Snowflake, messageId: Snowflake): Promise<void> {
    return this.request("DELETE", `channels/${channelId}/pins/${messageId}`);
  }

  acknowledge(channelId: Snowflake, messageId: Snowflake): Promise<void> {
    // keepalive: the flush on a hiding tab must survive the tab closing right after.
    return this.request("PUT", `channels/${channelId}/read-state`, { last_read_message_id: messageId }, { keepalive: true });
  }

  startTyping(channelId: Snowflake): Promise<void> {
    return this.request("POST", `channels/${channelId}/typing`);
  }

  /** A new group with these friends of the caller (ADR-0026). */
  createGroupConversation(recipientIds: Snowflake[], name: string): Promise<DirectMessageChannel> {
    return this.request("POST", "group-conversations", { recipient_ids: recipientIds, name });
  }

  /** An empty name clears it. */
  renameGroupConversation(channelId: Snowflake, name: string): Promise<DirectMessageChannel> {
    return this.request("PATCH", `group-conversations/${channelId}`, { name });
  }

  /** Adds a friend of the caller's. */
  addGroupParticipant(channelId: Snowflake, userId: Snowflake): Promise<DirectMessageChannel> {
    return this.request("PUT", `group-conversations/${channelId}/recipients/${userId}`);
  }

  /** Removing oneself leaves the group; only its owner removes others. */
  removeGroupParticipant(channelId: Snowflake, userId: Snowflake): Promise<void> {
    return this.request("DELETE", `group-conversations/${channelId}/recipients/${userId}`);
  }

  /** Archives a conversation for the caller alone, or brings it back (ADR-0070). */
  setConversationArchived(channelId: Snowflake, isArchived: boolean): Promise<void> {
    return this.request(isArchived ? "PUT" : "DELETE", `conversations/${channelId}/archive`);
  }

  /** Deletes a conversation for everyone, with its messages and files (ADR-0070). */
  deleteConversation(channelId: Snowflake): Promise<void> {
    return this.request("DELETE", `conversations/${channelId}`);
  }

  listRelationships(): Promise<Relationship[]> {
    return this.request("GET", "users/@me/relationships");
  }

  /** Asks them to be friends, or accepts their request; a missing account or a block is `NOT_FOUND`. */
  sendFriendRequest(target: FriendRequestTarget): Promise<Relationship> {
    return this.request("POST", "users/@me/relationships", target);
  }

  /** `friend` accepts their request; `blocked` blocks them. */
  setRelationship(userId: Snowflake, kind: "friend" | "blocked"): Promise<Relationship> {
    return this.request("PUT", `users/@me/relationships/${userId}`, { kind });
  }

  /** Removes a friend, refuses or cancels a request, or unblocks. */
  removeRelationship(userId: Snowflake): Promise<void> {
    return this.request("DELETE", `users/@me/relationships/${userId}`);
  }

  /**
   * Starts the conversation's call, or answers the one going on (ADR-0062); the caller then joins
   * it with `voice_join` on the conversation's id. `CONFLICT`: an unanswered call of theirs rings.
   */
  startCall(channelId: Snowflake): Promise<Call> {
    return this.request("POST", `channels/${channelId}/call`);
  }

  /** Stops the call ringing on all the user's devices; they may still join it later. */
  declineCall(channelId: Snowflake): Promise<void> {
    return this.request("POST", `channels/${channelId}/call/decline`);
  }

  openDirectMessage(recipientId: Snowflake): Promise<DirectMessageChannel> {
    return this.request("POST", "users/@me/channels", { recipient_id: recipientId });
  }

  /** What this browser needs to call Klipy (ADR-0042); `NOT_FOUND` when the instance has no GIFs. */
  gifSettings(): Promise<GifSettings> {
    return this.request("GET", "gifs/settings");
  }

  /** The member's starred GIFs, as Klipy slugs, newest first. */
  listGifFavourites(): Promise<string[]> {
    return this.request("GET", "users/@me/gif-favourites");
  }

  /** `CONFLICT` past `MAXIMUM_GIF_FAVOURITES`. */
  addGifFavourite(slug: string): Promise<void> {
    return this.request("PUT", `users/@me/gif-favourites/${encodeURIComponent(slug)}`);
  }

  removeGifFavourite(slug: string): Promise<void> {
    return this.request("DELETE", `users/@me/gif-favourites/${encodeURIComponent(slug)}`);
  }
}

/**
 * The part kept from an icon, an avatar or a banner, in whole pixels of the picture as the browser
 * shows it: `width` wide, and as tall as its shape makes it (a square, or the banner's band).
 */
export interface PictureCrop {
  x: number;
  y: number;
  width: number;
}

/**
 * The query of an icon or avatar upload (`IconCropQuery`, a square of side `crop_size`) or of a
 * banner upload (`BannerCropQuery`, `crop_width` wide). No crop lets the instance keep the largest
 * centred part.
 */
export function pictureCropQuery(crop: PictureCrop | null, shape: "square" | "banner"): string {
  if (crop === null) {
    return "";
  }
  const query = new URLSearchParams({
    crop_x: String(crop.x),
    crop_y: String(crop.y),
    [shape === "square" ? "crop_size" : "crop_width"]: String(crop.width),
  });
  return `?${query}`;
}

/** 32 hex characters, like the client core's `generate_message_nonce`. */
export function generateMessageNonce(): string {
  const bytes = crypto.getRandomValues(new Uint8Array(16));
  return Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0")).join("");
}

function checklistItemPath(channelId: Snowflake, messageId: Snowflake, itemId: number): string {
  return `channels/${channelId}/messages/${messageId}/checklist/items/${itemId}`;
}

function pollAnswerPath(channelId: Snowflake, messageId: Snowflake, answerId: number): string {
  return `channels/${channelId}/messages/${messageId}/poll/answers/${answerId}`;
}

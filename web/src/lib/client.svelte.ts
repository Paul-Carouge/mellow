// What the web client knows and does: the same model as `mellow-client-core` (state reducer,
// outbox, history pages), kept in Svelte runes so components re-render from it.

import { tick } from "svelte";
import { SvelteMap, SvelteSet } from "svelte/reactivity";

import { strings } from "../i18n";
import {
  ApiError,
  HISTORY_PAGE_SIZE,
  MAXIMUM_HISTORY_PAGE_SIZE,
  type FriendRequestTarget,
  type InviteLimits,
  type PictureCrop,
  type ProfileImageKind,
  RestClient,
  type RoleChanges,
  generateMessageNonce,
} from "./api";
import {
  type CallPhase,
  type CallStartFailure,
  callPhase,
  callStartFailureOf,
  incomingCallsOf,
  localRingMilliseconds,
  ringKeyOf,
} from "./calls";
import { isNewerClientServed, runningEntryScriptPath } from "./client-version";
import { GatewayConnection, type GatewayUpdate } from "./gateway";
import { channelSections } from "./channels";
import { CustomEmojiLibrary } from "./custom-emoji-library.svelte";
import { reactionKey, withEmojiFrom, withReactionAdded, withReactionRemoved, withoutEmoji } from "./reactions";
import { newestTracker, withItemTick } from "./checklists";
import { ownVoteChangesForChoice, withPollVote } from "./polls";
import { type MentionReader, doesMessageMentionReader } from "./reader-mentions";
import { Relationships } from "./relationships.svelte";
import type { TwoFactorChallenge } from "./protocol";
import {
  type Attachment,
  type Call,
  type Channel,
  type ChannelKind,
  type ChannelPlacement,
  type Checklist,
  type ClientFrame,
  type GifSettings,
  type ChosenStatus,
  type CurrentUser,
  type CustomEmoji,
  type DirectMessageChannel,
  type Guild,
  type InitialCategory,
  type GatewayEvent,
  type Invite,
  type InvitePreview,
  type Member,
  type Message,
  type MessageSearchQuery,
  type MessageSearchResults,
  type NewChecklist,
  type NewPoll,
  type NewProgressBar,
  type NewRoleMenu,
  type PermissionBits,
  type PermissionOverwrite,
  type Presence,
  type PresenceStatus,
  type ProgressBar,
  type PublicUser,
  type PurgeMessagesRequest,
  type ReactionSummary,
  type Ready,
  type Relationship,
  type RelationshipKind,
  type Role,
  type RoleMenu,
  type Snowflake,
  type SoundboardSound,
  type UpdateUserProfileRequest,
  type UserProfile,
  type VoiceState,
  DIRECT_MESSAGE_PERMISSIONS,
  MAXIMUM_COUNTED_UNREAD_MENTIONS,
  compareSnowflakes,
  computeChannelPermissions,
} from "./protocol";
import type { SoundboardBlock } from "./soundboard";
import { type SoundIndicator, SoundboardSession } from "./soundboard-session.svelte";
import { type ConversationRemoval, conversationRemoval } from "./conversations";
import { participantChange } from "./voice";
import { BROWSER_VOICE_PORTS } from "./voice-browser";
import { type VoicePorts, VoiceSession } from "./voice-session.svelte";

const MAXIMUM_CACHED_MESSAGES_PER_CHANNEL = 500;
const TYPING_INDICATOR_LIFETIME_MILLISECONDS = 8_000;
const TYPING_SEND_INTERVAL_MILLISECONDS = 5_000;
/** A busy channel moves the read position on every message: the server hears the newest once per delay. */
const READ_STATE_SEND_DELAY_MILLISECONDS = 1_000;
/** 1 000 messages back: the list renders every cached message, so further means scrolling up. */
const MAXIMUM_PAGES_LOADED_TO_REACH_A_MESSAGE = 10;
export const MAXIMUM_MESSAGES_LOADED_TO_REACH_A_MESSAGE = MAXIMUM_PAGES_LOADED_TO_REACH_A_MESSAGE * MAXIMUM_HISTORY_PAGE_SIZE;

/** How `loadHistoryUntilMessage` ended: `left` when another channel opened meanwhile. */
export type HistoryReach = "loaded" | "missing" | "too-far" | "failed" | "left";

/** `unreachable`: the instance did not answer at launch, so whether a session exists is unknown. */
export type ConnectionStatus = "signed-out" | "unreachable" | "connecting" | "connected" | "reconnecting";

/** Refusals a retry would meet again: such a message stays failed instead of blocking the others. */
const REFUSED_FOR_GOOD: ReadonlySet<ApiError["code"]> = new Set([
  "VALIDATION_FAILED",
  "NOT_FOUND",
  "MISSING_PERMISSIONS",
  "LIMIT_REACHED",
]);

/** What a channel's settings change; `user_limit: null` makes a voice channel unlimited. */
export interface ChannelChanges {
  name?: string;
  topic?: string;
  user_limit?: number | null;
  /** A voice channel's bitrate, in bits per second. */
  bitrate?: number;
}

export interface PendingMessage {
  nonce: string;
  channelId: Snowflake;
  content: string;
  replyToId: Snowflake | null;
  /** Uploaded already; they stay sendable for an hour (ADR-0020). */
  attachments: Attachment[];
  /** A poll goes alone: no text, files or reply (ADR-0043). */
  poll: NewPoll | null;
  /** A checklist or a progress bar goes alone too (ADR-0047). */
  checklist?: NewChecklist;
  progressBar?: NewProgressBar;
  /** A role menu goes alone too (ADR-0069). */
  roleMenu?: NewRoleMenu;
  status: "sending" | "failed";
  /** Why the last attempt failed, shown under "Not sent."; absent while sending. */
  failureReason?: string;
}

/** A channel's pinned messages, newest pin first, as far as the client has asked for them. */
export type PinnedMessages =
  | { status: "loading" }
  | { status: "failed" }
  | { status: "loaded"; messages: Message[] };

/** What a channel's visit counts as new: after the last read message, up to the newest at opening. */
export interface UnreadMarker {
  lastReadMessageId: Snowflake;
  newestAtOpenMessageId: Snowflake;
}

/** Text shown to people: built from the error code, never from the instance's own message. */
export function describeError(error: unknown, summary: string): string {
  return strings.errors.withReason(summary, errorReason(error));
}

/** Why a request failed, as a sentence end ("the instance refused what was entered."). */
export function errorReason(error: unknown): string {
  if (!(error instanceof ApiError)) {
    return strings.errors.unknownReason;
  }
  const reasons: Partial<Record<ApiError["code"], string>> = strings.errors.reasons;
  return reasons[error.code] ?? strings.errors.unknownReason;
}

export class MellowClient {
  status = $state<ConnectionStatus>("signed-out");
  /** The instance serves a newer build of this client (deployed while the page stayed open). */
  isNewerClientAvailable = $state(false);
  user = $state<CurrentUser | null>(null);
  guilds = $state<Guild[]>([]);
  /** Most recent activity first. */
  conversations = $state<DirectMessageChannel[]>([]);
  messagesByChannel = new SvelteMap<Snowflake, Message[]>();
  /** Channels whose first message is cached: nothing older to fetch. */
  reachedStartChannelIds = new SvelteSet<Snowflake>();
  membersByGuild = new SvelteMap<Snowflake, Member[]>();
  /** What others see of each user online now; absent users are offline. */
  presenceByUserId = new SvelteMap<Snowflake, Presence>();
  /** Friends, requests and blocks (ADR-0025). */
  readonly relationships: Relationships;
  lastReadByChannel = new SvelteMap<Snowflake, Snowflake>();
  /** The read position the server confirmed, per channel; behind `lastReadByChannel` until sent. */
  private readOnServerByChannel = new Map<Snowflake, Snowflake>();
  /** Channels read further than the server knows; kept after a failed send so the next one retries. */
  private unsentReadChannelIds = new Set<Snowflake>();
  private readStateSendTimer: ReturnType<typeof setTimeout> | null = null;
  /**
   * Each channel's newest message as far as this session knows (`Ready.channel_unreads`, then
   * `MESSAGE_CREATE`), so a channel never opened still shows unread. Kept apart from the guild
   * snapshots, which `GUILD_CREATE` and `CHANNEL_UPDATE` replace.
   */
  private newestMessageIdByChannel = new SvelteMap<Snowflake, Snowflake>();
  /**
   * Unread messages that mention the user (in a conversation: unread messages from others), from
   * `Ready.channel_unreads`, then counted live; absent means none.
   */
  private mentionCountByChannel = new SvelteMap<Snowflake, number>();
  /**
   * Each channel's newest message when the server built `Ready`. The gateway replays what was
   * committed while it did, and `Ready` already counted those: a replayed message at or below
   * this id is cached but not counted again. Not reactive: it never drives the interface.
   */
  private newestCountedByReady = new Map<Snowflake, Snowflake>();
  /** `Ready` carried `channel_unreads`: the server fills `Message.mention_ids`, absent when empty. */
  doesServerFindMentions = $state(false);
  /**
   * The last message read before the open channel was opened, while that visit shows the "New"
   * divider and the jump bar (DESIGN.md §5.4). Opening the channel still marks it read at once.
   */
  unreadMarkers = new SvelteMap<Snowflake, UnreadMarker>();
  /** Set when a channel is opened; the first acknowledgement with messages decides its marker. */
  private isUnreadMarkerPending = false;
  /** `${channelId}:${userId}` → when the indicator expires. */
  typingUntil = new SvelteMap<string, number>();
  pendingMessages = $state<PendingMessage[]>([]);
  /** `null` is home (direct messages). */
  selectedGuildId = $state<Snowflake | null>(null);
  selectedChannelId = $state<Snowflake | null>(null);
  isLoadingOlder = $state(false);
  /** Their last history request failed: no automatic retry until "Try again" or the next `Ready`. */
  failedHistoryChannelIds = new SvelteSet<Snowflake>();
  failedMemberGuildIds = new SvelteSet<Snowflake>();
  /** Empty hides it; built with `describeError`. */
  signOutError = $state("");
  /** The instance ended the session (expired, or revoked from another device), not a sign-out
   * from this tab: the sign-in card says so. */
  hasSessionEndedByItself = $state(false);
  /** The gateway checks whether its socket survived a network change: not live until it answers. */
  isCheckingLink = $state(false);
  /**
   * The open conversation that closed under the user: they left it, its owner removed them
   * (ADR-0026), or someone deleted it for everyone (ADR-0070). The shell announces it once
   * Friends shows; cleared at sign-out.
   */
  closedConversation = $state<{ conversation: DirectMessageChannel; reason: "left" | "removed" | "deleted" } | null>(
    null,
  );
  /** Groups the user asked to leave: the gateway's delete may arrive before the answer. */
  private channelIdsBeingLeft = new Set<Snowflake>();
  /** Loaded when the pins panel opens; kept up to date by `MESSAGE_UPDATE` and deletions. */
  pinsByChannel = new SvelteMap<Snowflake, PinnedMessages>();
  /** `${messageId}:${emoji key}` of the user's reaction clicks still on their way. */
  private reactionsInFlight = new Set<string>();
  /** The polls (by message id) whose vote change from this user is still on its way. */
  private pollVotesInFlight = new Set<Snowflake>();
  /** Grows with each of the user's own `GUILD_MEMBER_UPDATE`s, so an older REST answer never undoes one. */
  private ownMemberUpdateGeneration = 0;
  /** The checklist items (`messageId:itemId`) whose tick from this user is still on its way. */
  private checklistTicksInFlight = new Set<string>();
  /** Channels whose pins changed while their list was loading: asked again once it arrives. */
  private pinsChangedWhileLoading = new Set<Snowflake>();
  /** Servers whose members changed while their list was loading: asked again once it arrives. */
  private membersChangedWhileLoading = new Set<Snowflake>();
  /**
   * Messages deleted this session: a history page or a send answer that left before the deletion
   * must not bring them back. Ids are never reused, so they are kept until sign-out.
   */
  private deletedMessageIds = new Set<Snowflake>();
  /** Bumped when the cache is emptied (`Ready`, sign-out): answers to older requests are dropped. */
  private historyGeneration = 0;

  private gateway: GatewayConnection | null = null;
  /** Before the first `Ready`, no selection exists yet: home then means "not chosen". */
  private hasReceivedReady = $state(false);
  /**
   * Called once per message new to this session (not a replay `Ready` already counted, not one
   * already cached), after the client state took it in: the notifier decides whether to tell.
   */
  onIncomingMessage: ((message: Message) => void) | null = null;
  /** Whether this user may create servers (`Ready.may_create_guilds`); `true` with servers that predate it. */
  mayCreateGuilds = $state(true);
  /** Klipy's key and this member's customer id (ADR-0042); null while unknown or when the instance has no GIFs. */
  gifSettings = $state<GifSettings | null>(null);
  /** `Ready.maximum_attachment_bytes`; null with servers that predate it, whose upload answer tells. */
  private readyMaximumAttachmentBytes: number | null = null;
  get maximumAttachmentBytes(): number | null {
    return this.readyMaximumAttachmentBytes;
  }

  /** Who is in which voice channel, by user (one connection each, ADR-0030), in join order. */
  voiceStatesByUserId = new SvelteMap<Snowflake, VoiceState>();
  /** People whose voice the instance hears now (`SPEAKING`); your own ring comes from `voice`. */
  speakingUserIds = new SvelteSet<Snowflake>();
  /** "Ana joined #general.": read out while you are in that channel. */
  voiceAnnouncement = $state("");
  /** The calls going on in the user's conversations, by conversation (ADR-0062). */
  callsByChannelId = new SvelteMap<Snowflake, Call>();
  /** `Ready.calls_enabled`: the instance knows calls and voice works; the call buttons hide otherwise. */
  isCallsEnabled = $state(false);
  /** Why the last call could not start, shown in the voice panel's slot until dismissed. */
  callProblem = $state<{ channelId: Snowflake; failure: CallStartFailure } | null>(null);
  /**
   * Ringings (`ringKeyOf`) this device stopped by itself: declined here, or rung for the whole
   * timeout on this device's clock. A late `CALL_UPDATE` that still lists the user, or a lost end
   * event, never brings the card back.
   */
  private silencedRingKeys = new SvelteSet<string>();
  /** One local timeout per ringing, so a card never outlives its 30 seconds. */
  private ringTimers = new Map<string, ReturnType<typeof setTimeout>>();
  /** Calls (by message id) that ended this session: a late answer to `startCall` cannot revive one. */
  private endedCallMessageIds = new Set<Snowflake>();
  /** Conversations whose call is being started: a second click waits for the first. */
  private callsBeingStarted = new Set<Snowflake>();
  /** Conversations whose call ended while it was being started, before this session knew it. */
  private callsEndedWhileStarting = new Set<Snowflake>();
  /** This tab's voice connection; it outlives navigation. */
  readonly voice: VoiceSession;
  /** Every custom emoji this user may load, and the servers' list edits (ADR-0028). */
  readonly customEmojis: CustomEmojiLibrary;
  /** The soundboard's indicators, cooldown and plays (ADR-0032). */
  readonly soundboard: SoundboardSession;

  /** `rest` and the browser's voice side are injected by tests; settings pages read lists (bans, invites, the log) through `rest`. */
  constructor(
    readonly rest: RestClient = new RestClient(),
    voicePorts: Omit<VoicePorts, "sendFrame"> = BROWSER_VOICE_PORTS,
  ) {
    // Only on an identified session: a frame before `ready` or `resumed` would be refused.
    const sendFrame = (frame: ClientFrame) => this.status === "connected" && (this.gateway?.send(frame) ?? false);
    this.voice = new VoiceSession({ ...voicePorts, sendFrame });
    this.voice.isMutedByDefault = (userId) => this.isMutedByDefaultInThisCall(userId);
    this.relationships = new Relationships(rest);
    const updateGuild = (guildId: Snowflake, change: (guild: Guild) => Guild) => this.updateGuild(guildId, change);
    this.customEmojis = new CustomEmojiLibrary({ rest, guilds: () => this.guilds, updateGuild });
    this.soundboard = new SoundboardSession({
      rest,
      voice: this.voice,
      currentUserId: () => this.user?.id ?? null,
      voiceChannel: () => this.voiceChannel,
      voiceStateOf: (userId) => this.voiceStatesByUserId.get(userId),
      channelPermissions: (channelId) => this.myChannelPermissions(channelId),
      sendFrame,
      guilds: () => this.guilds,
      updateGuild,
    });
  }
  private lastTypingSentAt = 0;
  private requestedHistory = new Set<Snowflake>();
  /** The open channel while its list shows the latest message (`noteReaderAtLatest`); not reactive. */
  private readerAtLatestChannelId: Snowflake | null = null;
  private requestedMembers = new Set<Snowflake>();

  get selectedGuild(): Guild | null {
    return this.guilds.find((guild) => guild.id === this.selectedGuildId) ?? null;
  }

  get selectedChannel(): Channel | null {
    return this.selectedGuild?.channels.find((channel) => channel.id === this.selectedChannelId) ?? null;
  }

  get selectedConversation(): DirectMessageChannel | null {
    if (this.selectedGuildId !== null) {
      return null;
    }
    return this.conversations.find((channel) => channel.id === this.selectedChannelId) ?? null;
  }

  /** Home with no conversation open shows the Friends space, as on Discord (ADR-0025). */
  get isFriendsSpaceOpen(): boolean {
    return this.hasReceivedReady && this.selectedGuildId === null && this.selectedConversation === null;
  }

  /** What the signed-in user may do in a channel, only to adapt the interface (ADR-0014); `null`
   * for an unknown channel. */
  myChannelPermissions(channelId: Snowflake): PermissionBits | null {
    if (this.conversations.some((channel) => channel.id === channelId)) {
      return DIRECT_MESSAGE_PERMISSIONS;
    }
    const userId = this.user?.id;
    for (const guild of this.guilds) {
      const channel = guild.channels.find((candidate) => candidate.id === channelId);
      if (channel && userId) {
        return computeChannelPermissions(
          guild.my_permissions,
          guild.id,
          userId,
          guild.my_role_ids,
          channel.permission_overwrites,
        );
      }
    }
    return null;
  }

  messages(channelId: Snowflake): Message[] {
    return this.messagesByChannel.get(channelId) ?? [];
  }

  hasUnread(channelId: Snowflake): boolean {
    const cached = this.messages(channelId).at(-1)?.id ?? null;
    const known = this.conversations.find((channel) => channel.id === channelId)?.last_message_id ?? null;
    const reported = this.newestMessageIdByChannel.get(channelId) ?? null;
    const newest = [cached, known, reported]
      .filter((id): id is Snowflake => id !== null)
      .sort(compareSnowflakes)
      .at(-1);
    if (!newest) {
      return false;
    }
    const lastRead = this.lastReadByChannel.get(channelId);
    return !lastRead || compareSnowflakes(newest, lastRead) > 0;
  }

  mentionCount(channelId: Snowflake): number {
    return this.mentionCountByChannel.get(channelId) ?? 0;
  }

  /** The red count on a server: the sum of its visible channels. */
  guildMentionCount(guild: Guild): number {
    return guild.channels.reduce((sum, channel) => sum + this.mentionCount(channel.id), 0);
  }

  /** The red count on Home: the sum of the conversations. */
  conversationsMentionCount(): number {
    return this.conversations.reduce((sum, conversation) => sum + this.mentionCount(conversation.id), 0);
  }

  typingUserIds(channelId: Snowflake, now: number): Snowflake[] {
    const prefix = `${channelId}:`;
    return [...this.typingUntil.entries()]
      .filter(([key, until]) => key.startsWith(prefix) && until > now)
      .map(([key]) => key.slice(prefix.length))
      .filter((userId) => userId !== this.user?.id);
  }

  // --- Session -------------------------------------------------------------------------------

  /** The resume under way, which a click on "Try again" joins instead of starting another. */
  private storedSessionResume: Promise<void> | null = null;

  /**
   * Resumes the session cookie's session, if the instance still accepts it. At launch the instance
   * is asked at once, in parallel with the strings, and the gateway opens once `beforeConnecting`
   * (the strings) is there: its events are shown and announced with them.
   */
  resumeStoredSession(beforeConnecting: Promise<unknown> = Promise.resolve(), earlyAnswer?: Promise<Response>): Promise<void> {
    this.storedSessionResume ??= this.resumeStoredSessionOnce(beforeConnecting, earlyAnswer).finally(
      () => (this.storedSessionResume = null),
    );
    return this.storedSessionResume;
  }

  private async resumeStoredSessionOnce(beforeConnecting: Promise<unknown>, earlyAnswer?: Promise<Response>): Promise<void> {
    try {
      this.user = await this.rest.currentUser(earlyAnswer);
    } catch (error) {
      // No session, or an expired one: the sign-in screen stays. An instance that did not answer
      // may still hold a session, so signing in again would only add one.
      this.status = error instanceof ApiError && error.needsNewLogin ? "signed-out" : "unreachable";
      return;
    }
    await beforeConnecting;
    this.connect();
  }

  /** Signs in, or returns the challenge whose code `completeTwoFactorSignIn` sends (ADR-0049). */
  async signIn(login: string, password: string): Promise<TwoFactorChallenge | null> {
    const answer = await this.rest.login(login, password);
    if ("two_factor_token" in answer) {
      return answer;
    }
    this.user = answer.user;
    this.connect();
    return null;
  }

  async completeTwoFactorSignIn(challenge: TwoFactorChallenge, code: string): Promise<void> {
    this.user = (await this.rest.completeTwoFactorSignIn(challenge.two_factor_token, code)).user;
    this.connect();
  }

  async register(username: string, email: string, password: string): Promise<void> {
    this.user = (await this.rest.register(username, email, password)).user;
    this.connect();
  }

  /** The session cookie can only be revoked by the instance: if it cannot be reached, the session
   * stays, or the next page load would sign back in on a shared computer. */
  async signOut(): Promise<void> {
    this.signOutError = "";
    try {
      await this.rest.logout();
    } catch (error) {
      if (!(error instanceof ApiError && error.needsNewLogin)) {
        this.signOutError = describeError(error, strings.settings.signOutFailed);
        return;
      }
    }
    this.endSession(false);
  }

  /** Skips the wait before the next attempt; an attempt already under way goes on. */
  reconnectNow(): void {
    this.gateway?.reconnectNow();
  }

  private connect(): void {
    this.gateway?.close();
    this.hasSessionEndedByItself = false;
    this.isCheckingLink = false;
    this.status = "connecting";
    this.gateway = new GatewayConnection(
      "",
      (update) => this.applyGatewayUpdate(update),
      () => this.isTokenRefused(),
    );
    this.gateway.open();
  }

  private async checkForNewerClient(): Promise<void> {
    // Tests run without a document.
    const runningEntry = typeof document === "undefined" ? null : runningEntryScriptPath();
    // Only ever set: a later check that could not read the page must not hide a known update.
    if (runningEntry !== null && !this.isNewerClientAvailable && (await isNewerClientServed(runningEntry))) {
      this.isNewerClientAvailable = true;
    }
  }

  private async isTokenRefused(): Promise<boolean> {
    try {
      await this.rest.currentUser();
      return false;
    } catch (error) {
      return error instanceof ApiError && error.needsNewLogin;
    }
  }

  private endSession(hasEndedByItself: boolean): void {
    this.hasSessionEndedByItself = hasEndedByItself;
    this.voice.end();
    this.voiceStatesByUserId.clear();
    this.speakingUserIds.clear();
    this.soundboard.clearIndicators();
    this.voiceAnnouncement = "";
    this.callsByChannelId.clear();
    this.isCallsEnabled = false;
    this.callProblem = null;
    this.silencedRingKeys.clear();
    for (const timer of this.ringTimers.values()) {
      clearTimeout(timer);
    }
    this.ringTimers.clear();
    this.endedCallMessageIds.clear();
    this.callsBeingStarted.clear();
    this.callsEndedWhileStarting.clear();
    this.gateway?.close();
    this.gateway = null;
    this.isCheckingLink = false;
    this.hasReceivedReady = false;
    this.signOutError = "";
    this.gifSettings = null;
    this.closedConversation = null;
    this.requestedHistory.clear();
    this.requestedMembers.clear();
    this.failedHistoryChannelIds.clear();
    this.failedMemberGuildIds.clear();
    this.status = "signed-out";
    this.user = null;
    this.guilds = [];
    this.conversations = [];
    this.pendingMessages = [];
    this.messagesByChannel.clear();
    this.reachedStartChannelIds.clear();
    this.membersByGuild.clear();
    this.presenceByUserId.clear();
    this.relationships.clear();
    this.lastReadByChannel.clear();
    this.readOnServerByChannel.clear();
    this.unsentReadChannelIds.clear();
    this.stopReadStateSendTimer();
    this.newestMessageIdByChannel.clear();
    this.mentionCountByChannel.clear();
    this.doesServerFindMentions = false;
    this.unreadMarkers.clear();
    this.typingUntil.clear();
    this.pinsByChannel.clear();
    this.deletedMessageIds.clear();
    this.historyGeneration += 1;
    this.selectedGuildId = null;
    this.selectedChannelId = null;
  }

  // --- Gateway -------------------------------------------------------------------------------

  private applyGatewayUpdate(update: GatewayUpdate): void {
    // Events flow during the check; the answer, a new socket or a sign-out ends it.
    this.isCheckingLink = update.kind === "checking-link" || (this.isCheckingLink && update.kind === "event");
    switch (update.kind) {
      case "ready":
        this.applyReady(update.ready);
        this.status = "connected";
        this.voice.noteGatewayReady();
        void this.resendFailedMessages();
        // An update restarts the instance, so every open page gets here right after it.
        void this.checkForNewerClient();
        break;
      case "event":
        this.applyEvent(update.event, Date.now());
        break;
      case "resumed":
        this.status = "connected";
        this.voice.noteGatewayResumed();
        this.retryFailedLoads();
        void this.resendFailedMessages();
        break;
      case "disconnected":
        this.status = "reconnecting";
        break;
      case "signed-out":
        this.endSession(true);
        break;
      case "checking-link":
      case "link-answered":
        break;
      default: {
        const unknown: never = update;
        throw new Error(`unhandled gateway update ${JSON.stringify(unknown)}`);
      }
    }
  }

  applyReady(ready: Ready): void {
    const wasHome = this.hasReceivedReady && this.selectedGuildId === null;
    this.hasReceivedReady = true;
    this.user = ready.user;
    this.mayCreateGuilds = ready.may_create_guilds ?? true;
    this.readyMaximumAttachmentBytes = ready.maximum_attachment_bytes ?? null;
    if (this.gifSettings === null) {
      void this.loadGifSettings(ready.user.id);
    }
    this.guilds = ready.guilds;
    const conversations = ready.direct_message_channels ?? [];
    // Kept while its first message is still unsent: `Ready` lists only conversations with one.
    for (const previous of this.conversations) {
      const hasPending = this.pendingMessages.some((pending) => pending.channelId === previous.id);
      if (hasPending && !conversations.some((channel) => channel.id === previous.id)) {
        conversations.push(previous);
      }
    }
    this.conversations = sortByLastActivity(conversations);
    const openChannelId = this.selectedChannelId;
    const openChannelMessages = openChannelId === null ? [] : this.messages(openChannelId);
    this.messagesByChannel.clear();
    this.historyGeneration += 1;
    this.reachedStartChannelIds.clear();
    this.membersByGuild.clear();
    this.requestedHistory.clear();
    // A reconnection that could not resume (the instance restarted) would empty the open channel
    // and reload it from its newest message, throwing the reader's place away: it stays on screen
    // while the same stretch is fetched again, then the fresh one takes its place in one go.
    const keptOldest = openChannelMessages[0];
    if (openChannelId !== null && keptOldest !== undefined && this.isKnownChannel(openChannelId)) {
      this.messagesByChannel.set(openChannelId, openChannelMessages);
      this.requestedHistory.add(openChannelId);
      void this.fetchOpenChannelAgain(openChannelId, openChannelMessages);
    }
    this.requestedMembers.clear();
    this.failedHistoryChannelIds.clear();
    this.failedMemberGuildIds.clear();
    this.presenceByUserId.clear();
    this.relationships.replaceAll(ready.relationships);
    const presences =
      ready.presences ?? ready.online_user_ids.map((userId): Presence => ({ user_id: userId, status: "online" }));
    for (const presence of presences) {
      this.presenceByUserId.set(presence.user_id, presence);
    }
    // Pins may have changed while the link was down; the panel asks again when it opens.
    this.pinsByChannel.clear();
    // A read not sent yet is newer than `Ready` knows: it stays, and goes out with the next send.
    const unsentReads = [...this.unsentReadChannelIds].map((channelId) => [channelId, this.lastReadByChannel.get(channelId)] as const);
    this.lastReadByChannel.clear();
    this.readOnServerByChannel.clear();
    this.unsentReadChannelIds.clear();
    for (const state of ready.read_states) {
      this.lastReadByChannel.set(state.channel_id, state.last_read_message_id);
      this.readOnServerByChannel.set(state.channel_id, state.last_read_message_id);
    }
    for (const [channelId, unsent] of unsentReads) {
      const onServer = this.lastReadByChannel.get(channelId);
      if (unsent && this.isKnownChannel(channelId) && (!onServer || compareSnowflakes(unsent, onServer) > 0)) {
        this.lastReadByChannel.set(channelId, unsent);
        this.unsentReadChannelIds.add(channelId);
        this.scheduleReadStateSend();
      }
    }
    this.doesServerFindMentions = ready.channel_unreads !== undefined;
    this.newestMessageIdByChannel.clear();
    this.mentionCountByChannel.clear();
    this.newestCountedByReady.clear();
    for (const unread of ready.channel_unreads ?? []) {
      this.newestMessageIdByChannel.set(unread.channel_id, unread.last_message_id);
      this.newestCountedByReady.set(unread.channel_id, unread.last_message_id);
      if (unread.mention_count > 0) {
        this.mentionCountByChannel.set(unread.channel_id, unread.mention_count);
      }
    }
    this.pendingMessages = this.pendingMessages.filter((pending) => this.isKnownChannel(pending.channelId));
    this.voiceStatesByUserId.clear();
    this.speakingUserIds.clear();
    // RNNoise is not loaded here: the shell loads it on a hint of voice or after the first minute.
    this.voice.isVoiceEnabledOnInstance = ready.voice_enabled ?? false;
    for (const state of ready.voice_states ?? []) {
      if (this.isKnownChannel(state.channel_id)) {
        this.voiceStatesByUserId.set(state.user_id, state);
      }
    }
    this.callsByChannelId.clear();
    this.isCallsEnabled = ready.calls_enabled ?? false;
    for (const call of ready.calls ?? []) {
      if (this.isConversation(call.channel_id)) {
        this.callsByChannelId.set(call.channel_id, call);
        this.timeRinging(call);
      }
    }
    const guildId = this.guilds.some((guild) => guild.id === this.selectedGuildId)
      ? this.selectedGuildId
      : wasHome
        ? null
        : (this.guilds[0]?.id ?? null);
    this.selectGuild(guildId, this.selectedChannelId);
  }

  applyEvent(event: GatewayEvent, now: number): void {
    switch (event.t) {
      case "MESSAGE_CREATE": {
        const { nonce, ...message } = event.data;
        // The user's own sessions get the send's nonce: its pending twin goes, even when the
        // send's answer is lost or comes later.
        if (
          nonce &&
          message.author.id === this.user?.id &&
          this.pendingMessages.some((pending) => pending.nonce === nonce)
        ) {
          this.pendingMessages = this.pendingMessages.filter((pending) => pending.nonce !== nonce);
        }
        if (!this.isKnownChannel(message.channel_id)) {
          return;
        }
        this.typingUntil.delete(`${message.channel_id}:${message.author.id}`);
        this.noteConversationActivity(message.channel_id, message.id);
        const previous = this.cachedMessage(message.channel_id, message.id);
        const newest = newestOf(this.newestMessageIdByChannel.get(message.channel_id) ?? null, message.id);
        this.newestMessageIdByChannel.set(message.channel_id, newest ?? message.id);
        this.insertMessages(message.channel_id, [message]);
        this.trimOpenChannelWhileReaderAtLatest(message.channel_id);
        if (message.channel_id === this.selectedChannelId) {
          // Moves the read position while the user looks, so the message is not counted below.
          this.acknowledgeSelectedChannel();
        }
        const countedByReady = this.newestCountedByReady.get(message.channel_id);
        if (countedByReady === undefined || compareSnowflakes(message.id, countedByReady) > 0) {
          this.adjustMentionCount(message.channel_id, previous, message);
          if (previous === undefined) {
            this.onIncomingMessage?.(message);
          }
        }
        return;
      }
      case "MESSAGE_UPDATE": {
        if (!this.isKnownChannel(event.data.channel_id)) {
          return;
        }
        this.applyPinnedState(event.data);
        const messages = this.messagesByChannel.get(event.data.channel_id);
        if (!messages) {
          return;
        }
        // A late REST answer must not undo a newer edit the gateway already brought. Events never
        // carry reactions (`me` differs per viewer), so the cached ones stay. Link previews come
        // later in their own event: only a newer edit's are taken, never a pin's or a REST echo's
        // read before the fetcher wrote them.
        const updated = event.data;
        const previous = messages.find((message) => message.id === updated.id);
        if (previous && (previous.edited_at_unix_milliseconds ?? 0) <= (updated.edited_at_unix_milliseconds ?? 0)) {
          this.adjustMentionCount(updated.channel_id, previous, updated);
        }
        this.messagesByChannel.set(
          updated.channel_id,
          messages.map((message) =>
            message.id === updated.id &&
            (message.edited_at_unix_milliseconds ?? 0) <= (updated.edited_at_unix_milliseconds ?? 0)
              ? {
                  ...updated,
                  reactions: message.reactions,
                  // Votes follow their own events, as reactions do: an update may have read the
                  // counts before a vote, so only the poll's end is taken from it.
                  poll:
                    updated.poll && message.poll
                      ? {
                          ...updated.poll,
                          answers: message.poll.answers,
                          // An end never reverts: a pin's update may have read the poll before it.
                          ended_at_unix_milliseconds:
                            updated.poll.ended_at_unix_milliseconds ?? message.poll.ended_at_unix_milliseconds,
                        }
                      : updated.poll,
                  // Keeps the newer copy: a pin's update may have read them before a tick.
                  checklist: newestTracker(message.checklist, updated.checklist),
                  progress_bar: newestTracker(message.progress_bar, updated.progress_bar),
                  role_menu: newestTracker(message.role_menu, updated.role_menu),
                  link_previews:
                    (message.edited_at_unix_milliseconds ?? 0) < (updated.edited_at_unix_milliseconds ?? 0)
                      ? updated.link_previews
                      : message.link_previews,
                }
              : message,
          ),
        );
        return;
      }
      case "MESSAGE_DELETE": {
        this.deletedMessageIds.add(event.data.id);
        this.dropPin(event.data.channel_id, event.data.id);
        const messages = this.messagesByChannel.get(event.data.channel_id);
        if (messages && this.isKnownChannel(event.data.channel_id)) {
          const deleted = this.cachedMessage(event.data.channel_id, event.data.id);
          this.adjustMentionCount(event.data.channel_id, deleted, undefined);
          this.messagesByChannel.set(
            event.data.channel_id,
            messages.filter((message) => message.id !== event.data.id),
          );
        }
        return;
      }
      case "MESSAGE_DELETE_BULK": {
        const { channel_id: channelId, ids } = event.data;
        for (const id of ids) {
          this.deletedMessageIds.add(id);
          this.dropPin(channelId, id);
        }
        const messages = this.messagesByChannel.get(channelId);
        if (messages && this.isKnownChannel(channelId)) {
          const deletedIds = new Set(ids);
          for (const id of deletedIds) {
            this.adjustMentionCount(channelId, this.cachedMessage(channelId, id), undefined);
          }
          // One pass: the rows left keep their identity.
          this.messagesByChannel.set(
            channelId,
            messages.filter((message) => !deletedIds.has(message.id)),
          );
        }
        return;
      }
      case "CHANNEL_UPDATE":
        // An update racing the snapshot that hid its channel must not bring it back (ADR-0015).
        if (!this.isKnownChannel(event.data.id)) {
          return;
        }
        this.updateGuild(event.data.guild_id, (guild) => ({
          ...guild,
          channels: [...guild.channels.filter((channel) => channel.id !== event.data.id), event.data],
        }));
        return;
      case "CHANNEL_CREATE":
        this.updateGuild(event.data.guild_id, (guild) => ({
          ...guild,
          channels: [...guild.channels.filter((channel) => channel.id !== event.data.id), event.data],
        }));
        return;
      case "CHANNEL_DELETE":
        this.updateGuild(event.data.guild_id, (guild) => ({
          ...guild,
          channels: guild.channels
            .filter((channel) => channel.id !== event.data.id)
            .map((channel) => (channel.parent_id === event.data.id ? { ...channel, parent_id: null } : channel)),
        }));
        this.forgetChannel(event.data.id);
        if (this.selectedChannelId === event.data.id) {
          this.selectGuild(this.selectedGuildId, null);
        }
        return;
      case "GUILD_CREATE":
        this.upsertGuild(event.data);
        return;
      case "GUILD_UPDATE":
        this.updateGuild(event.data.id, (guild) => ({
          ...guild,
          name: event.data.name,
          icon: event.data.icon ?? null,
        }));
        return;
      case "GUILD_DELETE":
        this.removeGuild(event.data.id);
        return;
      case "GUILD_MEMBER_ADD": {
        this.noteMembersChangedWhileLoading(event.data.guild_id);
        const members = this.membersByGuild.get(event.data.guild_id);
        if (members && !members.some((member) => member.user.id === event.data.member.user.id)) {
          this.membersByGuild.set(event.data.guild_id, [...members, event.data.member]);
        }
        return;
      }
      case "GUILD_MEMBER_REMOVE": {
        this.noteMembersChangedWhileLoading(event.data.guild_id);
        const members = this.membersByGuild.get(event.data.guild_id);
        if (members) {
          this.membersByGuild.set(
            event.data.guild_id,
            members.filter((member) => member.user.id !== event.data.user_id),
          );
        }
        return;
      }
      case "GUILD_MEMBER_UPDATE": {
        // The user's own roles say which of a role menu's roles they hold (ADR-0069); the
        // permissions they bring follow with the snapshot the instance sends after (ADR-0015).
        if (event.data.user_id === this.user?.id) {
          this.ownMemberUpdateGeneration += 1;
          const roleIds = event.data.role_ids;
          this.updateGuild(event.data.guild_id, (guild) =>
            sameIds(guild.my_role_ids, roleIds) ? guild : { ...guild, my_role_ids: roleIds },
          );
        }
        this.noteMembersChangedWhileLoading(event.data.guild_id);
        const members = this.membersByGuild.get(event.data.guild_id);
        if (members) {
          this.membersByGuild.set(
            event.data.guild_id,
            members.map((member) =>
              member.user.id === event.data.user_id ? { ...member, role_ids: event.data.role_ids } : member,
            ),
          );
        }
        return;
      }
      case "GUILD_ROLES_UPDATE": {
        // A deleted role leaves its members without a `GUILD_MEMBER_UPDATE`: drop it here.
        const roleIds = new Set(event.data.roles.map((role) => role.id));
        this.updateGuild(event.data.guild_id, (guild) => ({
          ...guild,
          roles: event.data.roles,
          my_role_ids: guild.my_role_ids.filter((id) => roleIds.has(id)),
        }));
        this.noteMembersChangedWhileLoading(event.data.guild_id);
        const members = this.membersByGuild.get(event.data.guild_id);
        if (members?.some((member) => member.role_ids.some((id) => !roleIds.has(id)))) {
          this.membersByGuild.set(
            event.data.guild_id,
            members.map((member) => ({ ...member, role_ids: member.role_ids.filter((id) => roleIds.has(id)) })),
          );
        }
        return;
      }
      case "GUILD_EMOJIS_UPDATE":
        this.updateGuild(event.data.guild_id, (guild) => ({ ...guild, emojis: event.data.emojis }));
        return;
      case "GUILD_SOUNDS_UPDATE":
        this.updateGuild(event.data.guild_id, (guild) => ({ ...guild, sounds: event.data.sounds }));
        return;
      case "MY_JOIN_SOUND_UPDATE":
        this.updateGuild(event.data.guild_id, (guild) => ({ ...guild, my_join_sound_id: event.data.sound_id }));
        return;
      case "TYPING_START":
        for (const [key, until] of this.typingUntil) {
          if (until <= now) {
            this.typingUntil.delete(key);
          }
        }
        if (this.isKnownChannel(event.data.channel_id)) {
          this.typingUntil.set(
            `${event.data.channel_id}:${event.data.user_id}`,
            now + TYPING_INDICATOR_LIFETIME_MILLISECONDS,
          );
        }
        return;
      case "PRESENCE_UPDATE":
        if (event.data.status === "offline") {
          this.presenceByUserId.delete(event.data.user_id);
        } else {
          this.presenceByUserId.set(event.data.user_id, event.data);
        }
        this.applyOwnPresenceFromAnotherDevice(event.data);
        return;
      case "USER_UPDATE":
        this.applyUserUpdate(event.data);
        return;
      case "DIRECT_MESSAGE_CHANNEL_CREATE":
      case "DIRECT_MESSAGE_CHANNEL_UPDATE":
        this.upsertConversation(event.data);
        return;
      case "DIRECT_MESSAGE_CHANNEL_DELETE":
        this.dropConversation(event.data.id, event.data.is_deleted_for_everyone ?? false);
        return;
      case "RELATIONSHIP_ADD":
        this.relationships.apply(event.data);
        // A block mutes them by default in a call (ADR-0062).
        this.voice.applyGains();
        return;
      case "RELATIONSHIP_REMOVE":
        this.relationships.forget(event.data.user_id);
        this.voice.applyGains();
        return;
      case "MESSAGE_CHECKLIST_UPDATE": {
        const { channel_id, message_id, checklist } = event.data;
        this.applyChecklist(channel_id, message_id, checklist);
        return;
      }
      case "MESSAGE_PROGRESS_BAR_UPDATE": {
        const { channel_id, message_id, progress_bar } = event.data;
        this.applyProgressBar(channel_id, message_id, progress_bar);
        return;
      }
      case "MESSAGE_ROLE_MENU_UPDATE": {
        const { channel_id, message_id, role_menu } = event.data;
        this.applyRoleMenu(channel_id, message_id, role_menu);
        return;
      }
      case "MESSAGE_POLL_VOTE_ADD":
      case "MESSAGE_POLL_VOTE_REMOVE": {
        const { channel_id, message_id, answer_id, user_id } = event.data;
        const change = event.t === "MESSAGE_POLL_VOTE_ADD" ? 1 : -1;
        const isMine = user_id === this.user?.id;
        this.updateCachedMessage(channel_id, message_id, (message) => {
          const poll = message.poll ? withPollVote(message.poll, answer_id, change, isMine) : message.poll;
          // An echo of the reader's own vote changes nothing: the row keeps its identity.
          return poll === message.poll ? message : { ...message, poll };
        });
        return;
      }
      case "MESSAGE_REACTION_ADD": {
        const { channel_id, message_id, emoji, user_id } = event.data;
        const isMine = user_id === this.user?.id;
        this.updateReactions(channel_id, message_id, (reactions) => withReactionAdded(reactions, emoji, isMine));
        return;
      }
      case "MESSAGE_REACTION_REMOVE": {
        const { channel_id, message_id, emoji, user_id } = event.data;
        const isMine = user_id === this.user?.id;
        this.updateReactions(channel_id, message_id, (reactions) => withReactionRemoved(reactions, emoji, isMine));
        return;
      }
      case "MESSAGE_REACTION_REMOVE_EMOJI": {
        const { channel_id, message_id, emoji } = event.data;
        this.updateReactions(channel_id, message_id, (reactions) => withoutEmoji(reactions, emoji));
        return;
      }
      case "MESSAGE_REACTION_REMOVE_ALL":
        this.updateReactions(event.data.channel_id, event.data.message_id, () => []);
        return;
      case "MESSAGE_LINK_PREVIEWS_UPDATE": {
        const { channel_id, message_id, link_previews } = event.data;
        this.updateCachedMessage(channel_id, message_id, (message) => ({ ...message, link_previews }));
        return;
      }
      case "VOICE_STATE_UPDATE":
        this.applyVoiceState(event.data.voice_state);
        return;
      case "VOICE_STATE_DELETE":
        this.dropVoiceState(event.data.user_id, event.data.channel_id);
        return;
      case "SPEAKING":
        if (!event.data.speaking) {
          this.speakingUserIds.delete(event.data.user_id);
        } else if (this.voiceStatesByUserId.get(event.data.user_id)?.channel_id === event.data.channel_id) {
          this.speakingUserIds.add(event.data.user_id);
        }
        return;
      case "VOICE_SESSION_DESCRIPTION":
        void this.voice.applyAnswer(event.data.channel_id, event.data.offer_id, event.data.sdp_answer);
        return;
      case "VOICE_JOIN_REFUSED":
        this.voice.refuse(event.data.channel_id, event.data.offer_id, event.data.reason);
        return;
      case "VOICE_SLOT_ASSIGNED":
        this.voice.assignSlot(event.data.channel_id, event.data.mid, event.data.user_id);
        return;
      case "VOICE_DISCONNECTED":
        this.voice.disconnectedByServer(event.data.channel_id, event.data.reason);
        return;
      case "VOICE_SOUND_PLAYED":
        this.soundboard.applySoundPlayed(event.data.channel_id, event.data.user_id, event.data.sound_id, now);
        return;
      case "VOICE_VIDEO_REFUSED":
        this.voice.refuseVideo(event.data.channel_id, event.data.reason);
        return;
      case "VOICE_VIDEO_LAYERS":
        this.voice.applyVideoLayers(event.data.channel_id, event.data.active);
        return;
      case "VOICE_VIDEO_PAUSED":
        this.voice.noteVideoPaused(event.data.channel_id, event.data.user_id, event.data.is_paused);
        return;
      case "CALL_CREATE":
      case "CALL_UPDATE":
        this.applyCall(event.data);
        return;
      case "CALL_DELETE":
        this.dropCall(event.data.channel_id);
        return;
      case "CALL_SPEAKING": {
        const { channel_id, user_id, speaking } = event.data;
        if (!speaking) {
          this.speakingUserIds.delete(user_id);
        } else if (this.callsByChannelId.get(channel_id)?.participants.some((participant) => participant.user_id === user_id)) {
          this.speakingUserIds.add(user_id);
        }
        return;
      }
      default: {
        // An event this client does not know yet: skipped, as the native clients do.
        const unknown: never = event;
        console.warn("skipping an unknown gateway event", unknown);
      }
    }
  }

  private isKnownChannel(channelId: Snowflake): boolean {
    return (
      this.conversations.some((channel) => channel.id === channelId) ||
      this.guilds.some((guild) => guild.channels.some((channel) => channel.id === channelId))
    );
  }

  /** Applies `change` to a message's reactions, in the history and in the pins alike. */
  private updateReactions(
    channelId: Snowflake,
    messageId: Snowflake,
    change: (reactions: readonly ReactionSummary[]) => ReactionSummary[],
  ): void {
    this.updateCachedMessage(channelId, messageId, (message) => ({
      ...message,
      reactions: change(message.reactions ?? []),
    }));
  }

  /** Changes one message wherever it is cached (history and pins); other rows keep their identity. */
  private updateCachedMessage(channelId: Snowflake, messageId: Snowflake, change: (message: Message) => Message): void {
    if (!this.isKnownChannel(channelId)) {
      return;
    }
    const withChange = (message: Message) => (message.id === messageId ? change(message) : message);
    const messages = this.messagesByChannel.get(channelId);
    if (messages) {
      this.messagesByChannel.set(channelId, messages.map(withChange));
    }
    const pins = this.pinsByChannel.get(channelId);
    if (pins?.status === "loaded") {
      this.pinsByChannel.set(channelId, { status: "loaded", messages: pins.messages.map(withChange) });
    }
    this.notePinsChangedWhileLoading(channelId);
  }

  /** A change the list on its way may not hold yet. */
  private notePinsChangedWhileLoading(channelId: Snowflake): void {
    if (this.pinsByChannel.get(channelId)?.status === "loading") {
      this.pinsChangedWhileLoading.add(channelId);
    }
  }

  /** A message pinned, unpinned or edited: the loaded pins follow, newest pin first. */
  private applyPinnedState(message: Message): void {
    if (this.deletedMessageIds.has(message.id)) {
      return;
    }
    this.notePinsChangedWhileLoading(message.channel_id);
    const pins = this.pinsByChannel.get(message.channel_id);
    if (pins?.status !== "loaded") {
      return;
    }
    const existing = pins.messages.find((candidate) => candidate.id === message.id);
    const others = pins.messages.filter((candidate) => candidate.id !== message.id);
    if (!message.pinned) {
      this.pinsByChannel.set(message.channel_id, { status: "loaded", messages: others });
      return;
    }
    const pinnedMessageWithReactions = {
      ...message,
      reactions: existing?.reactions ?? this.cachedReactions(message),
    };
    this.pinsByChannel.set(message.channel_id, {
      status: "loaded",
      messages: existing
        ? pins.messages.map((candidate) => (candidate.id === message.id ? pinnedMessageWithReactions : candidate))
        : [pinnedMessageWithReactions, ...others],
    });
  }

  private cachedReactions(message: Message): ReactionSummary[] {
    return this.messages(message.channel_id).find((candidate) => candidate.id === message.id)?.reactions ?? [];
  }

  private dropPin(channelId: Snowflake, messageId: Snowflake): void {
    this.notePinsChangedWhileLoading(channelId);
    const pins = this.pinsByChannel.get(channelId);
    if (pins?.status === "loaded") {
      this.pinsByChannel.set(channelId, {
        status: "loaded",
        messages: pins.messages.filter((message) => message.id !== messageId),
      });
    }
  }

  private updateGuild(guildId: Snowflake, change: (guild: Guild) => Guild): void {
    this.guilds = this.guilds.map((guild) => (guild.id === guildId ? change(guild) : guild));
  }

  /** A channel gone or hidden from us: its cache, its loads and its unsent messages go too. */
  private forgetChannel(channelId: Snowflake): void {
    this.messagesByChannel.delete(channelId);
    this.newestMessageIdByChannel.delete(channelId);
    this.mentionCountByChannel.delete(channelId);
    this.pinsByChannel.delete(channelId);
    this.reachedStartChannelIds.delete(channelId);
    this.requestedHistory.delete(channelId);
    this.failedHistoryChannelIds.delete(channelId);
    this.pendingMessages = this.pendingMessages.filter((pending) => pending.channelId !== channelId);
    for (const state of [...this.voiceStatesByUserId.values()]) {
      if (state.channel_id === channelId) {
        this.voiceStatesByUserId.delete(state.user_id);
        this.speakingUserIds.delete(state.user_id);
      }
    }
    for (const key of this.typingUntil.keys()) {
      if (key.startsWith(`${channelId}:`)) {
        this.typingUntil.delete(key);
      }
    }
  }

  private upsertGuild(guild: Guild): void {
    const previous = this.guilds.find((existing) => existing.id === guild.id);
    for (const channel of previous?.channels ?? []) {
      if (!guild.channels.some((candidate) => candidate.id === channel.id)) {
        this.forgetChannel(channel.id);
      }
    }
    const exists = previous !== undefined;
    this.guilds = exists
      ? this.guilds.map((existing) => (existing.id === guild.id ? guild : existing))
      : [...this.guilds, guild];
    // A fresh snapshot follows permission changes: channels it no longer lists were hidden.
    if (this.selectedGuildId === guild.id && !guild.channels.some((channel) => channel.id === this.selectedChannelId)) {
      this.selectGuild(guild.id, null);
    }
  }

  private removeGuild(guildId: Snowflake): void {
    const guild = this.guilds.find((candidate) => candidate.id === guildId);
    for (const channel of guild?.channels ?? []) {
      this.forgetChannel(channel.id);
    }
    this.guilds = this.guilds.filter((candidate) => candidate.id !== guildId);
    this.membersByGuild.delete(guildId);
    this.requestedMembers.delete(guildId);
    this.failedMemberGuildIds.delete(guildId);
    if (this.selectedGuildId === guildId) {
      this.selectGuild(this.guilds[0]?.id ?? null, null);
    }
  }

  upsertConversation(conversation: DirectMessageChannel): void {
    const existing = this.conversations.find((channel) => channel.id === conversation.id);
    const merged = existing
      ? {
          ...conversation,
          last_message_id: newestOf(existing.last_message_id, conversation.last_message_id),
        }
      : conversation;
    this.conversations = sortByLastActivity([
      ...this.conversations.filter((channel) => channel.id !== conversation.id),
      merged,
    ]);
  }

  private noteConversationActivity(channelId: Snowflake, messageId: Snowflake): void {
    if (!this.conversations.some((channel) => channel.id === channelId)) {
      return;
    }
    this.conversations = sortByLastActivity(
      this.conversations.map((channel) =>
        channel.id === channelId
          ? // A new message brings an archived conversation back, as the instance does (ADR-0070).
            { ...channel, last_message_id: newestOf(channel.last_message_id, messageId), is_archived: false }
          : channel,
      ),
    );
  }

  /** Names and pictures wherever the user appears; an absent avatar or banner was removed. */
  private applyUserUpdate(updated: PublicUser): void {
    const changes = {
      username: updated.username,
      display_name: updated.display_name,
      avatar: updated.avatar ?? null,
      banner: updated.banner ?? null,
    };
    const userId = updated.id;
    const updateIfThisUser = <T extends PublicUser>(user: T): T => (user.id === userId ? { ...user, ...changes } : user);
    if (this.user?.id === userId) {
      this.user = updateIfThisUser(this.user);
    }
    for (const guildId of this.requestedMembers) {
      this.noteMembersChangedWhileLoading(guildId);
    }
    // Only what shows this user changes: every other row keeps its object and is not drawn again.
    for (const [guildId, members] of this.membersByGuild) {
      if (members.some((member) => member.user.id === userId)) {
        this.membersByGuild.set(
          guildId,
          members.map((member) => (member.user.id === userId ? { ...member, user: updateIfThisUser(member.user) } : member)),
        );
      }
    }
    for (const [channelId, messages] of this.messagesByChannel) {
      if (messages.some((message) => message.author.id === userId)) {
        this.messagesByChannel.set(
          channelId,
          messages.map((message) =>
            message.author.id === userId ? { ...message, author: updateIfThisUser(message.author) } : message,
          ),
        );
      }
    }
    const isRecipient = (channel: DirectMessageChannel) => channel.recipients.some((recipient) => recipient.id === userId);
    if (this.conversations.some(isRecipient)) {
      this.conversations = this.conversations.map((channel) =>
        isRecipient(channel) ? { ...channel, recipients: channel.recipients.map(updateIfThisUser) } : channel,
      );
    }
    this.relationships.updateUser(userId, updateIfThisUser);
  }

  /** Merges by id, oldest first; outside the open channel the cache keeps the newest messages. */
  private insertMessages(channelId: Snowflake, incoming: Message[]): void {
    const byId = new Map(this.messages(channelId).map((message) => [message.id, message]));
    for (const message of incoming) {
      const cached = byId.get(message.id);
      // A history page that left before an edit must not put the older text back.
      const isOlderEdit =
        cached !== undefined &&
        (cached.edited_at_unix_milliseconds ?? 0) > (message.edited_at_unix_milliseconds ?? 0);
      if (!this.deletedMessageIds.has(message.id) && !isOlderEdit) {
        const isSameEdit =
          cached !== undefined &&
          (cached.edited_at_unix_milliseconds ?? 0) === (message.edited_at_unix_milliseconds ?? 0);
        byId.set(message.id, isSameEdit ? withWhatOnlyEventsBrought(message, cached) : message);
      }
    }
    let merged = [...byId.values()].sort((left, right) => compareSnowflakes(left.id, right.id));
    if (channelId !== this.selectedChannelId && merged.length > MAXIMUM_CACHED_MESSAGES_PER_CHANNEL) {
      merged = merged.slice(-MAXIMUM_CACHED_MESSAGES_PER_CHANNEL);
      this.reachedStartChannelIds.delete(channelId);
    }
    this.messagesByChannel.set(channelId, merged);
  }

  // --- Navigation ----------------------------------------------------------------------------

  /** `guildId` null is home: it opens the given conversation, or the Friends space without one. */
  selectGuild(guildId: Snowflake | null, preferredChannelId: Snowflake | null): void {
    this.selectedGuildId = guildId;
    const guild = this.selectedGuild;
    let channelId: Snowflake | null;
    if (guild) {
      // Voice channels are joined, never opened.
      const textChannels = channelSections(guild)
        .flatMap((section) => section.channels)
        .filter((channel) => channel.kind === "text");
      channelId =
        textChannels.find((channel) => channel.id === preferredChannelId)?.id ?? textChannels[0]?.id ?? null;
      void this.ensureMembersLoaded(guild.id);
    } else {
      channelId = this.conversations.find((channel) => channel.id === preferredChannelId)?.id ?? null;
    }
    this.selectChannel(channelId);
  }

  selectChannel(channelId: Snowflake | null): void {
    const previousChannelId = this.selectedChannelId;
    if (previousChannelId && previousChannelId !== channelId) {
      this.trimHistory(previousChannelId);
      // Leaving a channel ends its visit: the divider does not come back with it.
      this.unreadMarkers.delete(previousChannelId);
      void this.sendReadStates();
    }
    if (channelId !== previousChannelId) {
      this.isUnreadMarkerPending = true;
      this.readerAtLatestChannelId = null;
    }
    this.selectedChannelId = channelId;
    if (channelId) {
      void this.ensureHistoryLoaded(channelId);
      this.acknowledgeSelectedChannel();
    }
  }

  /**
   * Back at the latest message: older pages read meanwhile leave the cache, as on leaving, and
   * while the reader stays there the channel keeps only its newest messages as new ones arrive.
   */
  noteReaderAtLatest(channelId: Snowflake): void {
    if (channelId === this.selectedChannelId) {
      this.readerAtLatestChannelId = channelId;
      this.trimHistory(channelId);
    }
  }

  /** Reading older messages: what arrives meanwhile no longer trims the ones being read. */
  noteReaderAwayFromLatest(channelId: Snowflake): void {
    if (channelId === this.readerAtLatestChannelId) {
      this.readerAtLatestChannelId = null;
    }
  }

  /** A new message in the open channel, read at its latest message: the oldest leave the cache. */
  private trimOpenChannelWhileReaderAtLatest(channelId: Snowflake): void {
    if (channelId === this.readerAtLatestChannelId && channelId === this.selectedChannelId) {
      this.trimHistory(channelId);
    }
  }

  /** A channel left keeps only its newest messages, as `trim_history` does. */
  private trimHistory(channelId: Snowflake): void {
    const messages = this.messagesByChannel.get(channelId);
    if (messages && messages.length > MAXIMUM_CACHED_MESSAGES_PER_CHANNEL) {
      this.messagesByChannel.set(channelId, messages.slice(-MAXIMUM_CACHED_MESSAGES_PER_CHANNEL));
      this.reachedStartChannelIds.delete(channelId);
    }
  }

  private async ensureHistoryLoaded(channelId: Snowflake): Promise<void> {
    if (this.requestedHistory.has(channelId) || this.failedHistoryChannelIds.has(channelId)) {
      return;
    }
    this.requestedHistory.add(channelId);
    const generation = this.historyGeneration;
    try {
      const page = await this.rest.listMessages(channelId);
      if (generation !== this.historyGeneration) {
        return;
      }
      this.insertMessages(channelId, page);
      if (page.length < HISTORY_PAGE_SIZE) {
        this.reachedStartChannelIds.add(channelId);
      }
      if (channelId === this.selectedChannelId) {
        this.acknowledgeSelectedChannel();
      }
    } catch (error) {
      if (generation !== this.historyGeneration) {
        return;
      }
      this.requestedHistory.delete(channelId);
      this.failedHistoryChannelIds.add(channelId);
      this.reportError(error, "load messages");
    }
  }

  /**
   * Fetches the newest messages of `channelId` back to the oldest kept one (or as far as a jump to
   * a message goes), then replaces the kept ones: a message deleted meanwhile goes; what the gateway
   * or an older page brought during the fetch stays.
   */
  private async fetchOpenChannelAgain(channelId: Snowflake, kept: readonly Message[]): Promise<void> {
    const generation = this.historyGeneration;
    const keptOldestId = kept[0]?.id;
    const keptNewestId = kept.at(-1)?.id ?? null;
    // Events replace a message's object: one not in this set changed during the fetch.
    const keptUnchanged = new Set(kept);
    const fresh: Message[] = [];
    let hasReachedStart = false;
    try {
      for (let pages = 0; pages < MAXIMUM_PAGES_LOADED_TO_REACH_A_MESSAGE; pages += 1) {
        const page = await this.rest.listMessages(channelId, fresh[0]?.id, MAXIMUM_HISTORY_PAGE_SIZE);
        if (generation !== this.historyGeneration) {
          return;
        }
        fresh.unshift(...[...page].sort((left, right) => compareSnowflakes(left.id, right.id)));
        hasReachedStart = page.length < MAXIMUM_HISTORY_PAGE_SIZE;
        const oldest = fresh[0];
        if (hasReachedStart || oldest === undefined || keptOldestId === undefined || compareSnowflakes(oldest.id, keptOldestId) <= 0) {
          break;
        }
      }
    } catch (error) {
      if (generation !== this.historyGeneration) {
        return;
      }
      // As a failed first page: the list offers "Try again", which loads from the newest.
      this.messagesByChannel.delete(channelId);
      this.requestedHistory.delete(channelId);
      this.failedHistoryChannelIds.add(channelId);
      this.reportError(error, "load messages");
      return;
    }
    const freshOldestId = fresh[0]?.id;
    const reachesKeptOldest =
      hasReachedStart || (freshOldestId !== undefined && keptOldestId !== undefined && compareSnowflakes(freshOldestId, keptOldestId) <= 0);
    const newestKnownId = newestOf(fresh.at(-1)?.id ?? null, keptNewestId);
    const cached = this.messages(channelId);
    const cachedById = new Map(cached.map((message) => [message.id, message]));
    const isChangedSinceFetchStarted = (message: Message) => !keptUnchanged.has(message);
    // Pages loaded during the fetch sit right above it: they stay when nothing is missing between.
    const olderLoadedMeanwhile =
      reachesKeptOldest && freshOldestId !== undefined && !hasReachedStart
        ? cached.filter((message) => compareSnowflakes(message.id, freshOldestId) < 0 && isChangedSinceFetchStarted(message))
        : [];
    const refreshed = fresh
      .filter((message) => !this.deletedMessageIds.has(message.id))
      .map((message) => {
        const current = cachedById.get(message.id);
        const isNewerHere =
          current !== undefined &&
          isChangedSinceFetchStarted(current) &&
          (current.edited_at_unix_milliseconds ?? 0) >= (message.edited_at_unix_milliseconds ?? 0);
        return isNewerHere ? current : message;
      });
    const broughtSince = cached.filter(
      (message) => newestKnownId === null || compareSnowflakes(message.id, newestKnownId) > 0,
    );
    this.messagesByChannel.set(channelId, [...olderLoadedMeanwhile, ...refreshed, ...broughtSince]);
    if (hasReachedStart) {
      this.reachedStartChannelIds.add(channelId);
    }
    if (channelId === this.selectedChannelId) {
      this.acknowledgeSelectedChannel();
    } else {
      this.trimHistory(channelId);
    }
  }

  /** "Try again" on a failed history: the first page if none loaded, else the older one. */
  retryLoadingHistory(): void {
    const channelId = this.selectedChannelId;
    if (!channelId) {
      return;
    }
    this.failedHistoryChannelIds.delete(channelId);
    if (this.messages(channelId).length === 0) {
      void this.ensureHistoryLoaded(channelId);
    } else {
      void this.loadOlderMessages();
    }
  }

  retryLoadingMembers(): void {
    const guildId = this.selectedGuildId;
    if (guildId) {
      this.failedMemberGuildIds.delete(guildId);
      void this.ensureMembersLoaded(guildId);
    }
  }

  /** After a resume, what failed while the link was down is asked again. */
  private retryFailedLoads(): void {
    this.failedHistoryChannelIds.clear();
    this.failedMemberGuildIds.clear();
    if (this.selectedChannelId) {
      void this.ensureHistoryLoaded(this.selectedChannelId);
    }
    if (this.selectedGuildId) {
      void this.ensureMembersLoaded(this.selectedGuildId);
    }
  }

  async loadOlderMessages(): Promise<void> {
    const channelId = this.selectedChannelId;
    if (
      !channelId ||
      this.isLoadingOlder ||
      this.reachedStartChannelIds.has(channelId) ||
      this.failedHistoryChannelIds.has(channelId)
    ) {
      return;
    }
    const oldest = this.messages(channelId)[0];
    if (!oldest) {
      return;
    }
    this.isLoadingOlder = true;
    const generation = this.historyGeneration;
    try {
      const page = await this.rest.listMessages(channelId, oldest.id);
      // Only next to the cursor: the cache was emptied or trimmed meanwhile, and a page inserted
      // elsewhere would leave a gap no later page fills.
      if (generation !== this.historyGeneration || this.messages(channelId)[0]?.id !== oldest.id) {
        return;
      }
      this.insertMessages(channelId, page);
      if (page.length < HISTORY_PAGE_SIZE) {
        this.reachedStartChannelIds.add(channelId);
      }
    } catch (error) {
      if (generation !== this.historyGeneration) {
        return;
      }
      // No automatic retry: scrolling at the top would otherwise ask again on every frame.
      this.failedHistoryChannelIds.add(channelId);
      this.reportError(error, "load older messages");
    } finally {
      this.isLoadingOlder = false;
    }
  }

  /**
   * Loads older pages of the open channel until `messageId` is cached, for a search result or a
   * pin far back (DESIGN.md 5.12). Pages are inserted next to the oldest cached message only, so
   * the cache never has a gap; past `MAXIMUM_PAGES_LOADED_TO_REACH_A_MESSAGE` it gives up.
   */
  async loadHistoryUntilMessage(channelId: Snowflake, messageId: Snowflake): Promise<HistoryReach> {
    const generation = this.historyGeneration;
    // The reader is going to an older message: the pages loaded on the way must stay.
    this.noteReaderAwayFromLatest(channelId);
    for (let pages = 0; pages <= MAXIMUM_PAGES_LOADED_TO_REACH_A_MESSAGE; pages += 1) {
      if (generation !== this.historyGeneration || channelId !== this.selectedChannelId) {
        return "left";
      }
      const cached = this.messages(channelId);
      if (cached.some((message) => message.id === messageId)) {
        return "loaded";
      }
      const oldest = cached[0];
      // The start is cached, or an older message is: the message was deleted since.
      if (this.reachedStartChannelIds.has(channelId) || (oldest && compareSnowflakes(oldest.id, messageId) < 0)) {
        return "missing";
      }
      if (pages === MAXIMUM_PAGES_LOADED_TO_REACH_A_MESSAGE) {
        break;
      }
      try {
        // The largest pages: a jump far back takes half the round trips of scrolling there.
        const page = await this.rest.listMessages(channelId, oldest?.id, MAXIMUM_HISTORY_PAGE_SIZE);
        if (generation !== this.historyGeneration || channelId !== this.selectedChannelId) {
          return "left";
        }
        // Only next to the cursor (see loadOlderMessages); a page that landed meanwhile is fine too.
        if (this.messages(channelId)[0]?.id === oldest?.id) {
          this.insertMessages(channelId, page);
          if (page.length < MAXIMUM_HISTORY_PAGE_SIZE) {
            this.reachedStartChannelIds.add(channelId);
          }
        }
      } catch (error) {
        this.reportError(error, "load history around a message");
        return "failed";
      }
    }
    return "too-far";
  }

  private async ensureMembersLoaded(guildId: Snowflake): Promise<void> {
    if (this.requestedMembers.has(guildId)) {
      return;
    }
    this.requestedMembers.add(guildId);
    await this.loadMembers(guildId);
  }

  private async loadMembers(guildId: Snowflake): Promise<void> {
    const generation = this.historyGeneration;
    this.membersChangedWhileLoading.delete(guildId);
    try {
      const members = await this.rest.listMembers(guildId);
      // A `Ready` or a removal meanwhile: this answer belongs to a session state that is gone.
      if (generation !== this.historyGeneration || !this.guilds.some((guild) => guild.id === guildId)) {
        return;
      }
      if (this.membersChangedWhileLoading.delete(guildId)) {
        // The answer may predate a join, a departure or a role change: ask for a fresh one.
        await this.loadMembers(guildId);
        return;
      }
      this.membersByGuild.set(guildId, members);
    } catch (error) {
      if (generation !== this.historyGeneration || !this.guilds.some((guild) => guild.id === guildId)) {
        return;
      }
      this.requestedMembers.delete(guildId);
      this.failedMemberGuildIds.add(guildId);
      this.reportError(error, "load members");
    }
  }

  /** Member events cannot apply to a list still on its way: it is asked again once it arrives. */
  private noteMembersChangedWhileLoading(guildId: Snowflake): void {
    if (this.requestedMembers.has(guildId) && !this.membersByGuild.has(guildId)) {
      this.membersChangedWhileLoading.add(guildId);
    }
  }

  /**
   * "Mark as read" on the jump bar, or the unread messages seen down to the latest: the divider
   * and the bar go; the channel is already read.
   */
  dismissUnreadMarker(channelId: Snowflake): void {
    this.unreadMarkers.delete(channelId);
  }

  /** Messages that arrived while the tab was hidden are read once it shows again. */
  noteTabVisible(): void {
    this.acknowledgeSelectedChannel();
  }

  /** A hidden tab may be closed or frozen next: what was read goes to the server now. */
  noteTabHidden(): void {
    void this.sendReadStates();
  }

  /** Marks the open channel read here at once; the server hears it with the next send. */
  private acknowledgeSelectedChannel(): void {
    const channelId = this.selectedChannelId;
    const newest = channelId ? this.messages(channelId).at(-1) : undefined;
    // Unread for the server until someone sees it (tests run without a document).
    const isTabVisible = typeof document === "undefined" || document.visibilityState === "visible";
    if (!channelId || !newest || !isTabVisible) {
      return;
    }
    // The user is looking at the channel: its mentions are read.
    this.mentionCountByChannel.delete(channelId);
    const lastRead = this.lastReadByChannel.get(channelId);
    if (this.isUnreadMarkerPending) {
      this.isUnreadMarkerPending = false;
      // Only what others wrote since the last visit; a channel never read has no line to draw.
      const hasUnreadFromOthers =
        lastRead !== undefined &&
        this.messages(channelId).some(
          (message) => compareSnowflakes(message.id, lastRead) > 0 && message.author.id !== this.user?.id,
        );
      if (hasUnreadFromOthers) {
        this.unreadMarkers.set(channelId, { lastReadMessageId: lastRead, newestAtOpenMessageId: newest.id });
      }
    }
    if (lastRead && compareSnowflakes(newest.id, lastRead) <= 0) {
      return;
    }
    this.lastReadByChannel.set(channelId, newest.id);
    this.unsentReadChannelIds.add(channelId);
    this.scheduleReadStateSend();
  }

  /** At most one send per delay; the triggers in between only move the position it sends. */
  private scheduleReadStateSend(): void {
    this.readStateSendTimer ??= setTimeout(() => void this.sendReadStates(), READ_STATE_SEND_DELAY_MILLISECONDS);
  }

  private stopReadStateSendTimer(): void {
    if (this.readStateSendTimer !== null) {
      clearTimeout(this.readStateSendTimer);
      this.readStateSendTimer = null;
    }
  }

  /**
   * Sends each channel's newest read position the server does not have yet. A failure worth
   * retrying (network, 429, 5xx) keeps the channel unsent for the next trigger; a refusal drops
   * it. The local state never rolls back.
   */
  private async sendReadStates(): Promise<void> {
    this.stopReadStateSendTimer();
    const channelIds = [...this.unsentReadChannelIds];
    this.unsentReadChannelIds.clear();
    await Promise.all(
      channelIds.map(async (channelId) => {
        const lastRead = this.lastReadByChannel.get(channelId);
        const onServer = this.readOnServerByChannel.get(channelId);
        if (!lastRead || (onServer && compareSnowflakes(lastRead, onServer) <= 0)) {
          return;
        }
        try {
          await this.rest.acknowledge(channelId, lastRead);
          // The server keeps the newest position it was sent, whatever the order of the answers.
          this.readOnServerByChannel.set(channelId, newestOf(this.readOnServerByChannel.get(channelId) ?? null, lastRead) ?? lastRead);
        } catch (error) {
          // A deleted message (404) or a hidden channel (403) would be refused on every retry.
          const isRetryable =
            !(error instanceof ApiError) || error.status === 0 || error.status === 429 || error.status >= 500;
          if (isRetryable && this.lastReadByChannel.has(channelId)) {
            this.unsentReadChannelIds.add(channelId);
          }
          this.reportError(error, "acknowledge");
        }
      }),
    );
  }

  private cachedMessage(channelId: Snowflake, messageId: Snowflake): Message | undefined {
    return this.messages(channelId).find((message) => message.id === messageId);
  }

  /**
   * Whether the message counts in its channel's red badge: after the read position, from someone
   * else, and mentioning the user, or anything in a conversation.
   */
  private isUnreadMentionOfCurrentUser(message: Message): boolean {
    const userId = this.user?.id;
    // The server leaves blocked authors out of its counts too (ADR-0025).
    if (!userId || message.author.id === userId || this.isBlocked(message.author.id)) {
      return false;
    }
    const lastRead = this.lastReadByChannel.get(message.channel_id);
    if (lastRead && compareSnowflakes(message.id, lastRead) <= 0) {
      return false;
    }
    const isConversation = this.conversations.some((channel) => channel.id === message.channel_id);
    return isConversation || doesMessageMentionReader(message, this.mentionReaderIn(message.channel_id, userId));
  }

  /** The reader of `channelId` for `doesMessageMentionReader`: their roles in its guild, if any. */
  mentionReaderIn(channelId: Snowflake, userId: Snowflake): MentionReader {
    const guild = this.guilds.find((candidate) => candidate.channels.some((channel) => channel.id === channelId));
    return { userId, guildId: guild?.id ?? null, roleIds: guild?.my_role_ids ?? [] };
  }

  /**
   * Follows a message from `before` to `after` (`undefined`: not known here, or deleted).
   * shortcut: a message this session never cached (counted in `Ready` only) cannot be followed,
   * so its edits and deletion leave the count as it is until the next `Ready`; upgrade if the
   * gateway ever sends mention counts.
   */
  private adjustMentionCount(channelId: Snowflake, before: Message | undefined, after: Message | undefined): void {
    // An older server sends no counts in `Ready`, so live ones would vanish at the next one.
    if (!this.doesServerFindMentions) {
      return;
    }
    const counts = (message: Message | undefined) => (message && this.isUnreadMentionOfCurrentUser(message) ? 1 : 0);
    const change = counts(after) - counts(before);
    // The server stops counting at the maximum: "at least 100" minus one is not 99.
    const isSaturated = this.mentionCount(channelId) >= MAXIMUM_COUNTED_UNREAD_MENTIONS;
    if (change === 0 || (change < 0 && isSaturated)) {
      return;
    }
    const next = Math.max(0, this.mentionCount(channelId) + change);
    if (next === 0) {
      this.mentionCountByChannel.delete(channelId);
    } else {
      this.mentionCountByChannel.set(channelId, next);
    }
  }

  // --- Messages (outbox) ---------------------------------------------------------------------

  pendingMessagesIn(channelId: Snowflake): PendingMessage[] {
    return this.pendingMessages.filter((pending) => pending.channelId === channelId);
  }

  /**
   * Uploads one file to `channelId`, for the next message sent there: the channel it was attached
   * in, which may no longer be open once a video's compression ends.
   */
  uploadAttachment(channelId: Snowflake | null, file: File, signal: AbortSignal): Promise<Attachment> {
    if (!channelId) {
      return Promise.reject(new ApiError(404, "NOT_FOUND"));
    }
    // Refused here, as the instance would, without sending the whole file first.
    if (this.maximumAttachmentBytes !== null && file.size > this.maximumAttachmentBytes) {
      return Promise.reject(new ApiError(413, "FILE_TOO_LARGE"));
    }
    return this.rest.uploadAttachment(channelId, file, signal);
  }

  /**
   * Asked once per session: the GIF button shows only when the instance has GIFs. A failure leaves
   * it hidden until the next `Ready`; an answer for an earlier session is dropped.
   */
  private async loadGifSettings(userId: Snowflake): Promise<void> {
    try {
      const settings = await this.rest.gifSettings();
      if (this.user?.id === userId) {
        this.gifSettings = settings;
      }
    } catch (error) {
      // NOT_FOUND is the instance without GIFs: nothing to report.
      if (!(error instanceof ApiError && error.code === "NOT_FOUND")) {
        this.reportError(error, "load GIF settings");
      }
    }
  }

  async sendMessage(
    content: string,
    replyToId: Snowflake | null = null,
    attachments: readonly Attachment[] = [],
  ): Promise<void> {
    const channelId = this.selectedChannelId;
    const text = content.trim();
    if (!channelId || (!text && attachments.length === 0)) {
      return;
    }
    const pending: PendingMessage = {
      nonce: generateMessageNonce(),
      channelId,
      content: text,
      replyToId,
      attachments: [...attachments],
      poll: null,
      status: "sending",
    };
    this.pendingMessages = [...this.pendingMessages, pending];
    await this.deliver(pending);
  }

  /** A poll in the open channel (ADR-0043), through the outbox like any message. */
  sendPoll(poll: NewPoll): Promise<void> {
    return this.sendAlone({ poll });
  }

  /** A checklist in the open channel (ADR-0047), through the outbox like any message. */
  sendChecklist(checklist: NewChecklist): Promise<void> {
    return this.sendAlone({ poll: null, checklist });
  }

  /** A progress bar in the open channel (ADR-0047), through the outbox like any message. */
  sendProgressBar(progressBar: NewProgressBar): Promise<void> {
    return this.sendAlone({ poll: null, progressBar });
  }

  /** A role menu in the open channel (ADR-0069), through the outbox like any message. */
  sendRoleMenu(roleMenu: NewRoleMenu): Promise<void> {
    return this.sendAlone({ poll: null, roleMenu });
  }

  /** A message of one poll, checklist, progress bar or role menu, without text, files or reply. */
  private async sendAlone(what: Pick<PendingMessage, "poll" | "checklist" | "progressBar" | "roleMenu">): Promise<void> {
    const channelId = this.selectedChannelId;
    if (!channelId) {
      return;
    }
    const pending: PendingMessage = {
      nonce: generateMessageNonce(),
      channelId,
      content: "",
      replyToId: null,
      attachments: [],
      ...what,
      status: "sending",
    };
    this.pendingMessages = [...this.pendingMessages, pending];
    await this.deliver(pending);
  }

  async retryMessage(nonce: string): Promise<void> {
    const pending = this.pendingMessages.find((candidate) => candidate.nonce === nonce);
    if (pending && pending.status === "failed") {
      this.setPendingStatus(nonce, "sending");
      await this.deliver(pending);
    }
  }

  /** Only a failed message: one being sent could still arrive. */
  discardMessage(nonce: string): void {
    this.pendingMessages = this.pendingMessages.filter(
      (pending) => pending.nonce !== nonce || pending.status !== "failed",
    );
  }

  /** `refused` when a retry would be refused again. */
  private async deliver(pending: PendingMessage): Promise<"sent" | "refused" | "failed"> {
    try {
      // The same nonce on every attempt: a retry of a send that did arrive returns that message.
      const message = await this.rest.sendMessage(
        pending.channelId,
        pending.content,
        pending.nonce,
        pending.replyToId,
        pending.attachments.map((attachment) => attachment.id),
        pending.poll,
        pending.checklist ?? null,
        pending.progressBar ?? null,
        pending.roleMenu ?? null,
      );
      this.pendingMessages = this.pendingMessages.filter((candidate) => candidate.nonce !== pending.nonce);
      this.takeInSentMessage(message);
      return "sent";
    } catch (error) {
      if (!this.pendingMessages.some((candidate) => candidate.nonce === pending.nonce)) {
        // Its own `MESSAGE_CREATE` already confirmed the send (or the message's channel is gone):
        // the lost answer is no failure to tell.
        return "sent";
      }
      this.setPendingStatus(pending.nonce, "failed", errorReason(error));
      this.reportError(error, "send message");
      return error instanceof ApiError && REFUSED_FOR_GOOD.has(error.code) ? "refused" : "failed";
    }
  }

  /** The instance's answer to a send, before its gateway event (which may come later or not at all). */
  private takeInSentMessage(message: Message): void {
    this.noteConversationActivity(message.channel_id, message.id);
    this.insertMessages(message.channel_id, [{ ...message, nonce: null }]);
    this.trimOpenChannelWhileReaderAtLatest(message.channel_id);
  }

  /**
   * Your own message in a channel you are not looking at leaves it read when it was read before:
   * the instance never moves the sender's read position. Anything newer from others stays unread.
   */
  private keepReadAfterSendingElsewhere(message: Message, wasReadBefore: boolean): void {
    const channelId = message.channel_id;
    const lastRead = this.lastReadByChannel.get(channelId);
    if (!wasReadBefore || channelId === this.selectedChannelId || (lastRead && compareSnowflakes(message.id, lastRead) <= 0)) {
      return;
    }
    this.lastReadByChannel.set(channelId, message.id);
    this.unsentReadChannelIds.add(channelId);
    this.scheduleReadStateSend();
  }

  /**
   * Forwards `message` to `channelId` (ADR-0039), outside the outbox: the forward dialog shows each
   * destination's failure itself. A retry with the same nonce gets the forward already made.
   */
  async forwardMessage(channelId: Snowflake, message: Message, nonce: string): Promise<void> {
    const wasReadBefore = !this.hasUnread(channelId);
    // The instance keeps a forward's first origin, so a forward of a forward names itself here.
    const origin = { channel_id: message.channel_id, message_id: message.id };
    const forward = await this.rest.forwardMessage(channelId, origin, nonce);
    this.takeInSentMessage(forward);
    this.keepReadAfterSendingElsewhere(forward, wasReadBefore);
  }

  /** A text message to any channel, outside the outbox: the note sent after a forward. */
  async sendMessageTo(channelId: Snowflake, content: string, nonce: string): Promise<void> {
    const wasReadBefore = !this.hasUnread(channelId);
    const sent = await this.rest.sendMessage(channelId, content, nonce);
    this.takeInSentMessage(sent);
    this.keepReadAfterSendingElsewhere(sent, wasReadBefore);
  }

  private setPendingStatus(nonce: string, status: PendingMessage["status"], failureReason?: string): void {
    this.pendingMessages = this.pendingMessages.map((pending) =>
      pending.nonce === nonce ? { ...pending, status, failureReason } : pending,
    );
  }

  /** One after another, so failed messages keep their order: the whole batch is marked sending
   * first (so none can be discarded mid-way), and a failure that may pass stops it until the next
   * reconnect or a manual retry. A new session ends the batch. */
  private async resendFailedMessages(): Promise<void> {
    const gateway = this.gateway;
    const batch = this.pendingMessages.filter((candidate) => candidate.status === "failed");
    const nonces = new Set(batch.map((pending) => pending.nonce));
    this.pendingMessages = this.pendingMessages.map((pending) =>
      nonces.has(pending.nonce) ? { ...pending, status: "sending" } : pending,
    );
    for (const [index, pending] of batch.entries()) {
      if (this.gateway !== gateway) {
        return;
      }
      if (!this.pendingMessages.some((candidate) => candidate.nonce === pending.nonce)) {
        continue; // Its own `MESSAGE_CREATE` confirmed it meanwhile: the rest of the batch still goes.
      }
      if ((await this.deliver(pending)) === "failed") {
        for (const remaining of batch.slice(index + 1)) {
          this.setPendingStatus(remaining.nonce, "failed");
        }
        return;
      }
    }
  }

  /** In the message's own channel: the open channel may have changed while the editor was open. */
  async editMessage(message: Message, content: string): Promise<void> {
    const updated = await this.rest.editMessage(message.channel_id, message.id, content);
    this.applyEvent({ t: "MESSAGE_UPDATE", data: updated }, Date.now());
  }

  /** A message already gone (deleted elsewhere, its event not here yet) counts as deleted. */
  async deleteMessage(message: Message): Promise<void> {
    try {
      await this.rest.deleteMessage(message.channel_id, message.id);
    } catch (error) {
      if (!(error instanceof ApiError && error.code === "NOT_FOUND")) {
        throw error;
      }
    }
    this.applyEvent({ t: "MESSAGE_DELETE", data: { channel_id: message.channel_id, id: message.id } }, Date.now());
  }

  /**
   * `/clear` (ADR-0068): deletes the channel's newest messages passing the filters, or with
   * `dry_run` counts them. The rows go with the instance's `MESSAGE_DELETE_BULK`.
   */
  async purgeMessages(channelId: Snowflake, request: PurgeMessagesRequest): Promise<number> {
    return (await this.rest.purgeMessages(channelId, request)).count;
  }

  // --- Reactions and pins --------------------------------------------------------------------

  /**
   * Adds the user's reaction, or takes it back if they already reacted with it. Shown at once and
   * undone if the instance refuses; the error is thrown for the caller to tell. A second click
   * while the first is on its way is ignored, so the two cannot arrive out of order.
   */
  async toggleReaction(channelId: Snowflake, messageId: Snowflake, emoji: string): Promise<void> {
    const key = reactionKey(emoji);
    const flightKey = `${messageId}:${key}`;
    if (this.reactionsInFlight.has(flightKey)) {
      return;
    }
    const message =
      this.messages(channelId).find((candidate) => candidate.id === messageId) ??
      this.pinnedMessages(channelId).find((candidate) => candidate.id === messageId);
    const isRemoving = message?.reactions?.some((reaction) => reaction.emoji === key && reaction.me) ?? false;
    const applyOwnReactionLocally = (isAdding: boolean) =>
      this.updateReactions(channelId, messageId, (reactions) =>
        isAdding ? withReactionAdded(reactions, key, true) : withReactionRemoved(reactions, key, true),
      );
    this.reactionsInFlight.add(flightKey);
    applyOwnReactionLocally(!isRemoving);
    try {
      if (isRemoving) {
        await this.rest.removeOwnReaction(channelId, messageId, emoji);
      } else {
        await this.rest.addReaction(channelId, messageId, emoji);
      }
    } catch (error) {
      const isSettled =
        !(error instanceof ApiError && error.status !== 0) &&
        (await this.settleFromInstanceCopy(channelId, messageId, (cached, stored) => ({
          ...cached,
          reactions: withEmojiFrom(cached.reactions ?? [], key, stored.reactions ?? []),
        })));
      if (!isSettled) {
        applyOwnReactionLocally(isRemoving);
      }
      this.reportError(error, "react");
      throw error;
    } finally {
      this.reactionsInFlight.delete(flightKey);
    }
  }

  listReactingUsers(channelId: Snowflake, messageId: Snowflake, emoji: string): Promise<PublicUser[]> {
    return this.rest.listReactingUsers(channelId, messageId, emoji);
  }

  /** A moderator's removal: the instance's `MESSAGE_REACTION_REMOVE` updates the count. */
  removeUserReaction(channelId: Snowflake, messageId: Snowflake, emoji: string, userId: Snowflake): Promise<void> {
    return this.rest.removeUserReaction(channelId, messageId, emoji, userId);
  }

  async removeAllReactions(channelId: Snowflake, messageId: Snowflake): Promise<void> {
    await this.rest.removeAllReactions(channelId, messageId);
    this.updateReactions(channelId, messageId, () => []);
  }

  // --- Polls (ADR-0043) ------------------------------------------------------------------------

  /**
   * The user's choice of `answerId`: a single-choice poll moves the vote there, a multiple-choice
   * one toggles it. Shown at once and undone if the instance refuses; the error is thrown for the
   * caller to tell. A click while the poll's previous change is on its way is ignored, so changes
   * cannot arrive out of order.
   */
  async choosePollAnswer(channelId: Snowflake, messageId: Snowflake, answerId: number): Promise<void> {
    const poll = this.cachedPoll(channelId, messageId);
    if (poll) {
      await this.changeOwnPollVotes(channelId, messageId, ownVoteChangesForChoice(poll, answerId));
    }
  }

  /** Takes back every vote of the user on this poll ("Remove my vote"). */
  async removeOwnPollVotes(channelId: Snowflake, messageId: Snowflake): Promise<void> {
    const poll = this.cachedPoll(channelId, messageId);
    const changes = (poll?.answers ?? [])
      .filter((answer) => answer.me_voted)
      .map((answer) => ({ answerId: answer.id, change: -1 as const }));
    await this.changeOwnPollVotes(channelId, messageId, changes);
  }

  private cachedPoll(channelId: Snowflake, messageId: Snowflake) {
    const message =
      this.messages(channelId).find((candidate) => candidate.id === messageId) ??
      this.pinnedMessages(channelId).find((candidate) => candidate.id === messageId);
    return message?.poll ?? null;
  }

  /** One request per change, in order (the removal first, as the instance moves a vote). */
  private async changeOwnPollVotes(
    channelId: Snowflake,
    messageId: Snowflake,
    changes: readonly { answerId: number; change: 1 | -1 }[],
  ): Promise<void> {
    if (changes.length === 0 || this.pollVotesInFlight.has(messageId)) {
      return;
    }
    const applyLocally = (answerId: number, change: 1 | -1) =>
      this.updateCachedMessage(channelId, messageId, (message) =>
        message.poll ? { ...message, poll: withPollVote(message.poll, answerId, change, true) } : message,
      );
    this.pollVotesInFlight.add(messageId);
    for (const { answerId, change } of changes) {
      applyLocally(answerId, change);
    }
    let sent = 0;
    try {
      // A single-choice move is one PUT: the instance takes the old vote back itself.
      const requests = changes.some((candidate) => candidate.change === 1)
        ? changes.filter((candidate) => candidate.change === 1)
        : changes;
      for (const { answerId, change } of requests) {
        await (change === 1
          ? this.rest.addPollVote(channelId, messageId, answerId)
          : this.rest.removePollVote(channelId, messageId, answerId));
        sent += 1;
      }
    } catch (error) {
      // A lost answer may hide a vote the instance kept, and its echo may already have come: the
      // instance's copy settles it. A refusal, or a copy out of reach, undoes only what the
      // instance did not take: a move is one request, so all of it; a "Remove my vote" keeps the
      // removals that went through.
      const isSettled =
        !(error instanceof ApiError && error.status !== 0) &&
        (await this.settleFromInstanceCopy(channelId, messageId, (cached, stored) => ({
          ...cached,
          poll: stored.poll ?? cached.poll,
        })));
      if (!isSettled) {
        for (const { answerId, change } of changes.slice(sent).reverse()) {
          applyLocally(answerId, change === 1 ? -1 : 1);
        }
      }
      this.reportError(error, "vote in poll");
      throw error;
    } finally {
      this.pollVotesInFlight.delete(messageId);
    }
  }

  /**
   * After an answer lost on the way (status 0, timeouts included), the change may or may not have
   * been kept: `settle` takes from the instance's copy of the message only what the failed change
   * touched (one emoji, or the poll), so the user's other changes in flight keep their state.
   * `false` when the copy could not be read (offline, most often): the caller undoes its change.
   */
  private async settleFromInstanceCopy(
    channelId: Snowflake,
    messageId: Snowflake,
    settle: (cached: Message, stored: Message) => Message,
  ): Promise<boolean> {
    try {
      // The page just before the next id holds the message alone (there is no single-message route).
      const [stored] = await this.rest.listMessages(channelId, (BigInt(messageId) + 1n).toString(), 1);
      if (stored?.id !== messageId) {
        return true; // Deleted meanwhile: its `MESSAGE_DELETE` takes the row away.
      }
      this.updateCachedMessage(channelId, messageId, (cached) => settle(cached, stored));
      return true;
    } catch (error) {
      this.reportError(error, "reload message");
      return false;
    }
  }

  // --- Checklists and progress bars (ADR-0047) ---------------------------------------------------

  /**
   * Ticks or unticks an item for the user: shown at once (with the user as who ticked it), then the
   * instance's answer replaces it. Undone only when the instance refuses (an `ApiError` with a
   * status) and nothing newer came meanwhile; a lost answer may hide a kept tick, so the instance's
   * copy settles it. A click while the item's previous tick is on its way is ignored.
   */
  async toggleChecklistItem(channelId: Snowflake, messageId: Snowflake, itemId: number): Promise<void> {
    const flightKey = `${messageId}:${itemId}`;
    const before = this.cachedMessageAnywhere(channelId, messageId)?.checklist;
    const item = before?.items.find((candidate) => candidate.id === itemId);
    if (!before || !item || !this.user || this.checklistTicksInFlight.has(flightKey)) {
      return;
    }
    const isTicking = item.checked === undefined;
    const setLocally = (tick: typeof item.checked) =>
      this.updateCachedMessage(channelId, messageId, (message) =>
        message.checklist ? { ...message, checklist: withItemTick(message.checklist, itemId, tick) } : message,
      );
    this.checklistTicksInFlight.add(flightKey);
    setLocally(isTicking ? { user_id: this.user.id, at_unix_milliseconds: Date.now() } : undefined);
    try {
      const checklist = await this.rest.setChecklistItemTicked(channelId, messageId, itemId, isTicking);
      this.applyChecklist(channelId, messageId, checklist);
    } catch (error) {
      const isSettled =
        !(error instanceof ApiError && error.status !== 0) &&
        (await this.settleFromInstanceCopy(channelId, messageId, (cached, stored) => ({
          ...cached,
          // The instance's copy wins even at the same revision: the cached one holds the guess.
          checklist:
            stored.checklist && cached.checklist && stored.checklist.revision >= cached.checklist.revision
              ? stored.checklist
              : cached.checklist,
        })));
      const now = this.cachedMessageAnywhere(channelId, messageId)?.checklist;
      if (!isSettled && now?.revision === before.revision) {
        setLocally(item.checked);
      }
      this.reportError(error, "tick checklist item");
      throw error;
    } finally {
      this.checklistTicksInFlight.delete(flightKey);
    }
  }

  async addChecklistItem(channelId: Snowflake, messageId: Snowflake, text: string): Promise<void> {
    this.applyChecklist(channelId, messageId, await this.rest.addChecklistItem(channelId, messageId, text));
  }

  async renameChecklistItem(channelId: Snowflake, messageId: Snowflake, itemId: number, text: string): Promise<void> {
    this.applyChecklist(channelId, messageId, await this.rest.renameChecklistItem(channelId, messageId, itemId, text));
  }

  async removeChecklistItem(channelId: Snowflake, messageId: Snowflake, itemId: number): Promise<void> {
    this.applyChecklist(channelId, messageId, await this.rest.removeChecklistItem(channelId, messageId, itemId));
  }

  async updateProgressBar(channelId: Snowflake, messageId: Snowflake, bar: NewProgressBar): Promise<void> {
    this.applyProgressBar(channelId, messageId, await this.rest.updateProgressBar(channelId, messageId, bar));
  }

  private applyChecklist(channelId: Snowflake, messageId: Snowflake, checklist: Checklist): void {
    this.updateCachedMessage(channelId, messageId, (message) => {
      const newest = newestTracker(message.checklist, checklist);
      return newest === message.checklist ? message : { ...message, checklist: newest };
    });
  }

  private applyProgressBar(channelId: Snowflake, messageId: Snowflake, bar: ProgressBar): void {
    this.updateCachedMessage(channelId, messageId, (message) => {
      const newest = newestTracker(message.progress_bar, bar);
      return newest === message.progress_bar ? message : { ...message, progress_bar: newest };
    });
  }

  // --- Role menus and roles on joining (ADR-0069) ----------------------------------------------

  /** A manager replaces the menu; the answer is kept unless an event brought a newer revision. */
  async updateRoleMenu(channelId: Snowflake, messageId: Snowflake, roleMenu: NewRoleMenu): Promise<void> {
    this.applyRoleMenu(channelId, messageId, await this.rest.updateRoleMenu(channelId, messageId, roleMenu));
  }

  async setRoleMenuClosed(channelId: Snowflake, messageId: Snowflake, isClosed: boolean): Promise<void> {
    this.applyRoleMenu(channelId, messageId, await this.rest.setRoleMenuClosed(channelId, messageId, isClosed));
  }

  /**
   * The user takes or gives back a menu's role in `guildId`. Their roles afterwards are applied at
   * once, as their own `GUILD_MEMBER_UPDATE` would (which may come later, or not at all when nothing
   * changed).
   */
  async setRoleMenuRoleTaken(
    guildId: Snowflake,
    channelId: Snowflake,
    messageId: Snowflake,
    roleId: Snowflake,
    isTaken: boolean,
  ): Promise<void> {
    const generation = this.ownMemberUpdateGeneration;
    const { role_ids } = await this.rest.setRoleMenuRoleTaken(channelId, messageId, roleId, isTaken);
    // The user's own `GUILD_MEMBER_UPDATE` came meanwhile: it is newer than this answer.
    if (this.user && generation === this.ownMemberUpdateGeneration) {
      this.applyEvent({ t: "GUILD_MEMBER_UPDATE", data: { guild_id: guildId, user_id: this.user.id, role_ids } }, Date.now());
    }
  }

  async joinRoleIds(guildId: Snowflake): Promise<Snowflake[]> {
    return (await this.rest.getJoinRoles(guildId)).role_ids;
  }

  async setJoinRoleIds(guildId: Snowflake, roleIds: readonly Snowflake[]): Promise<Snowflake[]> {
    return (await this.rest.setJoinRoles(guildId, roleIds)).role_ids;
  }

  private applyRoleMenu(channelId: Snowflake, messageId: Snowflake, roleMenu: RoleMenu): void {
    this.updateCachedMessage(channelId, messageId, (message) => {
      const newest = newestTracker(message.role_menu, roleMenu);
      return newest === message.role_menu ? message : { ...message, role_menu: newest };
    });
  }

  private cachedMessageAnywhere(channelId: Snowflake, messageId: Snowflake): Message | undefined {
    return (
      this.messages(channelId).find((candidate) => candidate.id === messageId) ??
      this.pinnedMessages(channelId).find((candidate) => candidate.id === messageId)
    );
  }

  listPollVoters(channelId: Snowflake, messageId: Snowflake, answerId: number, after?: Snowflake): Promise<PublicUser[]> {
    return this.rest.listPollVoters(channelId, messageId, answerId, after);
  }

  /** The author ends the poll now; shown at once, and the instance's `MESSAGE_UPDATE` confirms it. */
  async endPoll(message: Message): Promise<void> {
    await this.rest.endPoll(message.channel_id, message.id);
    const endedAt = Date.now();
    this.updateCachedMessage(message.channel_id, message.id, (cached) =>
      cached.poll && cached.poll.ended_at_unix_milliseconds === undefined
        ? { ...cached, poll: { ...cached.poll, ended_at_unix_milliseconds: endedAt } }
        : cached,
    );
  }

  pinnedMessages(channelId: Snowflake): Message[] {
    const pins = this.pinsByChannel.get(channelId);
    return pins?.status === "loaded" ? pins.messages : [];
  }

  /**
   * Searches a server's channels the user can read, or with `guildId` null their conversations
   * (ADR-0029). Day filters use this browser's time zone. Failures are thrown for the caller to
   * describe (`RATE_LIMITED` when typed too fast or while this user's previous search still runs:
   * wait for each answer before sending the next; `VALIDATION_FAILED` for an oversized query).
   */
  searchMessages(
    guildId: Snowflake | null,
    query: Omit<MessageSearchQuery, "utc_offset_minutes">,
  ): Promise<MessageSearchResults> {
    // getTimezoneOffset counts minutes west of UTC; the instance wants minutes east. `|| 0` turns -0 into 0.
    // shortcut: today's offset applies to every day filter, so a day across a daylight saving change
    // is off by an hour at its edges; send the offset per date if that ever matters.
    const utcOffsetMinutes = -new Date().getTimezoneOffset() || 0;
    return this.rest.searchMessages(guildId, { ...query, utc_offset_minutes: utcOffsetMinutes });
  }

  /** Asks the instance again unless the pins are loaded or on their way (`force` for Try again). */
  async loadPins(channelId: Snowflake, force = false): Promise<void> {
    const current = this.pinsByChannel.get(channelId);
    if (!force && (current?.status === "loaded" || current?.status === "loading")) {
      return;
    }
    this.pinsByChannel.set(channelId, { status: "loading" });
    this.pinsChangedWhileLoading.delete(channelId);
    try {
      const messages = await this.rest.listPins(channelId);
      if (!this.isKnownChannel(channelId)) {
        return;
      }
      if (this.pinsChangedWhileLoading.delete(channelId)) {
        // The answer may predate a pin, an unpin or a reaction: ask for a fresh one.
        await this.loadPins(channelId, true);
        return;
      }
      this.pinsByChannel.set(channelId, { status: "loaded", messages });
    } catch (error) {
      if (this.isKnownChannel(channelId)) {
        this.pinsByChannel.set(channelId, { status: "failed" });
      }
      this.reportError(error, "load pins");
    }
  }

  /** The instance answers with no message: the change is applied here, and its event repeats it. */
  async setPinned(message: Message, isPinned: boolean): Promise<void> {
    if (isPinned) {
      await this.rest.pinMessage(message.channel_id, message.id);
    } else {
      await this.rest.unpinMessage(message.channel_id, message.id);
    }
    const cached = this.messages(message.channel_id).find((candidate) => candidate.id === message.id) ?? message;
    const changed = { ...cached, pinned: isPinned };
    const messages = this.messagesByChannel.get(message.channel_id);
    if (messages) {
      this.messagesByChannel.set(
        message.channel_id,
        messages.map((candidate) => (candidate.id === message.id ? changed : candidate)),
      );
    }
    this.applyPinnedState(changed);
  }

  /** At most one indicator every few seconds while typing. */
  noteTyping(): void {
    const channelId = this.selectedChannelId;
    const now = Date.now();
    if (!channelId || now - this.lastTypingSentAt < TYPING_SEND_INTERVAL_MILLISECONDS) {
      return;
    }
    this.lastTypingSentAt = now;
    this.rest.startTyping(channelId).catch((error: unknown) => this.reportError(error, "typing"));
  }

  // --- Account -------------------------------------------------------------------------------

  /** Renames the account (ADR-0048): its one name, unique whatever the case and accents. */
  async updateDisplayName(displayName: string): Promise<void> {
    this.applyCurrentUser(await this.rest.updateCurrentUser({ display_name: displayName.trim() }));
  }

  /** Never says who holds a taken name; rejects with `VALIDATION_FAILED` for a name breaking the rules. */
  async isNameAvailable(name: string): Promise<boolean> {
    return (await this.rest.nameAvailability(name)).is_available;
  }

  /**
   * Keeps this tab's own pick in step with the others, so a status chosen here never sends back a
   * custom status another device already changed. While this session is live, the user can only
   * look offline by going invisible; the custom status then stays as this tab knew it.
   */
  private applyOwnPresenceFromAnotherDevice(presence: Presence): void {
    if (!this.user || presence.user_id !== this.user.id) {
      return;
    }
    this.user =
      presence.status === "offline"
        ? { ...this.user, status: "invisible" }
        : { ...this.user, status: presence.status, custom_status: presence.custom_status ?? null };
  }

  // --- Friends (ADR-0025): `relationships`, under the names components already use -----------

  get relationshipByUserId(): ReadonlyMap<Snowflake, Relationship> {
    return this.relationships.byUserId;
  }

  relationshipsOfKind(kind: RelationshipKind): Relationship[] {
    return this.relationships.ofKind(kind);
  }

  incomingRequestCount(): number {
    return this.relationships.incomingRequestCount();
  }

  isBlocked(userId: Snowflake): boolean {
    return this.relationships.isBlocked(userId);
  }

  sendFriendRequest(target: FriendRequestTarget): Promise<Relationship> {
    return this.relationships.sendFriendRequest(target);
  }

  acceptFriendRequest(userId: Snowflake): Promise<void> {
    return this.relationships.acceptFriendRequest(userId);
  }

  blockUser(userId: Snowflake): Promise<void> {
    return this.relationships.blockUser(userId);
  }

  removeRelationship(userId: Snowflake): Promise<void> {
    return this.relationships.removeRelationship(userId);
  }

  /** A blank custom status clears it. */
  async updatePresence(status: ChosenStatus, customStatus: string | null): Promise<void> {
    this.applyCurrentUser(await this.rest.updatePresence(status, customStatus?.trim() || null));
  }

  /**
   * What this client shows for `userId`. The signed-in user sees their own pick, invisible as
   * offline, even before the instance echoes it.
   */
  presenceOf(userId: Snowflake): PresenceStatus {
    if (userId === this.user?.id) {
      const chosen = this.user.status ?? "online";
      return chosen === "invisible" ? "offline" : chosen;
    }
    return this.presenceByUserId.get(userId)?.status ?? "offline";
  }

  /** `null` for offline and invisible users, and for the signed-in user without one. */
  customStatusOf(userId: Snowflake): string | null {
    if (userId === this.user?.id) {
      return this.user.status === "invisible" ? null : (this.user.custom_status ?? null);
    }
    return this.presenceByUserId.get(userId)?.custom_status ?? null;
  }

  /** Signs out the other devices; this session stays. */
  changePassword(currentPassword: string, newPassword: string): Promise<void> {
    return this.rest.changePassword(currentPassword, newPassword);
  }

  /** Resized and compressed by the instance first: a large animated GIF takes a second or two. */
  async setProfileImage(kind: ProfileImageKind, file: File, crop: PictureCrop | null): Promise<void> {
    this.applyCurrentUser(await this.rest.setProfileImage(kind, file, crop));
  }

  async removeProfileImage(kind: ProfileImageKind): Promise<void> {
    this.applyCurrentUser(await this.rest.removeProfileImage(kind));
  }

  /** The gateway sends the same `USER_UPDATE`; applying the answer shows the change at once. */
  private applyCurrentUser(user: CurrentUser): void {
    this.user = user;
    this.applyUserUpdate(user);
  }

  // --- Servers and conversations -------------------------------------------------------------

  /** Returns the new server, so its icon can follow. */
  async createServer(name: string, initialCategories?: readonly InitialCategory[]): Promise<Guild> {
    const guild = await this.rest.createGuild(name, initialCategories);
    this.upsertGuild(guild);
    this.selectGuild(guild.id, null);
    return guild;
  }

  /** The guild a code opens, shown before joining; refused as joining would be. */
  async previewInvite(code: string): Promise<InvitePreview> {
    return await this.rest.previewInvite(code);
  }

  async joinServer(code: string): Promise<void> {
    const guild = await this.rest.joinWithInvite(code);
    this.upsertGuild(guild);
    this.selectGuild(guild.id, null);
  }

  /** For any server, open or not: the strip's menu invites without opening it. */
  async createInvite(guildId: Snowflake, limits: InviteLimits): Promise<Invite> {
    return await this.rest.createInvite(guildId, limits);
  }

  /** A text channel opens once created; a category or a voice channel does not. */
  async createChannel(
    kind: ChannelKind,
    name: string,
    topic = "",
    categoryId: Snowflake | null = null,
    userLimit: number | null = null,
  ): Promise<void> {
    const guildId = this.selectedGuildId;
    if (!guildId) {
      return;
    }
    const channel = await this.rest.createChannel(guildId, kind, name, topic, categoryId, userLimit);
    this.applyEvent({ t: "CHANNEL_CREATE", data: channel }, Date.now());
    if (kind === "text" && this.selectedGuildId === guildId) {
      this.selectChannel(channel.id);
    }
  }

  /** Removed at once: a removal cannot bring older state back. */
  async deleteChannel(guildId: Snowflake, channelId: Snowflake): Promise<void> {
    await this.rest.deleteChannel(channelId);
    this.applyEvent({ t: "CHANNEL_DELETE", data: { guild_id: guildId, id: channelId } }, Date.now());
  }

  /**
   * The moves show when the gateway's `GUILD_CREATE` arrives (one snapshot per member rather than
   * an event per moved channel), as other server settings do.
   */
  async reorderChannels(guildId: Snowflake, placements: readonly ChannelPlacement[]): Promise<void> {
    await this.rest.reorderChannels(guildId, placements);
  }

  async leaveServer(guildId: Snowflake): Promise<void> {
    await this.rest.leaveGuild(guildId);
    this.removeGuild(guildId);
  }

  // --- Server settings ----------------------------------------------------------------------
  // Edits show when the gateway brings them, never from the REST answer: an answer arriving after
  // a newer event would put older state back. Only removals (which cannot bring anything back)
  // and a created role (which the page selects at once) are applied from the answer.

  async renameServer(guildId: Snowflake, name: string): Promise<void> {
    await this.rest.renameGuild(guildId, name);
  }

  /** Cropped and compressed by the instance first: a large animated GIF takes a second or two. */
  async setServerIcon(guildId: Snowflake, file: File, crop: PictureCrop | null): Promise<void> {
    await this.rest.setGuildIcon(guildId, file, crop);
  }

  async removeServerIcon(guildId: Snowflake): Promise<void> {
    await this.rest.removeGuildIcon(guildId);
  }

  // --- Channel settings ---------------------------------------------------------------------

  async updateChannel(channelId: Snowflake, changes: ChannelChanges): Promise<void> {
    await this.rest.updateChannel(channelId, changes);
  }

  async setChannelIcon(channelId: Snowflake, file: File, crop: PictureCrop | null): Promise<void> {
    await this.rest.setChannelIcon(channelId, file, crop);
  }

  async removeChannelIcon(channelId: Snowflake): Promise<void> {
    await this.rest.removeChannelIcon(channelId);
  }

  async setPermissionOverwrite(channelId: Snowflake, overwrite: PermissionOverwrite): Promise<void> {
    await this.rest.setPermissionOverwrite(channelId, overwrite.id, {
      kind: overwrite.kind,
      allow: overwrite.allow,
      deny: overwrite.deny,
    });
  }

  async deletePermissionOverwrite(channelId: Snowflake, targetId: Snowflake): Promise<void> {
    await this.rest.deletePermissionOverwrite(channelId, targetId);
  }

  async deleteServer(guildId: Snowflake): Promise<void> {
    await this.rest.deleteGuild(guildId);
    this.removeGuild(guildId);
  }

  /**
   * Every role of the user's guilds by id, `@everyone` left out (it is mentioned by its word), for
   * `<@&id>` mentions (ADR-0040). Channel and member events replace the guild but keep its roles:
   * the same map then spares every message row a new parse.
   */
  readonly knownRoles: ReadonlyMap<Snowflake, Role> = $derived.by(() => {
    const lists = this.guilds.map((guild) => guild.roles);
    const isUnchanged =
      lists.length === this.knownRoleLists.length && lists.every((list, index) => list === this.knownRoleLists[index]);
    if (!isUnchanged) {
      this.knownRoleLists = lists;
      this.knownRoleMap = new Map(
        this.guilds.flatMap((guild) => guild.roles.filter((role) => role.id !== guild.id).map((role) => [role.id, role] as const)),
      );
    }
    return this.knownRoleMap;
  });
  /** The lists `knownRoles` was last built from; never reactive. */
  private knownRoleLists: readonly Role[][] = [];
  private knownRoleMap: ReadonlyMap<Snowflake, Role> = new Map();

  // --- Custom emoji (ADR-0028): `customEmojis`, under the names components already use -------

  get knownCustomEmojis(): ReadonlyMap<Snowflake, CustomEmoji> {
    return this.customEmojis.known;
  }

  emojisOf(guildId: Snowflake): CustomEmoji[] {
    return this.customEmojis.emojisOf(guildId);
  }

  createEmoji(guildId: Snowflake, name: string, file: File): Promise<CustomEmoji> {
    return this.customEmojis.createEmoji(guildId, name, file);
  }

  renameEmoji(guildId: Snowflake, emojiId: Snowflake, name: string): Promise<void> {
    return this.customEmojis.renameEmoji(guildId, emojiId, name);
  }

  deleteEmoji(guildId: Snowflake, emojiId: Snowflake): Promise<void> {
    return this.customEmojis.deleteEmoji(guildId, emojiId);
  }

  private applyRoles(guildId: Snowflake, roles: Role[]): void {
    this.applyEvent({ t: "GUILD_ROLES_UPDATE", data: { guild_id: guildId, roles } }, Date.now());
  }

  private rolesOf(guildId: Snowflake): Role[] {
    return this.guilds.find((guild) => guild.id === guildId)?.roles ?? [];
  }

  /** The new role sits just above `@everyone`, pushing the others up one, as the server does. */
  async createRole(guildId: Snowflake, name: string): Promise<Role> {
    const created = await this.rest.createRole(guildId, name);
    const roles = this.rolesOf(guildId);
    // The gateway's list may have come first; it already holds the new order then.
    if (!roles.some((role) => role.id === created.id)) {
      this.applyRoles(guildId, [
        ...roles.map((role) => (role.id === guildId ? role : { ...role, position: role.position + 1 })),
        created,
      ]);
    }
    return created;
  }

  async updateRole(
    guildId: Snowflake,
    roleId: Snowflake,
    changes: RoleChanges,
  ): Promise<void> {
    await this.rest.updateRole(guildId, roleId, changes);
  }

  async deleteRole(guildId: Snowflake, roleId: Snowflake): Promise<void> {
    await this.rest.deleteRole(guildId, roleId);
    this.applyRoles(
      guildId,
      this.rolesOf(guildId).filter((role) => role.id !== roleId),
    );
  }

  /** The new icon arrives with the gateway's `GUILD_ROLES_UPDATE`, as other role edits (ADR-0050). */
  async setRoleIcon(
    guildId: Snowflake,
    roleId: Snowflake,
    icon: { kind: "picture"; file: File } | { kind: "emoji"; emoji: string } | { kind: "none" },
  ): Promise<void> {
    switch (icon.kind) {
      case "picture":
        await this.rest.setRoleIconPicture(guildId, roleId, icon.file);
        return;
      case "emoji":
        await this.rest.setRoleIconEmoji(guildId, roleId, icon.emoji);
        return;
      case "none":
        await this.rest.removeRoleIcon(guildId, roleId);
        return;
      default: {
        const unknown: never = icon;
        throw new Error(`unknown role icon change ${JSON.stringify(unknown)}`);
      }
    }
  }

  /** "About me" and links (ADR-0050), read when a profile opens: no gateway event carries them. */
  loadUserProfile(userId: Snowflake): Promise<UserProfile> {
    return this.rest.userProfile(userId);
  }

  updateMyProfile(request: UpdateUserProfileRequest): Promise<UserProfile> {
    return this.rest.updateMyProfile(request);
  }

  async reorderRoles(guildId: Snowflake, roleIds: readonly Snowflake[]): Promise<void> {
    await this.rest.reorderRoles(guildId, roleIds);
  }

  async setMemberRole(guildId: Snowflake, userId: Snowflake, roleId: Snowflake, isGiven: boolean): Promise<void> {
    await (isGiven
      ? this.rest.addMemberRole(guildId, userId, roleId)
      : this.rest.removeMemberRole(guildId, userId, roleId));
  }

  /** `banReason` is null for a kick, the (possibly empty) reason of a ban otherwise. */
  async removeMember(guildId: Snowflake, userId: Snowflake, banReason: string | null): Promise<void> {
    await (banReason === null
      ? this.rest.kickMember(guildId, userId)
      : this.rest.banMember(guildId, userId, banReason));
    this.applyEvent({ t: "GUILD_MEMBER_REMOVE", data: { guild_id: guildId, user_id: userId } }, Date.now());
  }

  async openDirectMessage(userId: Snowflake): Promise<void> {
    const conversation = await this.rest.openDirectMessage(userId);
    this.upsertConversation(conversation);
    this.selectGuild(null, conversation.id);
  }

  /**
   * The "New message" picker: one person opens the one-to-one conversation, several start a new
   * group (ADR-0026).
   */
  async startConversation(userIds: Snowflake[], groupName = ""): Promise<void> {
    const [onlyUserId] = userIds;
    if (userIds.length === 1 && onlyUserId !== undefined) {
      await this.openDirectMessage(onlyUserId);
      return;
    }
    const group = await this.rest.createGroupConversation(userIds, groupName.trim());
    this.upsertConversation(group);
    this.selectGuild(null, group.id);
  }

  async renameGroupConversation(channelId: Snowflake, name: string): Promise<void> {
    this.applyGroupAnswer(await this.rest.renameGroupConversation(channelId, name.trim()));
  }

  async addGroupParticipant(channelId: Snowflake, userId: Snowflake): Promise<void> {
    this.applyGroupAnswer(await this.rest.addGroupParticipant(channelId, userId));
  }

  /** The instance's answer about a group, unless the group left meanwhile (a delete event came first). */
  private applyGroupAnswer(group: DirectMessageChannel): void {
    if (this.conversations.some((channel) => channel.id === group.id)) {
      this.upsertConversation(group);
    }
  }

  /** The owner removes someone; removing oneself leaves (see `leaveGroupConversation`). */
  async removeGroupParticipant(channelId: Snowflake, userId: Snowflake): Promise<void> {
    await this.rest.removeGroupParticipant(channelId, userId);
    // At once, not on the gateway's update: the sheet moves focus to the next row when this one goes.
    const group = this.conversations.find((channel) => channel.id === channelId);
    if (group) {
      this.upsertConversation({ ...group, recipients: group.recipients.filter((recipient) => recipient.id !== userId) });
    }
  }

  async leaveGroupConversation(channelId: Snowflake): Promise<void> {
    const userId = this.user?.id;
    if (!userId) {
      return;
    }
    this.channelIdsBeingLeft.add(channelId);
    try {
      await this.rest.removeGroupParticipant(channelId, userId);
      this.dropConversation(channelId);
    } finally {
      this.channelIdsBeingLeft.delete(channelId);
    }
  }

  /**
   * Archives a conversation for the user, or brings it back among the recent ones (ADR-0070). Their
   * other devices follow through the gateway.
   */
  async setConversationArchived(channelId: Snowflake, isArchived: boolean): Promise<void> {
    const seenLastMessageId = this.conversations.find((channel) => channel.id === channelId)?.last_message_id ?? null;
    await this.rest.setConversationArchived(channelId, isArchived);
    const conversation = this.conversations.find((channel) => channel.id === channelId);
    // A message that came meanwhile unarchived it on the instance too: the answer is stale then.
    if (
      conversation &&
      (conversation.last_message_id ?? null) === seenLastMessageId &&
      (conversation.is_archived ?? false) !== isArchived
    ) {
      this.upsertConversation({ ...conversation, is_archived: isArchived });
    }
  }

  /**
   * Deletes the conversation for everyone, or leaves a group the user does not own, as the
   * instance decides (ADR-0070). Answers which one happened.
   */
  async removeConversation(channelId: Snowflake): Promise<ConversationRemoval> {
    const conversation = this.conversations.find((channel) => channel.id === channelId);
    const removal = conversation ? conversationRemoval(conversation, this.user?.id ?? null) : "delete-for-everyone";
    if (removal === "leave-group") {
      await this.leaveGroupConversation(channelId);
    } else {
      await this.rest.deleteConversation(channelId);
      this.dropConversation(channelId, true);
    }
    return removal;
  }

  /** A conversation the user can no longer read: gone from the list, and left if open. */
  private dropConversation(channelId: Snowflake, isDeletedForEveryone = false): void {
    const conversation = this.conversations.find((channel) => channel.id === channelId);
    this.conversations = this.conversations.filter((channel) => channel.id !== channelId);
    this.forgetChannel(channelId);
    this.dropCall(channelId);
    if (this.selectedChannelId === channelId && this.selectedGuildId === null) {
      this.selectGuild(null, null);
      if (conversation) {
        this.closedConversation = {
          conversation,
          reason: isDeletedForEveryone ? "deleted" : this.channelIdsBeingLeft.has(channelId) ? "left" : "removed",
        };
      }
    }
  }

  // --- Voice ---------------------------------------------------------------------------------

  /** Who is connected to a voice channel, in the order they came. */
  voiceParticipants(channelId: Snowflake): VoiceState[] {
    return [...this.voiceStatesByUserId.values()].filter((state) => state.channel_id === channelId);
  }

  /** The channel `voice` is in or joining, and its server. */
  get voiceChannel(): { guild: Guild; channel: Channel } | null {
    const channelId = this.voice.channelId;
    for (const guild of this.guilds) {
      const channel = guild.channels.find((candidate) => candidate.id === channelId);
      if (channel) {
        return { guild, channel };
      }
    }
    return null;
  }

  /** The name the server's member list knows, for announcements. */
  private voiceMemberName(guildId: Snowflake, userId: Snowflake): string {
    const user = this.membersByGuild.get(guildId)?.find((member) => member.user.id === userId)?.user;
    return user ? user.display_name.trim() || user.username : strings.voice.someone;
  }

  private applyVoiceState(state: VoiceState): void {
    const previous = this.voiceStatesByUserId.get(state.user_id);
    if (!this.isKnownChannel(state.channel_id)) {
      // Gone where this reader cannot see: left, as far as they know.
      if (previous !== undefined) {
        this.dropVoiceState(state.user_id, previous.channel_id);
      }
      return;
    }
    if (previous?.channel_id !== state.channel_id) {
      // Delete first, so a move puts them last in their new channel, in join order.
      this.voiceStatesByUserId.delete(state.user_id);
      this.speakingUserIds.delete(state.user_id);
    }
    this.voiceStatesByUserId.set(state.user_id, state);
    this.notePeerChange(state.guild_id, state.user_id, participantChange(previous, state, this.voice.channelId), state.join_sound_id);
  }

  private dropVoiceState(userId: Snowflake, channelId: Snowflake): void {
    const previous = this.voiceStatesByUserId.get(userId);
    // A late delete for a channel they already moved out of changes nothing.
    if (previous === undefined || previous.channel_id !== channelId) {
      return;
    }
    this.voiceStatesByUserId.delete(userId);
    this.speakingUserIds.delete(userId);
    if (userId === this.user?.id) {
      this.voice.noteOwnStateDropped(channelId);
    }
    this.notePeerChange(previous.guild_id, userId, participantChange(previous, undefined, this.voice.channelId));
  }

  /**
   * Someone else came into or left your channel: an announcement, and their join sound (ADR-0032)
   * or the soft chime.
   */
  private notePeerChange(
    guildId: Snowflake,
    userId: Snowflake,
    change: "joined" | "left" | null,
    joinSoundId?: Snowflake | null,
  ): void {
    const place = this.voiceChannel;
    if (change === null || userId === this.user?.id || this.voice.phase !== "connected" || !place) {
      return;
    }
    const name = this.voiceMemberName(guildId, userId);
    this.voiceAnnouncement =
      change === "joined" ? strings.voice.peerJoined(name, place.channel.name) : strings.voice.peerLeft(name, place.channel.name);
    if (change === "left") {
      this.voice.onCue?.("peer-leave");
      return;
    }
    if (!this.soundboard.playPeerJoinSound(place.guild, userId, joinSoundId)) {
      this.voice.onCue?.("peer-join");
    }
  }

  // --- Private calls (ADR-0062, mirrors `mellow_client_core::state::calls`) -------------------

  private isConversation(channelId: Snowflake): boolean {
    return this.conversations.some((channel) => channel.id === channelId);
  }

  /**
   * What the call of `channelId` is for the signed-in user; `null` without a call there. A ringing
   * this device silenced (declined, or rung out) reads as joinable.
   */
  callPhaseOf(channelId: Snowflake): CallPhase | null {
    const call = this.callsByChannelId.get(channelId);
    const userId = this.user?.id;
    if (!call || !userId) {
      return null;
    }
    const phase = callPhase(call, userId);
    return phase === "incoming" && this.silencedRingKeys.has(ringKeyOf(call)) ? "joinable" : phase;
  }

  /** The calls ringing the signed-in user now, oldest first: the incoming call card shows the first. */
  get incomingCalls(): Call[] {
    const userId = this.user?.id;
    return userId
      ? incomingCallsOf(this.callsByChannelId.values(), userId).filter((call) => !this.silencedRingKeys.has(ringKeyOf(call)))
      : [];
  }

  /** The first time a call rings the user here: it stops ringing on this device after its timeout. */
  private timeRinging(call: Call): void {
    const userId = this.user?.id;
    const key = ringKeyOf(call);
    if (!userId || !call.ringing_user_ids.includes(userId) || this.ringTimers.has(key) || this.silencedRingKeys.has(key)) {
      return;
    }
    // Answering may follow: RNNoise loads while it rings, so answering does not wait for it.
    this.voice.preloadNoiseSuppressor();
    this.ringTimers.set(
      key,
      setTimeout(() => {
        this.ringTimers.delete(key);
        this.silencedRingKeys.add(key);
      }, localRingMilliseconds(call, Date.now())),
    );
  }

  private forgetRinging(key: string): void {
    const timer = this.ringTimers.get(key);
    if (timer !== undefined) {
      clearTimeout(timer);
      this.ringTimers.delete(key);
    }
    this.silencedRingKeys.delete(key);
  }

  /**
   * Connected to a call or a voice channel, from this tab or another device: a new call then plays
   * the short call-waiting cue instead of the ringtone.
   */
  get isInACallOrVoiceChannel(): boolean {
    const userId = this.user?.id;
    if (!userId) {
      return false;
    }
    return (
      this.voice.phase !== "idle" ||
      this.voiceStatesByUserId.has(userId) ||
      [...this.callsByChannelId.values()].some((call) => call.participants.some((participant) => participant.user_id === userId))
    );
  }

  /** Someone the user blocked may still be in a group's call: they start with their sound off there. */
  isMutedByDefaultInCalls(userId: Snowflake): boolean {
    return this.isBlocked(userId);
  }

  /** In the call this tab is in, someone the user blocked: off until turned up (never stored). */
  private isMutedByDefaultInThisCall(userId: Snowflake): boolean {
    const channelId = this.voice.channelId;
    const call = channelId === null ? undefined : this.callsByChannelId.get(channelId);
    return (
      call !== undefined &&
      call.participants.some((participant) => participant.user_id === userId) &&
      this.isMutedByDefaultInCalls(userId)
    );
  }

  /** The conversation this tab's voice is in or joining, when it is a call. */
  get callConversation(): DirectMessageChannel | null {
    const channelId = this.voice.channelId;
    return channelId === null ? null : (this.conversations.find((channel) => channel.id === channelId) ?? null);
  }

  /**
   * Starts the conversation's call (or answers the one going on), then joins it and shows it. A
   * refusal goes to `callProblem`, which the voice panel's slot shows.
   */
  async startCall(channelId: Snowflake): Promise<void> {
    if (this.voice.channelId === channelId && this.voice.phase !== "idle") {
      this.voice.openCallView();
      return;
    }
    if (this.callsBeingStarted.has(channelId)) {
      return;
    }
    this.callsBeingStarted.add(channelId);
    this.callsEndedWhileStarting.delete(channelId);
    this.callProblem = null;
    let call: Call;
    try {
      call = await this.rest.startCall(channelId);
    } catch (error) {
      console.warn("couldn't start a call", error);
      this.callProblem = { channelId, failure: callStartFailureOf(error) };
      return;
    } finally {
      this.callsBeingStarted.delete(channelId);
    }
    // The answer may come after the gateway's events, or before them: the gateway's call wins, and
    // a call they already ended stays ended.
    const hasEnded = this.callsEndedWhileStarting.delete(channelId) || this.endedCallMessageIds.has(call.message_id);
    if (!this.callsByChannelId.has(channelId) && !hasEnded) {
      this.applyCall(call);
    }
    await this.joinCall(channelId);
  }

  /** The profile's "Call": opens the one-to-one conversation, then calls in it. */
  async callUser(userId: Snowflake): Promise<void> {
    const conversation = await this.rest.openDirectMessage(userId);
    this.upsertConversation(conversation);
    this.selectGuild(null, conversation.id);
    await this.startCall(conversation.id);
  }

  /** The incoming call card's Décrocher and Ctrl+Entrée: the conversation opens, then the call joins. */
  async answerCall(channelId: Snowflake): Promise<void> {
    this.selectGuild(null, channelId);
    // The shell closes the call view when the selection changes: open it after that.
    await tick();
    await this.joinCall(channelId);
  }

  /** Answering is joining (ADR-0062): this device holds the connection, the others stop ringing. */
  async joinCall(channelId: Snowflake): Promise<void> {
    // Ended meanwhile (nobody else was in it): there is nothing to join.
    if (!this.callsByChannelId.has(channelId)) {
      return;
    }
    this.callProblem = null;
    const joining = this.voice.join(channelId);
    this.voice.openCallView();
    await joining;
  }

  /**
   * Stops the ringing on all the user's devices. Silent at once here; a failed request (offline)
   * leaves the others to stop when ringing times out.
   */
  async declineCall(channelId: Snowflake): Promise<void> {
    const call = this.callsByChannelId.get(channelId);
    if (call) {
      this.silencedRingKeys.add(ringKeyOf(call));
    }
    try {
      await this.rest.declineCall(channelId);
    } catch (error) {
      console.warn("couldn't decline the call on the other devices", error);
    }
  }

  dismissCallProblem(): void {
    this.callProblem = null;
  }

  /** `CALL_CREATE` and `CALL_UPDATE`: the whole call as it is now, in a known conversation. */
  private applyCall(call: Call): void {
    const channelId = call.channel_id;
    if (!this.isConversation(channelId)) {
      return;
    }
    const previous = this.callsByChannelId.get(channelId);
    for (const left of previous?.participants ?? []) {
      if (!call.participants.some((participant) => participant.user_id === left.user_id)) {
        this.speakingUserIds.delete(left.user_id);
      }
    }
    this.callsByChannelId.set(channelId, call);
    this.timeRinging(call);
    this.noteCallPeerChanges(previous, call);
    if (this.voice.channelId === channelId) {
      this.voice.applyGains();
    }
  }

  /** `CALL_DELETE`, or the conversation gone. */
  private dropCall(channelId: Snowflake): void {
    if (this.callsBeingStarted.has(channelId)) {
      this.callsEndedWhileStarting.add(channelId);
    }
    const call = this.callsByChannelId.get(channelId);
    if (!call) {
      return;
    }
    this.callsByChannelId.delete(channelId);
    this.endedCallMessageIds.add(call.message_id);
    this.forgetRinging(ringKeyOf(call));
    for (const participant of call.participants) {
      this.speakingUserIds.delete(participant.user_id);
    }
  }

  /**
   * In the call this tab is connected to: others joining or leaving are announced, with the soft
   * cues of voice channels; the user's own entry gone while connected means the instance dropped
   * them, and the session offers again after a grace (as with a voice state).
   */
  private noteCallPeerChanges(previous: Call | undefined, call: Call): void {
    const userId = this.user?.id;
    if (!userId || this.voice.channelId !== call.channel_id || this.voice.phase === "idle") {
      return;
    }
    const wasIn = (id: Snowflake) => previous?.participants.some((participant) => participant.user_id === id) ?? false;
    const isIn = (id: Snowflake) => call.participants.some((participant) => participant.user_id === id);
    if (wasIn(userId) && !isIn(userId)) {
      this.voice.noteOwnStateDropped(call.channel_id);
    }
    if (this.voice.phase !== "connected") {
      return;
    }
    const joined = call.participants.map((participant) => participant.user_id).filter((id) => id !== userId && !wasIn(id));
    const left = (previous?.participants ?? []).map((participant) => participant.user_id).filter((id) => id !== userId && !isIn(id));
    const conversation = this.conversations.find((channel) => channel.id === call.channel_id);
    const nameOf = (id: Snowflake) => {
      const person = conversation?.recipients.find((recipient) => recipient.id === id);
      return person ? person.display_name.trim() || person.username : strings.voice.someone;
    };
    for (const id of joined) {
      this.voiceAnnouncement = strings.calls.peerJoined(nameOf(id));
      this.voice.onCue?.("peer-join");
    }
    for (const id of left) {
      this.voiceAnnouncement = strings.calls.peerLeft(nameOf(id));
      this.voice.onCue?.("peer-leave");
    }
  }

  // --- Soundboard (ADR-0032): `soundboard`, under the names components already use -----------

  get soundIndicators(): ReadonlyMap<Snowflake, SoundIndicator> {
    return this.soundboard.indicators;
  }

  get soundCooldownEndsAt(): number {
    return this.soundboard.cooldownEndsAt;
  }

  get onSound(): SoundboardSession["onSound"] {
    return this.soundboard.onSound;
  }

  set onSound(play: SoundboardSession["onSound"]) {
    this.soundboard.onSound = play;
  }

  startOwnJoinSound(): Snowflake | null {
    return this.soundboard.startOwnJoinSound();
  }

  soundboardBlock(now: number): SoundboardBlock | null {
    return this.soundboard.block(now);
  }

  playSound(soundId: Snowflake, now: number): boolean {
    return this.soundboard.playSound(soundId, now);
  }

  soundsOf(guildId: Snowflake): SoundboardSound[] {
    return this.soundboard.soundsOf(guildId);
  }

  createSound(guildId: Snowflake, name: string, emoji: string | null, wav: Blob): Promise<SoundboardSound> {
    return this.soundboard.createSound(guildId, name, emoji, wav);
  }

  updateSound(guildId: Snowflake, soundId: Snowflake, name: string, emoji: string | null): Promise<void> {
    return this.soundboard.updateSound(guildId, soundId, name, emoji);
  }

  deleteSound(guildId: Snowflake, soundId: Snowflake): Promise<void> {
    return this.soundboard.deleteSound(guildId, soundId);
  }

  setJoinSound(guildId: Snowflake, soundId: Snowflake | null): Promise<void> {
    return this.soundboard.setJoinSound(guildId, soundId);
  }

  private reportError(error: unknown, action: string): void {
    if (error instanceof ApiError && error.needsNewLogin) {
      // A request sent before a sign-out from here can answer after it: that is not the instance ending it.
      if (this.user !== null) this.endSession(true);
      return;
    }
    console.warn(`${action} failed`, error);
  }
}

/**
 * A copy of the same edit read before its events (a send's answer behind its `MESSAGE_CREATE`, a
 * history page) lacks the previews, reactions and poll those events brought: the cached ones stay.
 */
function withWhatOnlyEventsBrought(incoming: Message, cached: Message): Message {
  return {
    ...incoming,
    link_previews: incoming.link_previews?.length ? incoming.link_previews : cached.link_previews,
    reactions: incoming.reactions?.length ? incoming.reactions : cached.reactions,
    poll: incoming.poll ?? cached.poll,
    checklist: newestTracker(cached.checklist, incoming.checklist),
    progress_bar: newestTracker(cached.progress_bar, incoming.progress_bar),
    role_menu: newestTracker(cached.role_menu, incoming.role_menu),
  };
}

function sameIds(left: readonly Snowflake[], right: readonly Snowflake[]): boolean {
  return left.length === right.length && left.every((id, index) => id === right[index]);
}

function newestOf(left: Snowflake | null, right: Snowflake | null): Snowflake | null {
  if (!left || !right) {
    return left ?? right;
  }
  return compareSnowflakes(left, right) >= 0 ? left : right;
}

function sortByLastActivity(conversations: DirectMessageChannel[]): DirectMessageChannel[] {
  return [...conversations].sort((left, right) =>
    compareSnowflakes(right.last_message_id ?? right.id, left.last_message_id ?? left.id),
  );
}

// Pure rules of the channel settings (DESIGN.md §5.8, docs/design/web-channel-settings.md): which
// sections a member sees, the three-way Deny / Inherit / Allow state of each channel permission,
// overwrite drafts, and which targets the member may add, change or remove. The instance decides
// every action (ADR-0007); these rules only hide or lock what it would refuse (ADR-0014).

import {
  CHANNEL_SCOPED_PERMISSIONS,
  type Channel,
  computeChannelPermissions,
  DEFAULT_VOICE_BITRATE,
  type Guild,
  MAXIMUM_VOICE_USER_LIMIT,
  MINIMUM_VOICE_USER_LIMIT,
  type Member,
  Permission,
  type PermissionBits,
  type PermissionOverwrite,
  type Role,
  type Snowflake,
} from "../lib/protocol";
import { holdsInChannel } from "./channel-access";
import { PERMISSION_GROUPS, type RoleManager, matchesMemberSearch } from "./server-settings";

export { type ChannelSettingsSection, canManageChannel, visibleChannelSections } from "./channel-access";

/** The name as the instance stores it: as typed, trimmed (`normalize_channel_name`). */
export function channelNameAsSaved(name: string): string {
  return name.trim();
}

/** Overview fields typed by the member; `null` for a field left as stored. */
export interface ChannelOverviewDrafts {
  name: string | null;
  topic: string | null;
  /** A voice channel's limit as chosen; absent or null when left as stored. */
  userLimit?: VoiceUserLimitChoice | null;
  /** A voice channel's bitrate as chosen, in bits per second; absent or null when left as stored. */
  bitrate?: number | null;
}

/** What the user limit select offers: "unlimited", or 1 to 25 people. */
export type VoiceUserLimitChoice = number | "unlimited";

export const VOICE_USER_LIMIT_CHOICES: readonly VoiceUserLimitChoice[] = [
  "unlimited",
  ...Array.from(
    { length: MAXIMUM_VOICE_USER_LIMIT - MINIMUM_VOICE_USER_LIMIT + 1 },
    (_, index) => MINIMUM_VOICE_USER_LIMIT + index,
  ),
];

/** The choice showing a channel's stored limit. */
export function userLimitChoiceOf(channel: Pick<Channel, "user_limit">): VoiceUserLimitChoice {
  return channel.user_limit ?? "unlimited";
}

/** The bitrates offered (bits per second); 64 kbit/s, the default, is the recommended one. */
const VOICE_BITRATE_PRESETS: readonly number[] = [32_000, 48_000, DEFAULT_VOICE_BITRATE, 96_000, 128_000];

/** A channel's bitrate; absent or null means the default. */
export function bitrateOf(channel: Pick<Channel, "bitrate">): number {
  return channel.bitrate ?? DEFAULT_VOICE_BITRATE;
}

/** The presets, plus the stored bitrate when it is none of them (set elsewhere), so it still shows chosen. */
export function voiceBitrateChoicesFor(stored: number): readonly number[] {
  return VOICE_BITRATE_PRESETS.includes(stored)
    ? VOICE_BITRATE_PRESETS
    : [...VOICE_BITRATE_PRESETS, stored].sort((left, right) => left - right);
}

/**
 * The fields to send: only those typed and different from the stored channel, as the instance
 * would store them. A field someone else changed meanwhile is never sent back with its old value.
 */
export function channelOverviewChanges(
  stored: Pick<Channel, "name" | "topic" | "user_limit" | "bitrate">,
  drafts: ChannelOverviewDrafts,
): { name?: string; topic?: string; user_limit?: number | null; bitrate?: number } {
  const name = drafts.name === null ? null : channelNameAsSaved(drafts.name);
  const topic = drafts.topic === null ? null : drafts.topic.trim();
  const userLimit = drafts.userLimit ?? null;
  const bitrate = drafts.bitrate ?? null;
  return {
    ...(name !== null && name !== stored.name ? { name } : {}),
    ...(topic !== null && topic !== stored.topic ? { topic } : {}),
    ...(userLimit !== null && userLimit !== userLimitChoiceOf(stored)
      ? { user_limit: userLimit === "unlimited" ? null : userLimit }
      : {}),
    ...(bitrate !== null && bitrate !== bitrateOf(stored) ? { bitrate } : {}),
  };
}

// --- Overwrites -----------------------------------------------------------------------------------

export type OverwriteState = "deny" | "inherit" | "allow";
/** Discord's order, so Allow sits where its users look for it. */
export const OVERWRITE_STATES: readonly OverwriteState[] = ["deny", "inherit", "allow"];

export interface OverwriteBits {
  allow: PermissionBits;
  deny: PermissionBits;
}

const NO_OVERWRITE: OverwriteBits = { allow: "0", deny: "0" };

export function overwriteStateOf(bits: OverwriteBits, permission: bigint): OverwriteState {
  if ((BigInt(bits.allow) & permission) !== 0n) {
    return "allow";
  }
  return (BigInt(bits.deny) & permission) !== 0n ? "deny" : "inherit";
}

/** A bit is never allowed and denied at once (the instance refuses it). */
export function withOverwriteState(bits: OverwriteBits, permission: bigint, state: OverwriteState): OverwriteBits {
  const allow = BigInt(bits.allow) & ~permission;
  const deny = BigInt(bits.deny) & ~permission;
  return {
    allow: String(state === "allow" ? allow | permission : allow),
    deny: String(state === "deny" ? deny | permission : deny),
  };
}

/** How many permissions the overwrite sets to Deny or Allow ("3 overrides" in the list). */
export function overriddenCountOf(bits: OverwriteBits): number {
  let remaining = BigInt(bits.allow) | BigInt(bits.deny);
  let overridden = 0;
  while (remaining !== 0n) {
    overridden += Number(remaining & 1n);
    remaining >>= 1n;
  }
  return overridden;
}

const EVERY_PERMISSION = Object.values(Permission).reduce((every, bit) => every | bit, 0n);

/**
 * What Inherit leaves the target with in `channel` (`inherited_permissions_of`), as the instance
 * decides it (ADR-0007): `@everyone`'s permissions, with a role's own or a member's roles (the owner
 * and administrators hold every permission), then the channel's other overwrites: `@everyone`'s, the
 * roles', never the target's own, which is what Inherit leaves out. Null for a member who is not loaded.
 */
export function inheritedPermissionsOf(
  guild: Guild,
  channel: Channel,
  target: OverwriteTarget,
  members: readonly Member[] | undefined,
): bigint | null {
  let roleIds: readonly Snowflake[] = [target.id];
  if (target.kind === "member") {
    const member = members?.find((candidate) => candidate.user.id === target.id);
    if (!member) {
      return null;
    }
    if (member.user.id === guild.owner_id) {
      return EVERY_PERMISSION;
    }
    roleIds = member.role_ids;
  }
  const granted = guild.roles
    .filter((role) => role.id === guild.id || roleIds.includes(role.id))
    .reduce((union, role) => union | BigInt(role.permissions), 0n);
  if ((granted & Permission.ADMINISTRATOR) !== 0n) {
    return EVERY_PERMISSION;
  }
  const others = channel.permission_overwrites.filter(
    (overwrite) => !(overwrite.kind === target.kind && overwrite.id === target.id),
  );
  const channelRoleIds = roleIds.filter((roleId) => roleId !== guild.id);
  return BigInt(computeChannelPermissions(String(granted), guild.id, target.id, channelRoleIds, others));
}

/** The channel-scoped permissions of the role editor's groups, in the same order. */
export const CHANNEL_PERMISSION_GROUPS = PERMISSION_GROUPS.map((group) => ({
  ...group,
  permissions: group.permissions.filter((permission) => (permission.bit & CHANNEL_SCOPED_PERMISSIONS) !== 0n),
})).filter((group) => group.permissions.length > 0);

/** As on Discord, a channel's editor leaves out the other kind's permissions: no "Speak" in a text channel. */
export function channelPermissionGroupsFor(kind: Channel["kind"]): typeof CHANNEL_PERMISSION_GROUPS {
  const otherKindGroup = kind === "voice" ? "textChannels" : "voiceChannels";
  return CHANNEL_PERMISSION_GROUPS.filter((group) => group.group !== otherKindGroup);
}

export interface OverwriteTarget {
  kind: PermissionOverwrite["kind"];
  id: Snowflake;
}

/**
 * The list on the leading side: roles with an overwrite, highest first, then `@everyone`, which is
 * always there (as on Discord), then members with an overwrite in the order they were added.
 */
export function overwriteTargets(guild: Guild, channel: Channel): OverwriteTarget[] {
  const roleIds = new Set(
    channel.permission_overwrites.filter((overwrite) => overwrite.kind === "role").map((overwrite) => overwrite.id),
  );
  const roles = guild.roles
    .filter((role) => role.id !== guild.id && roleIds.has(role.id))
    .sort((left, right) => right.position - left.position)
    .map((role): OverwriteTarget => ({ kind: "role", id: role.id }));
  const members = channel.permission_overwrites
    .filter((overwrite) => overwrite.kind === "member")
    .map((overwrite): OverwriteTarget => ({ kind: "member", id: overwrite.id }));
  return [...roles, { kind: "role", id: guild.id }, ...members];
}

/** No overwrite reads as all Inherit. */
export function storedOverwriteOf(channel: Channel, targetId: Snowflake): OverwriteBits {
  const overwrite = channel.permission_overwrites.find((candidate) => candidate.id === targetId);
  return overwrite ? { allow: overwrite.allow, deny: overwrite.deny } : NO_OVERWRITE;
}

/** What the user changed for one target, on top of its overwrite as it was when they started. */
export interface OverwriteEdit {
  target: OverwriteTarget;
  base: OverwriteBits;
  draft: OverwriteBits;
}

/**
 * The same changes on top of `stored`, or null once they no longer differ from it. As role drafts
 * do (`rebaseRoleEdit`), only the bits the user changed take the wanted value, so a change made
 * meanwhile by someone else is kept, and our own save echoed by the gateway ends the edit.
 */
export function rebaseOverwriteEdit(edit: OverwriteEdit, stored: OverwriteBits): OverwriteEdit | null {
  const changed =
    (BigInt(edit.draft.allow) ^ BigInt(edit.base.allow)) | (BigInt(edit.draft.deny) ^ BigInt(edit.base.deny));
  const take = (wanted: PermissionBits, current: PermissionBits) =>
    String((BigInt(current) & ~changed) | (BigInt(wanted) & changed));
  const draft = { allow: take(edit.draft.allow, stored.allow), deny: take(edit.draft.deny, stored.deny) };
  const isSameAsStored = BigInt(draft.allow) === BigInt(stored.allow) && BigInt(draft.deny) === BigInt(stored.deny);
  return isSameAsStored ? null : { target: edit.target, base: stored, draft };
}

/** `@everyone`, or a role below the manager's highest (the owner targets any): `can_target_role_in_overwrites`. */
export function canTargetRole(manager: RoleManager, role: Role, guildId: Snowflake): boolean {
  return manager.isOwner || role.id === guildId || role.position < manager.highestRolePosition;
}

/** Nobody allows, denies or resets a permission they do not hold in this channel. */
export function canChangeChannelPermission(channelPermissions: PermissionBits | null, permission: bigint): boolean {
  return holdsInChannel(channelPermissions, permission);
}

/** Whether the target's overwrite can be changed at all: a role must be one the manager may target. */
export function canEditTarget(guild: Guild, manager: RoleManager, target: OverwriteTarget): boolean {
  if (target.kind === "member") {
    return true;
  }
  const role = guild.roles.find((candidate) => candidate.id === target.id);
  return role !== undefined && canTargetRole(manager, role, guild.id);
}

/** `@everyone` stays; removing needs every permission the overwrite allows or denies. */
export function canRemoveOverwrite(
  guild: Guild,
  manager: RoleManager,
  channelPermissions: PermissionBits | null,
  channel: Channel,
  target: OverwriteTarget,
): boolean {
  const stored = channel.permission_overwrites.find((overwrite) => overwrite.id === target.id);
  return (
    stored !== undefined &&
    target.id !== guild.id &&
    canEditTarget(guild, manager, target) &&
    canChangeChannelPermission(channelPermissions, BigInt(stored.allow) | BigInt(stored.deny))
  );
}

/** Roles that can be added: not in the list yet, below the manager's highest, highest first. */
export function addableRoles(guild: Guild, channel: Channel, manager: RoleManager, query: string): Role[] {
  const needle = query.trim().toLocaleLowerCase();
  return guild.roles
    .filter(
      (role) =>
        role.id !== guild.id &&
        !channel.permission_overwrites.some((overwrite) => overwrite.id === role.id) &&
        canTargetRole(manager, role, guild.id) &&
        role.name.toLocaleLowerCase().includes(needle),
    )
    .sort((left, right) => right.position - left.position);
}

/** Members that can be added: anyone without an overwrite here, whatever their rank (as on Discord). */
export function addableMembers(channel: Channel, members: readonly Member[], query: string): Member[] {
  return members.filter(
    (member) =>
      !channel.permission_overwrites.some((overwrite) => overwrite.id === member.user.id) &&
      matchesMemberSearch(member, query),
  );
}

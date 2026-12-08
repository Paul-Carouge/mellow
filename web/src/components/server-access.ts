// Which server settings a member sees and how a role colour is written, apart from the settings
// themselves: the channel list, the composer and messages need these at first paint, the settings
// page loads only when opened. The instance decides every action (ADR-0007).

import { type Guild, Permission, type Snowflake } from "../lib/protocol";

export type ServerSettingsSection =
  | "overview"
  | "roles"
  | "emoji"
  | "soundboard"
  | "invites"
  | "members"
  | "bans"
  | "moderation-log";

/** Discord's order: the server's own settings, then moderation. */
const SECTION_PERMISSIONS: readonly [ServerSettingsSection, bigint][] = [
  ["overview", Permission.MANAGE_GUILD],
  ["roles", Permission.MANAGE_ROLES],
  ["emoji", Permission.MANAGE_EXPRESSIONS],
  ["soundboard", Permission.MANAGE_EXPRESSIONS],
  ["invites", Permission.MANAGE_GUILD],
  ["members", Permission.KICK_MEMBERS | Permission.BAN_MEMBERS | Permission.MANAGE_ROLES],
  ["bans", Permission.BAN_MEMBERS],
  ["moderation-log", Permission.VIEW_AUDIT_LOG],
];

/** Holds any of `permissions` (the owner and administrators hold them all). */
export function holds(guild: Guild, permissions: bigint): boolean {
  const held = BigInt(guild.my_permissions);
  return (held & Permission.ADMINISTRATOR) !== 0n || (held & permissions) !== 0n;
}

export function visibleSections(guild: Guild): ServerSettingsSection[] {
  return SECTION_PERMISSIONS.filter(([, permissions]) => holds(guild, permissions)).map(([section]) => section);
}

export function isOwner(guild: Guild, userId: Snowflake | undefined): boolean {
  return userId !== undefined && guild.owner_id === userId;
}

/** The owner always can: "Delete server" is theirs alone. */
export function canOpenServerSettings(guild: Guild, userId: Snowflake | undefined): boolean {
  return isOwner(guild, userId) || visibleSections(guild).length > 0;
}

/** The wire value of "no colour", as on Discord. */
export const NO_ROLE_COLOR = 0;

/** `#RRGGBB` of a role colour (`0xRRGGBB`), as picked: swatches and dots, never names. */
export function roleColorHex(color: number): string {
  return `#${color.toString(16).padStart(6, "0").toUpperCase()}`;
}

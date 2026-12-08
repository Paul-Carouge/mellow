// Who sees a channel's settings and may manage it, apart from the settings themselves: the channel
// list and the chat header need these at first paint, the settings page loads only when opened.

import { type Channel, Permission, type PermissionBits } from "../lib/protocol";

export type ChannelSettingsSection = "overview" | "permissions";

/** Holds every bit of `permission`; administrators hold them all. */
export function holdsInChannel(channelPermissions: PermissionBits | null, permission: bigint): boolean {
  if (channelPermissions === null) {
    return false;
  }
  const held = BigInt(channelPermissions);
  return (held & Permission.ADMINISTRATOR) !== 0n || (held & permission) === permission;
}

/**
 * Overview with `MANAGE_CHANNELS`, Permissions with `MANAGE_ROLES`, both as held in this channel
 * (its overwrites included), as the instance checks them. Categories have no settings page yet.
 */
export function visibleChannelSections(
  channel: Pick<Channel, "kind">,
  channelPermissions: PermissionBits | null,
): ChannelSettingsSection[] {
  if (channel.kind === "category") {
    return [];
  }
  return [
    ...(holdsInChannel(channelPermissions, Permission.MANAGE_CHANNELS) ? (["overview"] as const) : []),
    ...(holdsInChannel(channelPermissions, Permission.MANAGE_ROLES) ? (["permissions"] as const) : []),
  ];
}

/** Rename, delete, or move to another category: `MANAGE_CHANNELS` held in the channel itself. */
export function canManageChannel(channelPermissions: PermissionBits | null): boolean {
  return holdsInChannel(channelPermissions, Permission.MANAGE_CHANNELS);
}

import { prefersDarkColorScheme } from "../lib/color-scheme.svelte";
import type { Guild, Member, Snowflake } from "../lib/protocol";
import { highestColouredRole, readableRoleColor } from "./role-colors";
import { colorTokenValue } from "./tokens";

/**
 * Each member's name colour on the given surface, by user id; members without a coloured role
 * are absent and keep the surface's text colour. Recomputed when the theme changes. Pass the
 * least contrasting background the name sits on (a row's hover, not the sheet), so the name keeps
 * 4.5:1 on every background of its row (DESIGN.md §2.3).
 */
export function nameColorsByUserId(
  guild: Guild | null,
  members: readonly Member[] | undefined,
  surfaceToken: string,
): Map<Snowflake, string> {
  void prefersDarkColorScheme.current;
  const colors = new Map<Snowflake, string>();
  if (!guild || !members) {
    return colors;
  }
  const surface = colorTokenValue(surfaceToken);
  // Worked out once per role: every member whose highest coloured role it is shares it.
  const byRoleId = new Map<Snowflake, string>();
  for (const member of members) {
    const role = highestColouredRole(guild, member.role_ids);
    if (role) {
      let color = byRoleId.get(role.id);
      if (color === undefined) {
        color = readableRoleColor(role.color, surface);
        byRoleId.set(role.id, color);
      }
      colors.set(member.user.id, color);
    }
  }
  return colors;
}

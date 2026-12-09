import { describe, expect, it } from "vitest";

import { type AuditLogEntry, type Guild, type Member, Permission, type Role } from "../lib/protocol";
import { displayEmoji } from "../lib/reactions";
import {
  auditChangeLines,
  auditEntrySentence,
  canGrantWithoutModeration,
  canManageRole,
  canMoveAnyRole,
  canOpenServerSettings,
  focusAfterRemoval,
  isRoleEditPending,
  matchesMemberSearch,
  mustStayOnPage,
  outranksMember,
  rebaseRoleEdit,
  roleIdsAfterDrop,
  roleIdsAfterMove,
  roleManagerOf,
  roleUpdateBody,
  rolesGrantableWithoutModeration,
  rolesHighestFirst,
  visibleSections,
} from "./server-settings";

const GUILD = "100";
const OWNER = "1";
const ME = "2";
const OTHER = "3";

function role(id: string, position: number, permissions: bigint = 0n): Role {
  return { id, name: `role ${id}`, color: 0, position, permissions: String(permissions), is_displayed_separately: false };
}

const EVERYONE = role(GUILD, 0, Permission.VIEW_CHANNEL | Permission.SEND_MESSAGES);
const HELPER = role("201", 1);
const MODERATOR = role("202", 2, Permission.MANAGE_ROLES | Permission.KICK_MEMBERS);
const ADMIN = role("203", 3, Permission.ADMINISTRATOR);

function guild(myPermissions: bigint, myRoleIds: string[] = []): Guild {
  return {
    id: GUILD,
    name: "Club",
    owner_id: OWNER,
    my_permissions: String(myPermissions),
    my_role_ids: myRoleIds,
    roles: [EVERYONE, HELPER, MODERATOR, ADMIN],
    channels: [
      { id: "300", guild_id: GUILD, kind: "text", name: "general", topic: "", parent_id: null, position: 0, permission_overwrites: [] },
    ],
  };
}

function member(id: string, displayName: string, roleIds: string[] = []): Member {
  return { user: { id, username: displayName.toLowerCase(), display_name: displayName }, role_ids: roleIds, joined_at_unix_milliseconds: 0 };
}

describe("sections", () => {
  it("shows each section only with its permission, in Discord's order", () => {
    expect(visibleSections(guild(Permission.VIEW_CHANNEL))).toEqual([]);
    expect(visibleSections(guild(Permission.KICK_MEMBERS))).toEqual(["members"]);
    expect(visibleSections(guild(Permission.MANAGE_EXPRESSIONS))).toEqual(["emoji", "soundboard"]);
    expect(visibleSections(guild(Permission.MANAGE_GUILD | Permission.BAN_MEMBERS))).toEqual([
      "overview",
      "invites",
      "members",
      "bans",
    ]);
    expect(visibleSections(guild(Permission.ADMINISTRATOR))).toEqual([
      "overview",
      "roles",
      "emoji",
      "soundboard",
      "invites",
      "members",
      "bans",
      "moderation-log",
    ]);
  });

  it("opens for the owner even without a section, so they can delete the server", () => {
    expect(canOpenServerSettings(guild(0n), OWNER)).toBe(true);
    expect(canOpenServerSettings(guild(0n), ME)).toBe(false);
    expect(canOpenServerSettings(guild(Permission.VIEW_AUDIT_LOG), ME)).toBe(true);
  });
});

describe("unsaved changes", () => {
  it("keep the reader only on the page that holds them", () => {
    expect(mustStayOnPage("roles", "roles")).toBe(true);
    // Roles went away with MANAGE_ROLES: the page shown now holds nothing.
    expect(mustStayOnPage("roles", "members")).toBe(false);
    expect(mustStayOnPage(null, "overview")).toBe(false);
    expect(mustStayOnPage(null, null)).toBe(false);
  });
});

describe("focus after removing a row", () => {
  it("moves to the next row, else the previous one, else nowhere", () => {
    expect(focusAfterRemoval(["a", "b", "c"], "b")).toBe("c");
    expect(focusAfterRemoval(["a", "b", "c"], "c")).toBe("b");
    expect(focusAfterRemoval(["a"], "a")).toBeNull();
    expect(focusAfterRemoval(["a"], "z")).toBeNull();
  });
});

describe("roles", () => {
  const moderatorGuild = guild(Permission.MANAGE_ROLES | Permission.KICK_MEMBERS, [MODERATOR.id]);
  const moderator = roleManagerOf(moderatorGuild, ME);

  it("lists roles highest first with @everyone last", () => {
    expect(rolesHighestFirst(moderatorGuild).map((candidate) => candidate.id)).toEqual(["203", "202", "201", GUILD]);
  });

  it("lets managers edit only @everyone and roles below their highest whose permissions they hold", () => {
    expect(canManageRole(moderator, EVERYONE, GUILD)).toBe(false);
    expect(canManageRole(moderator, HELPER, GUILD)).toBe(true);
    expect(canManageRole(moderator, MODERATOR, GUILD)).toBe(false);
    expect(canManageRole(moderator, ADMIN, GUILD)).toBe(false);
    const owner = roleManagerOf(guild(Permission.ADMINISTRATOR | Permission.MANAGE_ROLES), OWNER);
    expect(canManageRole(owner, ADMIN, GUILD)).toBe(true);
    const withEveryonesPermissions = roleManagerOf(
      guild(Permission.MANAGE_ROLES | Permission.VIEW_CHANNEL | Permission.SEND_MESSAGES, [MODERATOR.id]),
      ME,
    );
    expect(canManageRole(withEveryonesPermissions, EVERYONE, GUILD)).toBe(true);
  });

  it("moves a role by swapping it with its neighbour, only when both are manageable", () => {
    const owner = roleManagerOf(guild(BigInt.asUintN(64, -1n)), OWNER);
    expect(roleIdsAfterMove(guild(0n), owner, HELPER.id, "up")).toEqual(["202", "201", "203"]);
    expect(roleIdsAfterMove(guild(0n), owner, ADMIN.id, "up")).toBeNull();
    expect(roleIdsAfterMove(guild(0n), owner, HELPER.id, "down")).toBeNull();
    expect(roleIdsAfterMove(moderatorGuild, moderator, HELPER.id, "up")).toBeNull();
  });

  it("drops a role in another's place, only when every role it passes is manageable", () => {
    const owner = roleManagerOf(guild(BigInt.asUintN(64, -1n)), OWNER);
    expect(roleIdsAfterDrop(guild(0n), owner, HELPER.id, ADMIN.id)).toEqual(["202", "203", "201"]);
    expect(roleIdsAfterDrop(guild(0n), owner, ADMIN.id, HELPER.id)).toEqual(["203", "201", "202"]);
    expect(roleIdsAfterDrop(guild(0n), owner, HELPER.id, HELPER.id)).toBeNull();
    expect(roleIdsAfterDrop(guild(0n), owner, HELPER.id, GUILD)).toBeNull();
    expect(roleIdsAfterDrop(moderatorGuild, moderator, HELPER.id, ADMIN.id)).toBeNull();
  });

  it("offers the move hint only when two neighbouring roles may swap", () => {
    const owner = roleManagerOf(guild(BigInt.asUintN(64, -1n)), OWNER);
    expect(canMoveAnyRole(guild(0n), owner)).toBe(true);
    expect(canMoveAnyRole(moderatorGuild, moderator)).toBe(false);
    const onlyOneNamedRole = { ...guild(0n), roles: guild(0n).roles.filter((candidate) => candidate.id === GUILD || candidate.id === HELPER.id) };
    expect(canMoveAnyRole(onlyOneNamedRole, owner)).toBe(false);
  });

  it("keeps a draft's own changes on top of a role changed meanwhile", () => {
    const stored = role("201", 1, Permission.SEND_MESSAGES | Permission.ATTACH_FILES);
    const edit = {
      roleId: stored.id,
      base: { name: stored.name, color: 0, permissions: stored.permissions, isDisplayedSeparately: false, isMentionable: false },
      draft: {
        name: "Helpers",
        color: 0,
        permissions: String(Permission.SEND_MESSAGES | Permission.ATTACH_FILES | Permission.KICK_MEMBERS),
        isDisplayedSeparately: true,
        isMentionable: true,
      },
    };
    // Someone else removed ATTACH_FILES and set a colour.
    const changed = { ...stored, color: 0x3498db, permissions: String(Permission.SEND_MESSAGES) };
    expect(rebaseRoleEdit(edit, changed)?.draft).toEqual({
      name: "Helpers",
      color: 0x3498db,
      permissions: String(Permission.SEND_MESSAGES | Permission.KICK_MEMBERS),
      isDisplayedSeparately: true,
      isMentionable: true,
    });
    const saved = {
      ...stored,
      name: "Helpers",
      permissions: edit.draft.permissions,
      is_displayed_separately: true,
      is_mentionable: true,
    };
    expect(rebaseRoleEdit(edit, saved)).toBeNull();
    expect(rebaseRoleEdit({ ...edit, draft: { ...edit.base, name: `${stored.name} ` } }, stored)).toBeNull();
  });

  it("drops an edit once the stored role holds it, so a later undo cannot revive it", () => {
    const stored = role("201", 1);
    const edit = {
      roleId: stored.id,
      base: { name: stored.name, color: 0, permissions: "0", isDisplayedSeparately: false, isMentionable: false },
      draft: { name: "Helpers", color: 0, permissions: "0", isDisplayedSeparately: false, isMentionable: false },
    };
    expect(isRoleEditPending(edit, stored)).toBe(true);
    // Our save, echoed by the gateway: nothing left to save, the page drops the edit.
    expect(isRoleEditPending(edit, { ...stored, name: "Helpers" })).toBe(false);
    // Kept, the same edit would come back once someone renames the role back.
    expect(rebaseRoleEdit(edit, stored)).not.toBeNull();
    expect(isRoleEditPending(edit, null)).toBe(false);
    expect(isRoleEditPending(edit, role("202", 2))).toBe(false);
  });

  it("sends only the changed fields, and only permissions for @everyone", () => {
    const stored = role("201", 1);
    const unchanged = { name: stored.name, color: 0, permissions: "0", isDisplayedSeparately: false, isMentionable: false };
    expect(roleUpdateBody(stored, { ...unchanged, name: " Helpers " }, false)).toEqual({ name: "Helpers" });
    expect(roleUpdateBody(stored, { ...unchanged, name: "  " }, false)).toBeNull();
    expect(roleUpdateBody(stored, { ...unchanged, isDisplayedSeparately: true }, false)).toEqual({
      is_displayed_separately: true,
    });
    expect(roleUpdateBody(stored, { ...unchanged, isMentionable: true }, false)).toEqual({ is_mentionable: true });
    // Absent from an older server: off, so leaving it off sends nothing.
    expect(roleUpdateBody({ ...stored, is_mentionable: true }, { ...unchanged, isMentionable: false }, false)).toEqual({
      is_mentionable: false,
    });
    expect(
      roleUpdateBody(EVERYONE, { name: "x", color: 5, permissions: "4", isDisplayedSeparately: true, isMentionable: true }, true),
    ).toEqual({ permissions: "4" });
  });
});

describe("roles given without moderation (ADR-0069)", () => {
  const COLOURS = role("204", 1, Permission.SEND_MESSAGES);
  // Staff by their bits, above everything else so they set no ceiling of their own here.
  const PINGER = role("205", 5, Permission.MENTION_EVERYONE);
  const KEEPER = role("206", 6, Permission.MANAGE_EXPRESSIONS);
  // Nothing of its own, but at the moderator's rank: taking it would rank its holder with them.
  const RANKED = role("207", 2);
  const withRoles = (base: Guild): Guild => ({ ...base, roles: [...base.roles, COLOURS, PINGER, KEEPER, RANKED] });

  it("offers named roles under the manager's rank and every staff role, without a moderation power, the owner included", () => {
    const managing = withRoles(
      guild(Permission.MANAGE_ROLES | Permission.SEND_MESSAGES | Permission.MENTION_EVERYONE | Permission.MANAGE_EXPRESSIONS, [MODERATOR.id]),
    );
    const manager = roleManagerOf(managing, ME);
    expect(canGrantWithoutModeration(manager, COLOURS, managing)).toBe(true);
    expect(canGrantWithoutModeration(manager, HELPER, managing)).toBe(true);
    // Never @everyone, a moderation power, or a role at the manager's own rank.
    expect(canGrantWithoutModeration(manager, EVERYONE, managing)).toBe(false);
    expect(canGrantWithoutModeration(manager, PINGER, managing)).toBe(false);
    expect(canGrantWithoutModeration(manager, KEEPER, managing)).toBe(false);
    expect(canGrantWithoutModeration(manager, RANKED, managing)).toBe(false);
    expect(rolesGrantableWithoutModeration(managing, manager).map((candidate) => candidate.id)).toEqual([HELPER.id, COLOURS.id]);

    const owned = withRoles(guild(~0n & ((1n << 64n) - 1n)));
    const owner = roleManagerOf(owned, OWNER);
    expect(rolesGrantableWithoutModeration(owned, owner).map((candidate) => candidate.id)).toEqual([HELPER.id, COLOURS.id]);
    expect(canGrantWithoutModeration(owner, RANKED, owned)).toBe(false);
    expect(canGrantWithoutModeration(owner, MODERATOR, owned)).toBe(false);
    expect(canGrantWithoutModeration(owner, ADMIN, owned)).toBe(false);
  });

  it("never offers a colour above a staff role, a role whose overwrite moderates a channel, or a bit outside the allowlist", () => {
    const owned = withRoles(guild(~0n & ((1n << 64n) - 1n)));
    const owner = roleManagerOf(owned, OWNER);
    const aboveStaff = role("208", 9);
    expect(canGrantWithoutModeration(owner, aboveStaff, { ...owned, roles: [...owned.roles, aboveStaff] })).toBe(false);
    const [general] = owned.channels;
    if (!general) {
      throw new Error("the fixture has #general");
    }
    const moderatesGeneral: Guild = {
      ...owned,
      channels: [
        {
          ...general,
          permission_overwrites: [{ id: HELPER.id, kind: "role", allow: String(Permission.MANAGE_MESSAGES), deny: "0" }],
        },
      ],
    };
    expect(canGrantWithoutModeration(owner, HELPER, moderatesGeneral)).toBe(false);
    const opensGeneral: Guild = {
      ...owned,
      channels: [{ ...general, permission_overwrites: [{ id: HELPER.id, kind: "role", allow: String(Permission.VIEW_CHANNEL), deny: "0" }] }],
    };
    expect(canGrantWithoutModeration(owner, HELPER, opensGeneral)).toBe(true);
    expect(canGrantWithoutModeration(owner, role("209", 1, 1n << 40n), owned)).toBe(false);
    // When everyone may kick, every rank is a power: nothing is self-service any more.
    const everyoneKicks: Guild = {
      ...owned,
      roles: owned.roles.map((candidate) =>
        candidate.id === GUILD ? { ...candidate, permissions: String(Permission.KICK_MEMBERS) } : candidate,
      ),
    };
    expect(canGrantWithoutModeration(owner, COLOURS, everyoneKicks)).toBe(false);
    // Mass mentions compare no rank: @everyone holding them leaves self-service alone.
    const everyoneMentions: Guild = {
      ...owned,
      roles: owned.roles.map((candidate) =>
        candidate.id === GUILD ? { ...candidate, permissions: String(Permission.MENTION_EVERYONE) } : candidate,
      ),
    };
    expect(canGrantWithoutModeration(owner, COLOURS, everyoneMentions)).toBe(true);
  });

  it("offers nothing without Manage roles, or a role with a permission the manager lacks", () => {
    const plain = withRoles(guild(Permission.SEND_MESSAGES, [MODERATOR.id]));
    expect(rolesGrantableWithoutModeration(plain, roleManagerOf(plain, ME))).toEqual([]);
    const withoutSending = withRoles(guild(Permission.MANAGE_ROLES, [MODERATOR.id]));
    expect(canGrantWithoutModeration(roleManagerOf(withoutSending, ME), COLOURS, withoutSending)).toBe(false);
  });
});

describe("members", () => {
  const moderatorGuild = guild(Permission.KICK_MEMBERS, [MODERATOR.id]);
  const moderator = roleManagerOf(moderatorGuild, ME);

  it("acts only on members ranked strictly below, never the owner or oneself", () => {
    expect(outranksMember(moderatorGuild, moderator, member(OTHER, "Ana", [HELPER.id]), ME)).toBe(true);
    expect(outranksMember(moderatorGuild, moderator, member(OTHER, "Ana", [MODERATOR.id]), ME)).toBe(false);
    expect(outranksMember(moderatorGuild, moderator, member(OWNER, "Owner"), ME)).toBe(false);
    expect(outranksMember(moderatorGuild, moderator, member(ME, "Me"), ME)).toBe(false);
  });

  it("searches display names and usernames without case or accents", () => {
    const zoe = member(OTHER, "Zoé");
    expect(matchesMemberSearch(zoe, "zoe")).toBe(true);
    expect(matchesMemberSearch(zoe, " ZO ")).toBe(true);
    expect(matchesMemberSearch(zoe, "ana")).toBe(false);
    expect(matchesMemberSearch(zoe, "")).toBe(true);
  });
});

describe("moderation log", () => {
  const context = { guild: guild(Permission.ADMINISTRATOR), people: [member(OWNER, "Ana").user, member(OTHER, "Paul").user] };

  function entry(overrides: Partial<AuditLogEntry>): AuditLogEntry {
    return {
      id: "1",
      actor_id: OWNER,
      action: "member_kick",
      target_id: null,
      context_id: null,
      reason: "",
      changes: [],
      ...overrides,
    };
  }

  it("names people, roles and channels, and what is gone", () => {
    expect(auditEntrySentence(entry({ target_id: OTHER }), context)).toBe("Ana kicked Paul");
    expect(auditEntrySentence(entry({ target_id: "999" }), context)).toBe("Ana kicked a former member");
    expect(auditEntrySentence(entry({ actor_id: null, target_id: OTHER }), context)).toBe("A deleted account kicked Paul");
    expect(
      auditEntrySentence(entry({ action: "member_role_add", target_id: OTHER, context_id: HELPER.id }), context),
    ).toBe("Ana gave role 201 to Paul");
    expect(auditEntrySentence(entry({ action: "overwrite_set", target_id: GUILD, context_id: "300" }), context)).toBe(
      "Ana changed what role 100 can do in #general",
    );
    expect(auditEntrySentence(entry({ action: "message_pin", target_id: "500", context_id: "300" }), context)).toBe(
      "Ana pinned a message in #general",
    );
    expect(auditEntrySentence(entry({ action: "role_update", target_id: "404" }), context)).toBe(
      "Ana edited the role a deleted role",
    );
  });

  it("names role menus and the roles given on joining (ADR-0069)", () => {
    expect(auditEntrySentence(entry({ action: "role_menu_create", target_id: "500", context_id: "300" }), context)).toBe(
      "Ana sent a role menu in #general",
    );
    expect(auditEntrySentence(entry({ action: "role_menu_update", target_id: "500", context_id: "300" }), context)).toBe(
      "Ana edited a role menu in #general",
    );
    expect(auditEntrySentence(entry({ action: "join_roles_update" }), context)).toBe(
      "Ana changed the roles given to new members",
    );
  });

  it("lists the roles a role menu or the join roles gained and lost", () => {
    const changed = entry({
      action: "join_roles_update",
      changes: [{ key: "roles", old_value: `${HELPER.id},404`, new_value: `${HELPER.id},${MODERATOR.id}` }],
    });
    const emptied = entry({ action: "join_roles_update", changes: [{ key: "roles", old_value: HELPER.id, new_value: "" }] });
    expect(auditChangeLines(changed, context)).toEqual([`Roles added: ${MODERATOR.name}`, "Roles removed: a deleted role"]);
    expect(auditChangeLines(emptied, context)).toEqual([`Roles removed: ${HELPER.name}`]);
  });

  it("says whether a role's members are displayed separately", () => {
    const shown = entry({
      action: "role_update",
      target_id: "404",
      changes: [{ key: "displayed_separately", old_value: "false", new_value: "true" }],
    });
    const hidden = entry({
      action: "role_update",
      target_id: "404",
      changes: [{ key: "displayed_separately", old_value: "true", new_value: "false" }],
    });
    expect(auditChangeLines(shown, context)).toEqual(["Members now displayed separately"]);
    expect(auditChangeLines(hidden, context)).toEqual(["Members no longer displayed separately"]);
  });

  it("says a voice channel's new bitrate, the default when cleared", () => {
    const raised = entry({ action: "channel_update", target_id: "300", changes: [{ key: "bitrate", old_value: "", new_value: "96000" }] });
    const cleared = entry({ action: "channel_update", target_id: "300", changes: [{ key: "bitrate", old_value: "96000", new_value: "" }] });
    expect(auditChangeLines(raised, context)).toEqual(["Bitrate: 96 kbit/s"]);
    expect(auditChangeLines(cleared, context)).toEqual(["Bitrate: 64 kbit/s"]);
  });

  it("says whether anyone may mention a role", () => {
    const opened = entry({ action: "role_update", target_id: "404", changes: [{ key: "mentionable", old_value: "false", new_value: "true" }] });
    const closed = entry({ action: "role_update", target_id: "404", changes: [{ key: "mentionable", old_value: "true", new_value: "false" }] });
    expect(auditChangeLines(opened, context)).toEqual(["Anyone can now mention this role"]);
    expect(auditChangeLines(closed, context)).toEqual(["Only members allowed to mention all roles can now mention it"]);
  });

  it("tells renames and invites from their changes, and actions of a newer server", () => {
    const rename = entry({
      action: "guild_update",
      changes: [{ key: "name", old_value: "Club", new_value: "Book club" }],
    });
    expect(auditEntrySentence(rename, context)).toBe("Ana renamed the server from Club to Book club");
    expect(auditChangeLines(rename, context)).toEqual([]);
    const revoked = entry({ action: "invite_delete", changes: [{ key: "code", old_value: "abc", new_value: "" }] });
    expect(auditEntrySentence(revoked, context)).toBe("Ana revoked the invite abc");
    const emojiRename = entry({
      action: "emoji_update",
      changes: [{ key: "name", old_value: "party", new_value: "fiesta" }],
    });
    expect(auditEntrySentence(emojiRename, context)).toBe("Ana renamed the emoji :party: to :fiesta:");
    expect(auditChangeLines(emojiRename, context)).toEqual([]);
    const emojiAdded = entry({ action: "emoji_create", changes: [{ key: "name", old_value: "", new_value: "party" }] });
    expect(auditEntrySentence(emojiAdded, context)).toBe("Ana added the emoji :party:");
    const emojiDeleted = entry({ action: "emoji_delete", changes: [{ key: "name", old_value: "party", new_value: "" }] });
    expect(auditEntrySentence(emojiDeleted, context)).toBe("Ana deleted the emoji :party:");
    expect(auditEntrySentence(entry({ action: "voice_kick" as AuditLogEntry["action"] }), context)).toBe(
      "Ana made a change this version of Mellow can't show yet",
    );
  });

  it("tells sound changes, with their emoji as people read them", () => {
    const soundContext = {
      ...context,
      guild: {
        ...context.guild,
        emojis: [{ id: "77", name: "parrot", is_animated: false }],
        sounds: [{ id: "900", name: "horn", duration_milliseconds: 800 }],
      },
    };
    const added = entry({ action: "sound_create", target_id: "900", changes: [{ key: "name", old_value: "", new_value: "horn" }] });
    expect(auditEntrySentence(added, soundContext)).toBe("Ana added the sound horn");
    expect(auditChangeLines(added, soundContext)).toEqual([]);
    const edited = entry({
      action: "sound_update",
      target_id: "900",
      changes: [
        { key: "name", old_value: "hron", new_value: "horn" },
        { key: "emoji", old_value: "", new_value: ":77" },
      ],
    });
    expect(auditEntrySentence(edited, soundContext)).toBe("Ana edited the sound horn");
    expect(auditChangeLines(edited, soundContext)).toEqual(["Name: hron to horn", "Emoji: none to :parrot:"]);
    const emojiOnly = entry({ action: "sound_update", target_id: "900", changes: [{ key: "emoji", old_value: "🎺", new_value: ":404" }] });
    expect(auditEntrySentence(emojiOnly, soundContext)).toBe("Ana edited the sound horn");
    expect(auditChangeLines(emojiOnly, soundContext)).toEqual([`Emoji: ${displayEmoji("🎺")} to a deleted emoji`]);
    const deleted = entry({ action: "sound_delete", target_id: "900", changes: [{ key: "name", old_value: "horn", new_value: "" }] });
    expect(auditEntrySentence(deleted, soundContext)).toBe("Ana deleted the sound horn");
  });

  it("says how many messages a purge deleted, and whose when it was limited to someone", () => {
    const changes = [{ key: "count" as const, old_value: "", new_value: "42" }];
    const everyone = entry({ action: "message_bulk_delete", context_id: "300", changes });
    expect(auditEntrySentence(everyone, context)).toBe("Ana deleted 42 messages in #general");
    expect(auditChangeLines(everyone, context)).toEqual([]);
    const one = entry({ action: "message_bulk_delete", target_id: OTHER, context_id: "300", changes: [{ ...changes[0]!, new_value: "1" }] });
    expect(auditEntrySentence(one, context)).toBe("Ana deleted 1 message by Paul in #general");
  });

  it("lists granted and removed permissions by name", () => {
    const update = entry({
      action: "role_update",
      changes: [
        {
          key: "permissions",
          old_value: String(Permission.BAN_MEMBERS | Permission.SEND_MESSAGES),
          new_value: String(Permission.SEND_MESSAGES | Permission.KICK_MEMBERS | Permission.ATTACH_FILES),
        },
        { key: "name", old_value: "Mods", new_value: "Moderators" },
        { key: "color", old_value: "0", new_value: "255" },
      ],
    });
    expect(auditChangeLines(update, context)).toEqual([
      "Granted: Attach files, Kick members",
      "Removed: Ban members",
      "Name: Mods to Moderators",
      "Colour changed",
    ]);
  });
});

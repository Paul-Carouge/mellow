import { describe, expect, it } from "vitest";

import {
  MAXIMUM_ROLE_MENU_DESCRIPTION_LENGTH,
  MAXIMUM_ROLE_MENU_OPTIONS,
  MAXIMUM_ROLE_MENU_OPTION_LABEL_LENGTH,
  MAXIMUM_ROLE_MENU_TITLE_LENGTH,
  type Role,
  type RoleMenu,
} from "../lib/protocol";
import {
  type RoleMenuDraft,
  addedOptionDraft,
  hasRoleMenuDraftProblems,
  labelAfterRoleChange,
  newRoleMenuOf,
  roleMenuDraftOf,
  roleMenuDraftProblems,
  rolesOfferedInRow,
} from "./role-menu-form";

function role(id: string, name: string): Role {
  return { id, name, color: 0, position: 1, permissions: "0", is_displayed_separately: false };
}

const RED = role("10", "Red");
const BLUE = role("11", "Blue");
const GAMES = role("12", "Games");
const GRANTABLE = [RED, BLUE, GAMES];
const KNOWN = new Map(GRANTABLE.map((candidate) => [candidate.id, candidate]));
const always = () => true;

function draft(overrides: Partial<RoleMenuDraft> = {}): RoleMenuDraft {
  return {
    title: "Colours",
    description: "",
    mode: "multiple",
    options: [{ key: 0, roleId: RED.id, label: "Red", emoji: null }],
    ...overrides,
  };
}

describe("the role menu form", () => {
  it("starts a new menu on the highest grantable role, named after it, and none when there is none", () => {
    expect(roleMenuDraftOf(null, new Set(), GRANTABLE)).toEqual({
      title: "",
      description: "",
      mode: "multiple",
      options: [{ key: 0, roleId: RED.id, label: "Red", emoji: null }],
    });
    expect(roleMenuDraftOf(null, new Set(), []).options).toEqual([]);
  });

  it("edits a menu as it is, leaving out the options whose role is gone", () => {
    const menu: RoleMenu = {
      title: "Colours",
      description: "Pick one",
      mode: "single",
      options: [
        { role_id: RED.id, label: "Rouge", emoji: "🔴" },
        { role_id: "404", label: "Gone" },
        { role_id: BLUE.id, label: "Bleu" },
      ],
      is_closed: true,
      revision: 4,
    };
    expect(roleMenuDraftOf(menu, new Set(KNOWN.keys()), GRANTABLE)).toEqual({
      title: "Colours",
      description: "Pick one",
      mode: "single",
      options: [
        { key: 0, roleId: RED.id, label: "Rouge", emoji: "🔴" },
        { key: 1, roleId: BLUE.id, label: "Bleu", emoji: null },
      ],
    });
  });

  it("refuses what the instance refuses: lengths, no option, a repeated role, a role the writer cannot offer", () => {
    expect(hasRoleMenuDraftProblems(roleMenuDraftProblems(draft(), always))).toBe(false);
    expect(roleMenuDraftProblems(draft({ title: "  " }), always).title).toBe("empty");
    expect(roleMenuDraftProblems(draft({ title: "a".repeat(MAXIMUM_ROLE_MENU_TITLE_LENGTH + 1) }), always).title).toBe("tooLong");
    // Counted as the instance counts: one emoji is one character.
    expect(roleMenuDraftProblems(draft({ title: "🎨".repeat(MAXIMUM_ROLE_MENU_TITLE_LENGTH) }), always).title).toBeNull();
    expect(
      roleMenuDraftProblems(draft({ description: "a".repeat(MAXIMUM_ROLE_MENU_DESCRIPTION_LENGTH + 1) }), always).isDescriptionTooLong,
    ).toBe(true);
    expect(roleMenuDraftProblems(draft({ options: [] }), always).hasNoOption).toBe(true);

    const options = [
      { key: 0, roleId: RED.id, label: " ", emoji: null },
      { key: 1, roleId: RED.id, label: "a".repeat(MAXIMUM_ROLE_MENU_OPTION_LABEL_LENGTH + 1), emoji: null },
      { key: 2, roleId: BLUE.id, label: "Blue", emoji: null },
    ];
    const problems = roleMenuDraftProblems(draft({ options }), (roleId) => roleId !== BLUE.id);
    expect(problems.options).toEqual([
      { label: "empty", isRoleNotGrantable: false, isRoleRepeated: false },
      { label: "tooLong", isRoleNotGrantable: false, isRoleRepeated: true },
      { label: null, isRoleNotGrantable: true, isRoleRepeated: false },
    ]);
    expect(hasRoleMenuDraftProblems(problems)).toBe(true);
  });

  it("sends the texts trimmed, leaving out an empty description and missing emoji", () => {
    expect(
      newRoleMenuOf(
        draft({
          title: " Colours ",
          description: "  ",
          mode: "verification",
          options: [
            { key: 0, roleId: RED.id, label: " Red ", emoji: "🔴" },
            { key: 1, roleId: BLUE.id, label: "Blue", emoji: null },
          ],
        }),
      ),
    ).toEqual({
      title: "Colours",
      mode: "verification",
      options: [
        { role_id: RED.id, label: "Red", emoji: "🔴" },
        { role_id: BLUE.id, label: "Blue" },
      ],
    });
    expect(newRoleMenuOf(draft({ description: " Line one\nLine two " })).description).toBe("Line one\nLine two");
  });

  it("offers each row the roles not chosen in another row, keeping its own even when it is no longer grantable", () => {
    const options = [
      { key: 0, roleId: RED.id, label: "Red", emoji: null },
      { key: 1, roleId: BLUE.id, label: "Blue", emoji: null },
    ];
    expect(rolesOfferedInRow(draft({ options }), 0, GRANTABLE, KNOWN)).toEqual([RED, GAMES]);
    expect(rolesOfferedInRow(draft({ options }), 0, [BLUE, GAMES], KNOWN)).toEqual([RED, GAMES]);
  });

  it("adds a row on the next role not in the menu, until none is left or the menu is full", () => {
    expect(addedOptionDraft(draft(), GRANTABLE, 7)).toEqual({ key: 7, roleId: BLUE.id, label: "Blue", emoji: null });
    const everyRole = GRANTABLE.map((candidate, index) => ({ key: index, roleId: candidate.id, label: candidate.name, emoji: null }));
    expect(addedOptionDraft(draft({ options: everyRole }), GRANTABLE, 7)).toBeNull();
    const many = Array.from({ length: MAXIMUM_ROLE_MENU_OPTIONS + 1 }, (_, index) => role(String(100 + index), `Role ${index}`));
    const full = many
      .slice(0, MAXIMUM_ROLE_MENU_OPTIONS)
      .map((candidate, index) => ({ key: index, roleId: candidate.id, label: candidate.name, emoji: null }));
    expect(addedOptionDraft(draft({ options: full }), many, 99)).toBeNull();
  });

  it("renames a row after its new role unless the writer wrote their own label", () => {
    expect(labelAfterRoleChange("Red", "Red", "Blue")).toBe("Blue");
    expect(labelAfterRoleChange(" ", "Red", "Blue")).toBe("Blue");
    expect(labelAfterRoleChange("Crimson", "Red", "Blue")).toBe("Crimson");
  });
});

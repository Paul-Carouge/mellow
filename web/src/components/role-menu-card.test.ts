import { render } from "svelte/server";
import { describe, expect, it } from "vitest";

import { strings } from "../i18n";
import type { Role, RoleMenu } from "../lib/protocol";
import RoleMenuCard from "./RoleMenuCard.svelte";
import { trackerSummary } from "./tracker-view";

function role(id: string, name: string, color = 0): Role {
  return { id, name, color, position: 1, permissions: "0", is_displayed_separately: false };
}

const RED = role("10", "Red", 0xe03030);
const BLUE = role("11", "Blue");
const ROLES = new Map([RED, BLUE].map((candidate) => [candidate.id, candidate]));

const menu: RoleMenu = {
  title: "Colours",
  description: "Pick a colour\nfor your name",
  mode: "multiple",
  options: [
    { role_id: RED.id, label: "Red", emoji: "🔴" },
    { role_id: BLUE.id, label: "Blue" },
    { role_id: "404", label: "Gone" },
  ],
  revision: 2,
};

function cardHtml(props: Partial<{ roleMenu: RoleMenu; heldRoleIds: string[]; canManage: boolean; isPending: boolean }> = {}) {
  return render(RoleMenuCard, {
    props: {
      roleMenu: menu,
      roles: ROLES,
      heldRoleIds: [],
      customEmojis: new Map(),
      canManage: false,
      ontake: () => Promise.resolve(null),
      ...props,
    },
  }).body;
}

describe("the role menu card", () => {
  it("shows one toggle per known role, pressed for those the reader holds, with the mode in its heading", () => {
    const html = cardHtml({ heldRoleIds: [BLUE.id] });
    expect(html.match(/aria-pressed=/g)).toHaveLength(2);
    expect(html).toMatch(/aria-pressed="false"[^>]*>[\s\S]*?Red</);
    expect(html).toMatch(/aria-pressed="true"[^>]*>[\s\S]*?Blue</);
    expect(html).not.toContain("Gone");
    expect(html).toContain(strings.roleMenus.modes.multiple);
    expect(html).toContain(strings.roleMenus.hints.multiple);
    expect(html).toContain("Pick a colour\nfor your name");
    expect(html).toContain("🔴");
    expect(html).not.toContain("aria-disabled");
    expect(html).not.toContain(strings.roleMenus.edit);
  });

  it("shows a newer server's mode inert: no pill pressable, nothing to manage", () => {
    const newer = { ...menu, mode: "ranked" } as unknown as RoleMenu;
    const html = cardHtml({ roleMenu: newer, heldRoleIds: [RED.id], canManage: true });
    expect(html.match(/aria-disabled="true"/g)).toHaveLength(2);
    expect(html).toContain(strings.roleMenus.modes.unknown);
    expect(html).toContain(strings.roleMenus.hints.unknown);
    expect(html).not.toContain(strings.roleMenus.edit);
    expect(html).not.toContain(strings.roleMenus.close);
  });

  it("rests closed: every pill inert, the lock chip, and Reopen for managers", () => {
    const html = cardHtml({ roleMenu: { ...menu, is_closed: true }, heldRoleIds: [RED.id], canManage: true });
    expect(html.match(/aria-disabled="true"/g)).toHaveLength(2);
    expect(html).toContain(strings.roleMenus.closed);
    expect(html).toContain(strings.roleMenus.closedHint);
    expect(html).toContain(strings.roleMenus.edit);
    expect(html).toContain(strings.roleMenus.reopen);
    expect(html).not.toContain(`>${strings.roleMenus.close}<`);
  });

  it("keeps a verification role taken for good, while one not taken yet can be taken", () => {
    const html = cardHtml({ roleMenu: { ...menu, mode: "verification" }, heldRoleIds: [RED.id] });
    expect(html.match(/aria-disabled="true"/g)).toHaveLength(1);
    expect(html).toMatch(new RegExp(`aria-pressed="true"[^>]*aria-disabled="true"[^>]*title="${strings.roleMenus.takenForGood}"`));
    expect(html).toContain(strings.roleMenus.hints.verification);
    expect(html).toContain(strings.roleMenus.modes.verification);
  });

  it("says when no role is left to take, and offers managers to edit or close it", () => {
    const html = cardHtml({ roleMenu: { ...menu, options: [{ role_id: "404", label: "Gone" }] }, canManage: true });
    expect(html).toContain(strings.roleMenus.noRoleLeft);
    expect(html).not.toContain("aria-pressed");
    expect(html).toContain(strings.roleMenus.close);
  });

  it("shows a menu still in the outbox as it will arrive, with nothing to manage", () => {
    const html = cardHtml({ isPending: true, canManage: true });
    expect(html.match(/aria-disabled="true"/g)).toHaveLength(2);
    expect(html).not.toContain(strings.roleMenus.edit);
  });

  it("stands for its message as its title where the card does not show", () => {
    expect(trackerSummary({ role_menu: menu })).toBe(strings.roleMenus.summary("Colours"));
  });
});

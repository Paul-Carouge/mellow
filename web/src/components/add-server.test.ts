import { describe, expect, it } from "vitest";

import {
  editedInviteCode,
  inviteCodeCaret,
  inviteCodeParts,
  inviteCodeSymbols,
  isCompleteInviteCode,
  notchCentre,
} from "./add-server";

describe("invite code pills", () => {
  it("reads a code typed loosely or pasted from a link", () => {
    expect(inviteCodeSymbols("ae8c 78a9-k2qf")).toBe("ae8c78a9k2qf");
    expect(inviteCodeSymbols("https://chat.example.org/invite/AE8C-78A9-K2QF/")).toBe("AE8C78A9K2QF");
    expect(inviteCodeSymbols("AE8C-78A9-K2QF-EXTRA")).toBe("AE8C78A9K2QF");
  });

  it("splits the symbols into three pills of four", () => {
    expect(inviteCodeParts("AE8C78A9K")).toEqual(["AE8C", "78A9", "K"]);
    expect(inviteCodeParts("")).toEqual(["", "", ""]);
  });

  it("knows a complete code, reading O as 0 and I and L as 1 as the instance does", () => {
    expect(isCompleteInviteCode("AE8C78A9K2QF")).toBe(true);
    expect(isCompleteInviteCode("ae8c78a9k2qo")).toBe(true);
    expect(isCompleteInviteCode("AE8C78A9KIQL")).toBe(true);
    expect(isCompleteInviteCode("AE8C78A9K2Q")).toBe(false);
    // U is not a symbol of the alphabet.
    expect(isCompleteInviteCode("AE8C78A9K2QU")).toBe(false);
  });

  it("flows what is typed in one pill across the others", () => {
    expect(editedInviteCode("AE8C", 0, "AE8C7", 5)).toEqual({ symbols: "AE8C7", caret: 5 });
    expect(editedInviteCode("AE8C78A9", 0, "AXE8C", 2)).toEqual({ symbols: "AXE8C78A9", caret: 2 });
    expect(editedInviteCode("AE8C78A9", 1, "78-A9", 3)).toEqual({ symbols: "AE8C78A9", caret: 6 });
    expect(editedInviteCode("", 0, "ae8c-78a9-k2qf", 14)).toEqual({ symbols: "ae8c78a9k2qf", caret: 12 });
  });

  it("moves the caret on to the next pill once one is full", () => {
    expect(inviteCodeCaret(4, 5)).toEqual({ part: 1, position: 0 });
    expect(inviteCodeCaret(6, 8)).toEqual({ part: 1, position: 2 });
    expect(inviteCodeCaret(12, 12)).toEqual({ part: 2, position: 4 });
    expect(inviteCodeCaret(9, 3)).toEqual({ part: 0, position: 3 });
  });

  it("centres the notch under the whole tab, disc and word together", () => {
    // A tab from 240 to 346 in the frame, a panel starting at 10: 293 - 10.
    expect(notchCentre({ left: 240, width: 106 }, 10)).toBe(283);
  });
});

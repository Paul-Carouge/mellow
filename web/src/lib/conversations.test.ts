import { describe, expect, it } from "vitest";
import { conversationRemoval, neighbourOf, pebbleClickAction, recentAndArchived } from "./conversations";
import type { DirectMessageChannel } from "./protocol";

const ME = "1";
const OTHER = "2";

function conversation(id: string, changes: Partial<DirectMessageChannel> = {}): DirectMessageChannel {
  return { id, recipients: [], last_message_id: null, ...changes };
}

describe("conversationRemoval", () => {
  it("lets either person delete a one-to-one conversation", () => {
    expect(conversationRemoval(conversation("10"), ME)).toBe("delete-for-everyone");
  });

  it("lets only a group's owner delete it; anyone else leaves", () => {
    expect(conversationRemoval(conversation("10", { owner_id: ME }), ME)).toBe("delete-for-everyone");
    expect(conversationRemoval(conversation("10", { owner_id: OTHER }), ME)).toBe("leave-group");
  });
});

describe("recentAndArchived", () => {
  it("splits the list and keeps each part's order", () => {
    const list = [
      conversation("3"),
      conversation("2", { is_archived: true }),
      conversation("1"),
      conversation("0", { is_archived: true }),
    ];
    const { recent, archived } = recentAndArchived(list);
    expect(recent.map((row) => row.id)).toEqual(["3", "1"]);
    expect(archived.map((row) => row.id)).toEqual(["2", "0"]);
  });
});

describe("pebbleClickAction", () => {
  it("archives on a click and removes on a pointer's Shift+click", () => {
    expect(pebbleClickAction(1, false)).toBe("toggle-archive");
    expect(pebbleClickAction(1, true)).toBe("remove");
  });

  it("never removes from the keyboard, where Shift+Enter or Shift+Space click with no count", () => {
    expect(pebbleClickAction(0, true)).toBe("toggle-archive");
    expect(pebbleClickAction(0, false)).toBe("toggle-archive");
  });

  it("ignores the later clicks of a double click, which land on the row moved up", () => {
    expect(pebbleClickAction(2, false)).toBe("ignore");
    expect(pebbleClickAction(2, true)).toBe("ignore");
    expect(pebbleClickAction(3, true)).toBe("ignore");
  });
});

describe("neighbourOf", () => {
  it("is the next row, else the previous one, else none", () => {
    expect(neighbourOf(["1", "2", "3"], "2")).toBe("3");
    expect(neighbourOf(["1", "2", "3"], "3")).toBe("2");
    expect(neighbourOf(["1"], "1")).toBeNull();
    expect(neighbourOf(["1", "2"], "9")).toBeNull();
  });
});

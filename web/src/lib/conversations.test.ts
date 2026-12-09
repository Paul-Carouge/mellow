import { describe, expect, it } from "vitest";
import { conversationRemoval, recentAndArchived } from "./conversations";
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

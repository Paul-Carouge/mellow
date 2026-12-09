import { describe, expect, it } from "vitest";

import {
  type MenuAction,
  type MessageMenuFacts,
  type PersonMenuFacts,
  categoryMenuActions,
  channelMenuActions,
  chatHeaderMenuActions,
  groupMenuActions,
  menuItemLook,
  messageMenuActions,
  personMenuActions,
  serverMenuActions,
} from "./context-menus";

describe("messageMenuActions", () => {
  const reader: MessageMenuFacts = {
    isOwn: false,
    isForward: false,
    isPoll: false,
    isTracker: false,
    isPollOpen: false,
    hasText: true,
    hasReactions: false,
    isPinned: false,
    canSendMessages: true,
    canManageMessages: false,
    canAddReactions: true,
    canJoinReactions: true,
    canRemoveReactions: false,
    canManagePins: false,
  };

  it("offers a reader of someone else's message what the bar has, without Edit or Delete", () => {
    expect(messageMenuActions(reader)).toEqual(["add-reaction", "separator", "reply", "forward", "copy-text"]);
  });

  it("offers the author's profile in its own section, before the danger one, so the keyboard reaches it", () => {
    expect(messageMenuActions({ ...reader, canViewAuthorProfile: true })).toEqual([
      "add-reaction",
      "separator",
      "reply",
      "forward",
      "copy-text",
      "separator",
      "author-profile",
    ]);
    expect(messageMenuActions({ ...reader, isOwn: true, canViewAuthorProfile: true }).slice(-3)).toEqual([
      "author-profile",
      "separator",
      "delete",
    ]);
  });

  it("adds Edit and Delete, last and separated, on your own message", () => {
    expect(messageMenuActions({ ...reader, isOwn: true })).toEqual([
      "add-reaction",
      "separator",
      "reply",
      "forward",
      "edit",
      "copy-text",
      "separator",
      "delete",
    ]);
  });

  it("forwards a forward but never edits it, even your own (ADR-0039)", () => {
    const actions = messageMenuActions({ ...reader, isOwn: true, isForward: true });
    expect(actions).toContain("forward");
    expect(actions).not.toContain("edit");
  });

  it("gives a moderator pins, reactions and deleting anyone's message", () => {
    expect(
      messageMenuActions({ ...reader, canManageMessages: true, canManagePins: true, canRemoveReactions: true, hasReactions: true }),
    ).toEqual([
      "add-reaction",
      "separator",
      "reply",
      "forward",
      "copy-text",
      "pin",
      "view-reactions",
      "separator",
      "remove-all-reactions",
      "delete",
    ]);
  });

  it("never edits or forwards a poll, and lets its author end it while it is open (ADR-0043)", () => {
    const poll = { ...reader, isOwn: true, isPoll: true, isPollOpen: true, hasText: false };
    expect(messageMenuActions(poll)).toEqual(["add-reaction", "separator", "reply", "separator", "end-poll", "delete"]);
    expect(messageMenuActions({ ...poll, isPollOpen: false })).not.toContain("end-poll");
    expect(messageMenuActions({ ...poll, isOwn: false })).not.toContain("end-poll");
  });

  it("offers Unpin on a pinned message", () => {
    expect(messageMenuActions({ ...reader, canManagePins: true, isPinned: true })).toContain("unpin");
  });

  it("leaves out Reply and Edit in a read-only channel, and Add reaction without the permission", () => {
    const readOnly = { ...reader, isOwn: true, canSendMessages: false, canAddReactions: false };
    // Forwarding sends elsewhere: an announcement can still be passed on.
    expect(messageMenuActions(readOnly)).toEqual(["forward", "copy-text", "separator", "delete"]);
  });

  it("has nothing to copy on a message of files only", () => {
    expect(messageMenuActions({ ...reader, hasText: false })).not.toContain("copy-text");
  });
});

describe("personMenuActions", () => {
  const stranger: PersonMenuFacts = {
    isSelf: false,
    relationship: null,
    canShowProfile: true,
    canOpenConversation: true,
    conversationChannel: false,
    isConversationMuted: false,
  };

  it("offers someone you don't know a message, a request, their ID and Block", () => {
    expect(personMenuActions(stranger)).toEqual([
      "profile",
      "message",
      "separator",
      "add-friend",
      "separator",
      "copy-user-id",
      "separator",
      "block",
    ]);
  });

  it("answers a request received, or cancels one sent", () => {
    expect(personMenuActions({ ...stranger, relationship: "incoming_request" })).toEqual(
      expect.arrayContaining(["accept-request", "ignore-request"]),
    );
    const sent = personMenuActions({ ...stranger, relationship: "outgoing_request" });
    expect(sent).toContain("cancel-request");
    expect(sent).not.toContain("add-friend");
  });

  it("removes a friend, in the danger section", () => {
    expect(personMenuActions({ ...stranger, relationship: "friend" }).slice(-3)).toEqual([
      "separator",
      "remove-friend",
      "block",
    ]);
  });

  it("only unblocks someone you blocked: no message, no Block again", () => {
    expect(personMenuActions({ ...stranger, relationship: "blocked" })).toEqual([
      "profile",
      "separator",
      "unblock",
      "separator",
      "copy-user-id",
    ]);
  });

  it("shows yourself only your profile and ID", () => {
    expect(personMenuActions({ ...stranger, isSelf: true })).toEqual(["profile", "separator", "copy-user-id"]);
  });

  it("copies the conversation's ID too from its row, where Message is pointless", () => {
    // "Profile" opens the profile modal from every person menu, a conversation's row included.
    const row = personMenuActions({ ...stranger, relationship: "friend", canOpenConversation: false, conversationChannel: true });
    expect(row).toEqual([
      "profile",
      "separator",
      "mute",
      "notification-settings",
      "separator",
      "archive-conversation",
      "separator",
      "copy-user-id",
      "copy-channel-id",
      "separator",
      "remove-friend",
      "block",
      "delete-conversation",
    ]);
  });

  it("unarchives an archived conversation from its row", () => {
    const row = personMenuActions({
      ...stranger,
      canOpenConversation: false,
      conversationChannel: true,
      isConversationArchived: true,
    });
    expect(row).toContain("unarchive-conversation");
    expect(row).not.toContain("archive-conversation");
    expect(personMenuActions({ ...stranger, isConversationArchived: true })).not.toContain("delete-conversation");
  });

  it("keeps in the profile's More menu only what the profile does not show as a button", () => {
    const inProfile = { ...stranger, canShowProfile: false, isInProfile: true };
    expect(personMenuActions(inProfile)).toEqual(["copy-user-id", "separator", "block"]);
    expect(personMenuActions({ ...inProfile, relationship: "incoming_request" })).toEqual([
      "ignore-request",
      "separator",
      "copy-user-id",
      "separator",
      "block",
    ]);
    expect(personMenuActions({ ...inProfile, relationship: "friend" })).toEqual([
      "copy-user-id",
      "separator",
      "remove-friend",
      "block",
    ]);
    expect(personMenuActions({ ...inProfile, relationship: "blocked" })).toEqual(["copy-user-id"]);
  });

  it("unmutes a muted conversation from its row, and never mutes from elsewhere", () => {
    const row = personMenuActions({ ...stranger, relationship: "friend", canOpenConversation: false, conversationChannel: true, isConversationMuted: true });
    expect(row.slice(2, 4)).toEqual(["unmute", "notification-settings"]);
    expect(personMenuActions({ ...stranger, isConversationMuted: true })).not.toContain("unmute");
  });
});

describe("channelMenuActions", () => {
  it("offers Edit channel only with a settings page to show", () => {
    const reader = { canEditChannel: false, canMoveUp: false, canMoveDown: false, canMoveToCategory: false, canDelete: false, isMuted: false };
    expect(channelMenuActions({ ...reader, canEditChannel: true })).toEqual([
      "edit-channel",
      "separator",
      "mute",
      "notification-settings",
      "separator",
      "copy-channel-id",
    ]);
    expect(channelMenuActions(reader)).toEqual(["mute", "notification-settings", "separator", "copy-channel-id"]);
  });

  it("puts Join or Leave first on a voice channel, which has no messages to mute", () => {
    const reader = { canEditChannel: false, canMoveUp: false, canMoveDown: false, canMoveToCategory: false, canDelete: false, isMuted: false };
    expect(channelMenuActions({ ...reader, voice: "join" })).toEqual(["join-voice", "separator", "copy-channel-id"]);
    expect(channelMenuActions({ ...reader, canEditChannel: true, canDelete: true, voice: "leave" })).toEqual([
      "leave-voice",
      "separator",
      "edit-channel",
      "separator",
      "copy-channel-id",
      "separator",
      "delete-channel",
    ]);
  });

  it("offers Unmute on a muted channel", () => {
    const muted = { canEditChannel: false, canMoveUp: false, canMoveDown: false, canMoveToCategory: false, canDelete: false, isMuted: true };
    expect(channelMenuActions(muted)).toEqual(["unmute", "notification-settings", "separator", "copy-channel-id"]);
  });

  it("groups the moves a manager may make between Edit channel and the ID", () => {
    expect(
      channelMenuActions({ canEditChannel: true, canMoveUp: false, canMoveDown: true, canMoveToCategory: true, canDelete: true, isMuted: false }),
    ).toEqual([
      "edit-channel",
      "separator",
      "mute",
      "notification-settings",
      "separator",
      "move-down",
      "move-to-category",
      "separator",
      "copy-channel-id",
      "separator",
      "delete-channel",
    ]);
  });
});

describe("categoryMenuActions", () => {
  it("renames, moves, copies the ID, and deletes last", () => {
    expect(categoryMenuActions({ canManage: true, canMoveUp: true, canMoveDown: true })).toEqual([
      "rename-category",
      "separator",
      "move-up",
      "move-down",
      "separator",
      "copy-category-id",
      "separator",
      "delete-category",
    ]);
    expect(categoryMenuActions({ canManage: false, canMoveUp: false, canMoveDown: false })).toEqual(["copy-category-id"]);
  });
});

describe("serverMenuActions", () => {
  const everything = { canInvitePeople: true, canOpenSettings: true, canCreateChannels: true, canLeave: true, isMuted: false };

  it("creates channels and categories from the header's menu", () => {
    expect(serverMenuActions(everything, "header")).toEqual([
      "invite-people",
      "server-settings",
      "create-channel",
      "create-category",
      "separator",
      "mute",
      "notification-settings",
      "separator",
      "leave-server",
    ]);
  });

  it("copies the ID from the strip, and keeps Leave last", () => {
    expect(serverMenuActions(everything, "strip")).toEqual([
      "invite-people",
      "server-settings",
      "separator",
      "mute",
      "notification-settings",
      "separator",
      "copy-server-id",
      "separator",
      "leave-server",
    ]);
  });

  it("gives a plain member of a server they own only notifications and the ID", () => {
    const owner = { canInvitePeople: false, canOpenSettings: false, canCreateChannels: false, canLeave: false, isMuted: true };
    expect(serverMenuActions(owner, "strip")).toEqual(["unmute", "notification-settings", "separator", "copy-server-id"]);
    expect(serverMenuActions(owner, "header")).toEqual(["unmute", "notification-settings"]);
  });
});

describe("groupMenuActions", () => {
  it("renames, copies the ID, and leaves last", () => {
    const facts = { isMuted: false, isArchived: false, isOwner: false };
    expect(groupMenuActions(facts)).toEqual([
      "rename-group",
      "separator",
      "mute",
      "notification-settings",
      "separator",
      "archive-conversation",
      "separator",
      "copy-channel-id",
      "separator",
      "leave-group",
    ]);
    expect(groupMenuActions({ ...facts, isMuted: true })).toContain("unmute");
    expect(groupMenuActions({ ...facts, isArchived: true })).toContain("unarchive-conversation");
  });

  it("lets only the owner delete the group for everyone", () => {
    expect(groupMenuActions({ isMuted: false, isArchived: false, isOwner: true }).slice(-2)).toEqual([
      "leave-group",
      "delete-conversation",
    ]);
  });
});

describe("menuItemLook", () => {
  it("marks destructive actions as danger", () => {
    const dangerous: MenuAction[] = ["delete", "remove-all-reactions", "remove-friend", "block", "leave-server", "leave-group"];
    for (const action of dangerous) {
      expect(menuItemLook(action).tone).toBe("danger");
    }
    expect(menuItemLook("invite-people").tone).toBe("accent");
    expect(menuItemLook("reply").tone).toBe("normal");
  });
});

describe("chatHeaderMenuActions", () => {
  it("offers a plain member of a channel Go to and the pins, never the channel's settings", () => {
    expect(chatHeaderMenuActions({ isGroup: false, canEditChannel: false })).toEqual(["go-to", "pinned-messages"]);
  });

  it("adds the channel's settings for a reader who may change the channel", () => {
    expect(chatHeaderMenuActions({ isGroup: false, canEditChannel: true })).toEqual([
      "go-to",
      "pinned-messages",
      "channel-settings",
    ]);
  });

  it("adds Add friends in a group, and nothing more in a one-to-one conversation", () => {
    expect(chatHeaderMenuActions({ isGroup: true, canEditChannel: false })).toEqual([
      "go-to",
      "pinned-messages",
      "add-friends-to-group",
    ]);
  });

  it("names Go to's shortcut for screen readers", () => {
    expect(menuItemLook("go-to").keyShortcuts).toBe("Control+K");
  });
});

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { ApiError, type RestClient } from "./api";
import { MellowClient, errorReason } from "./client.svelte";
import type {
  Channel,
  DirectMessageChannel,
  Guild,
  Message,
  NewRoleMenu,
  Ready,
  Relationship,
  Role,
  RoleMenu,
  VoiceState,
} from "./protocol";

const ME = "1";
const OTHER = "2";
const GUILD = "100";
const GENERAL = "102";
const RULES = "103";

function channel(
  id: string,
  overwrites: Channel["permission_overwrites"] = [],
): Channel {
  return {
    id,
    guild_id: GUILD,
    kind: "text",
    name: `c${id}`,
    topic: "",
    parent_id: null,
    position: Number(id),
    permission_overwrites: overwrites,
  };
}

function guild(channels: Channel[] = [channel(GENERAL)]): Guild {
  return {
    id: GUILD,
    name: "Club",
    owner_id: OTHER,
    my_permissions: String((1n << 1n) | (1n << 2n) | (1n << 3n)),
    my_role_ids: [],
    roles: [],
    channels,
  };
}

function ready(overrides: Partial<Ready> = {}): Ready {
  return {
    session_id: "s",
    user: {
      id: ME,
      username: "me",
      display_name: "Me",
      email: "me@example.org",
      is_instance_administrator: false,
    },
    guilds: [guild()],
    read_states: [],
    online_user_ids: [],
    direct_message_channels: [],
    ...overrides,
  };
}

function message(
  id: string,
  channelId = GENERAL,
  editedAt: number | null = null,
): Message {
  return {
    id,
    channel_id: channelId,
    author: { id: OTHER, username: "other", display_name: "Other" },
    content: `message ${id}`,
    reply_to_id: null,
    edited_at_unix_milliseconds: editedAt,
  };
}

/** Only what each test needs; every other call fails loudly. The cast is limited to this fake. */
function fakeRest(
  overrides: Partial<Record<keyof RestClient, unknown>>,
): RestClient {
  return new Proxy(overrides, {
    get(target, property) {
      if (property in target) {
        return target[property as keyof RestClient];
      }
      return () =>
        Promise.reject(new Error(`unexpected call ${String(property)}`));
    },
  }) as unknown as RestClient;
}

const QUIET_REST = {
  listMessages: () => Promise.resolve([]),
  listMembers: () => Promise.resolve([]),
  acknowledge: () => Promise.resolve(),
  // An instance without GIFs (ADR-0042).
  gifSettings: () => Promise.reject(new ApiError(404, "NOT_FOUND")),
};

describe("MellowClient", () => {
  it("asks for the GIF settings once per session and forgets them at sign-out", async () => {
    const settings = { klipy_app_key: "key", customer_id: "c".repeat(32) };
    const gifSettings = vi.fn(() => Promise.resolve(settings));
    const client = new MellowClient(fakeRest({ ...QUIET_REST, gifSettings }));
    client.applyReady(ready());
    await vi.waitFor(() => expect(client.gifSettings).toEqual(settings));
    client.applyReady(ready());
    expect(gifSettings).toHaveBeenCalledTimes(1);

    client["endSession"](false);
    expect(client.gifSettings).toBeNull();
  });

  it("says the session ended when the instance ends it, but not after signing out here", async () => {
    const client = new MellowClient(fakeRest({ ...QUIET_REST, logout: () => Promise.resolve() }));
    client.applyReady(ready());

    client["applyGatewayUpdate"]({ kind: "signed-out" });
    expect(client.status).toBe("signed-out");
    expect(client.hasSessionEndedByItself).toBe(true);

    client.applyReady(ready());
    await client.signOut();
    expect(client.status).toBe("signed-out");
    expect(client.hasSessionEndedByItself).toBe(false);
  });

  it("says the session ended when a request finds it refused", async () => {
    const client = new MellowClient(fakeRest({ ...QUIET_REST }));
    client.applyReady(ready());

    client["reportError"](new ApiError(401, "UNAUTHORIZED"), "test");

    expect(client.status).toBe("signed-out");
    expect(client.hasSessionEndedByItself).toBe(true);
  });

  it("is not live while the gateway checks its socket after a network change", () => {
    const client = new MellowClient(fakeRest({ ...QUIET_REST }));
    client.applyReady(ready());
    const update = (kind: "checking-link" | "link-answered" | "disconnected") =>
      client["applyGatewayUpdate"]({ kind });

    update("checking-link");
    expect(client.isCheckingLink).toBe(true);
    update("link-answered");
    expect(client.isCheckingLink).toBe(false);

    update("checking-link");
    update("disconnected");
    expect(client.isCheckingLink).toBe(false);
    expect(client.status).toBe("reconnecting");
  });

  it("keeps a sign-out from here a sign-out when a request refused by it answers late", async () => {
    const client = new MellowClient(fakeRest({ ...QUIET_REST, logout: () => Promise.resolve() }));
    client.applyReady(ready());
    await client.signOut();

    client["reportError"](new ApiError(401, "UNAUTHORIZED"), "send message");

    expect(client.status).toBe("signed-out");
    expect(client.hasSessionEndedByItself).toBe(false);
  });

  it("drops GIF settings that answer after the session ended", async () => {
    let answer: (settings: {
      klipy_app_key: string;
      customer_id: string;
    }) => void = () => {};
    const gifSettings = vi.fn(
      () => new Promise((resolve) => (answer = resolve)),
    );
    const client = new MellowClient(fakeRest({ ...QUIET_REST, gifSettings }));
    client.applyReady(ready());
    client["endSession"](false);
    answer({ klipy_app_key: "key", customer_id: "c".repeat(32) });
    await Promise.resolve();
    await Promise.resolve();
    expect(client.gifSettings).toBeNull();
  });

  it("refuses a file over the instance's limit without uploading it, and lets one at the limit through", async () => {
    const attachment = {
      id: "9",
      file_name: "ok.bin",
      content_type: "application/octet-stream",
      size_bytes: 4,
    };
    const uploadAttachment = vi.fn(() => Promise.resolve(attachment));
    const client = new MellowClient(
      fakeRest({ ...QUIET_REST, uploadAttachment }),
    );
    client.applyReady(ready({ maximum_attachment_bytes: 4 }));

    const refusal = client.uploadAttachment(
      GENERAL,
      new File(["12345"], "big.bin"),
      new AbortController().signal,
    );
    await expect(refusal).rejects.toEqual(new ApiError(413, "FILE_TOO_LARGE"));
    expect(uploadAttachment).not.toHaveBeenCalled();

    await expect(
      client.uploadAttachment(
        GENERAL,
        new File(["1234"], "ok.bin"),
        new AbortController().signal,
      ),
    ).resolves.toBe(attachment);
    expect(uploadAttachment).toHaveBeenCalledTimes(1);
  });

  it("uploads to the channel the file was attached in, not the one open now", async () => {
    const uploadAttachment = vi.fn(() => Promise.reject(new ApiError(500, "INTERNAL")));
    const client = new MellowClient(fakeRest({ ...QUIET_REST, uploadAttachment }));
    client.applyReady(ready());
    const signal = new AbortController().signal;
    const file = new File(["clip"], "clip.mp4");

    await expect(client.uploadAttachment(RULES, file, signal)).rejects.toBeInstanceOf(ApiError);

    expect(client.selectedChannelId).toBe(GENERAL);
    expect(uploadAttachment).toHaveBeenCalledWith(RULES, file, signal);
  });

  it("lets an older instance, which does not tell its limit, answer for any size", async () => {
    const uploadAttachment = vi.fn(() =>
      Promise.reject(new ApiError(413, "FILE_TOO_LARGE")),
    );
    const client = new MellowClient(
      fakeRest({ ...QUIET_REST, uploadAttachment }),
    );
    client.applyReady(ready());

    await expect(
      client.uploadAttachment(
        GENERAL,
        new File(["12345"], "big.bin"),
        new AbortController().signal,
      ),
    ).rejects.toBeInstanceOf(ApiError);
    expect(uploadAttachment).toHaveBeenCalledTimes(1);
  });

  it("opens the first server at the first Ready, not home", () => {
    const client = new MellowClient(fakeRest(QUIET_REST));
    client.user = ready().user;
    client.applyReady(ready());
    expect(client.selectedGuildId).toBe(GUILD);
    expect(client.selectedChannelId).toBe(GENERAL);
  });

  it("asks for the session at once but connects only once what it waits for is ready", async () => {
    vi.stubGlobal("window", new EventTarget());
    vi.stubGlobal("document", Object.assign(new EventTarget(), { visibilityState: "visible" }));
    vi.stubGlobal("location", { protocol: "https:", host: "mellow.example" });
    vi.stubGlobal("WebSocket", class extends EventTarget {});
    // The gateway's handshake timer must never reopen a real socket after this test.
    vi.useFakeTimers();
    let loadStrings: () => void = () => {};
    const stringsLoaded = new Promise<void>((resolve) => (loadStrings = resolve));
    const currentUser = vi.fn(() => Promise.resolve(ready().user));
    const client = new MellowClient(fakeRest({ currentUser }));

    const resumed = client.resumeStoredSession(stringsLoaded);
    await vi.advanceTimersByTimeAsync(0);
    expect(currentUser).toHaveBeenCalledOnce();
    expect(client.status).toBe("signed-out");
    loadStrings();
    await resumed;

    expect(client.status).toBe("connecting");
    vi.clearAllTimers();
    vi.useRealTimers();
    vi.unstubAllGlobals();
  });

  it("resumes with the answer the startup script already asked for", async () => {
    const early = Promise.resolve(new Response("{}"));
    const currentUser = vi.fn(() => Promise.reject(new ApiError(401, "UNAUTHORIZED")));
    const client = new MellowClient(fakeRest({ currentUser }));

    await client.resumeStoredSession(Promise.resolve(), early);

    expect(currentUser).toHaveBeenCalledWith(early);
    expect(client.status).toBe("signed-out");
  });

  it("joins a session resume already under way instead of starting another", async () => {
    let refuseCurrentUser: () => void = () => {};
    const currentUser = vi.fn(
      () =>
        new Promise(
          (_resolve, reject) =>
            (refuseCurrentUser = () => reject(new ApiError(0, "NETWORK"))),
        ),
    );
    const client = new MellowClient(fakeRest({ currentUser }));

    const automatic = client.resumeStoredSession();
    const clicked = client.resumeStoredSession();
    refuseCurrentUser();
    await Promise.all([automatic, clicked]);

    expect(currentUser).toHaveBeenCalledTimes(1);
    expect(client.status).toBe("unreachable");
    // Once settled, the next attempt asks the instance again.
    void client.resumeStoredSession();
    expect(currentUser).toHaveBeenCalledTimes(2);
  });

  it("forwards a message by its own ids, outside the outbox, and shows the forward in its destination", async () => {
    const forwardMessage = vi.fn(
      (
        channelId: string,
        origin: { channel_id: string; message_id: string },
        nonce: string,
      ) =>
        Promise.resolve({
          ...message("900", channelId),
          content: "message 5",
          nonce,
          forwarded_from: origin,
        }),
    );
    const client = new MellowClient(
      fakeRest({ ...QUIET_REST, forwardMessage }),
    );
    client.applyReady(
      ready({ guilds: [guild([channel(GENERAL), channel(RULES)])] }),
    );

    await client.forwardMessage(RULES, message("5"), "n1");

    expect(forwardMessage).toHaveBeenCalledWith(
      RULES,
      { channel_id: GENERAL, message_id: "5" },
      "n1",
    );
    expect(client.pendingMessages).toEqual([]);
    expect(
      client
        .messages(RULES)
        .map((cached) => [cached.id, cached.nonce, cached.forwarded_from]),
    ).toEqual([["900", null, { channel_id: GENERAL, message_id: "5" }]]);
  });

  it("leaves a read channel read after forwarding into it, and an unread one unread", async () => {
    const acknowledge = vi.fn(() => Promise.resolve());
    const forwardMessage = (
      channelId: string,
      origin: { channel_id: string; message_id: string },
    ) =>
      Promise.resolve({
        ...message(channelId === RULES ? "400" : "401", channelId),
        forwarded_from: origin,
      });
    const client = new MellowClient(
      fakeRest({ ...QUIET_REST, acknowledge, forwardMessage }),
    );
    const third = channel("104");
    client.applyReady(
      ready({
        guilds: [guild([channel(GENERAL), channel(RULES), third])],
        read_states: [
          { channel_id: RULES, last_read_message_id: "300" },
          { channel_id: third.id, last_read_message_id: "300" },
        ],
        // #rules is read; the third channel holds a message from someone else not seen yet.
        channel_unreads: [
          { channel_id: RULES, last_message_id: "300", mention_count: 0 },
          { channel_id: third.id, last_message_id: "350", mention_count: 0 },
        ],
      }),
    );
    expect(client.selectedChannelId).toBe(GENERAL);

    await client.forwardMessage(RULES, message("5"), "n1");
    await client.forwardMessage(third.id, message("5"), "n2");

    expect(client.hasUnread(RULES)).toBe(false);
    expect(client.hasUnread(third.id)).toBe(true);
  });

  it("takes the user's own MESSAGE_CREATE for its pending message, even when the answer is lost", async () => {
    let loseAnswer: () => void = () => undefined;
    const nonces: string[] = [];
    const client = new MellowClient(
      fakeRest({
        ...QUIET_REST,
        sendMessage: (_channelId: string, _content: string, nonce: string) => {
          nonces.push(nonce);
          return new Promise((_resolve, reject) => (loseAnswer = () => reject(new ApiError(0, "NETWORK"))));
        },
      }),
    );
    const start = ready();
    client.user = start.user;
    client.applyReady(start);
    const warn = vi.spyOn(console, "warn").mockImplementation(() => undefined);
    const sending = client.sendMessage("hi");
    const [nonce] = nonces;
    const own: Message = { ...message("300"), author: { id: ME, username: "me", display_name: "Me" }, nonce };
    // Someone else's message never matches, whatever it carries.
    client.applyEvent({ t: "MESSAGE_CREATE", data: { ...message("299"), nonce } }, 0);
    expect(client.pendingMessages).toHaveLength(1);

    client.applyEvent({ t: "MESSAGE_CREATE", data: own }, 0);
    expect(client.pendingMessages).toEqual([]);
    expect(client.messages(GENERAL).filter((cached) => cached.id === "300")).toHaveLength(1);

    loseAnswer();
    await sending;
    expect(client.pendingMessages).toEqual([]);
    // The message is there: its lost answer is no send failure to tell.
    expect(warn).not.toHaveBeenCalled();
    warn.mockRestore();
  });

  it("keeps resending the batch when its own MESSAGE_CREATE confirms one of its messages meanwhile", async () => {
    const sent: string[] = [];
    const start = ready();
    const client = new MellowClient(
      fakeRest({
        ...QUIET_REST,
        sendMessage: (_channelId: string, content: string) => {
          sent.push(content);
          if (content === "first") {
            // The second one's earlier, timed-out attempt did reach the instance.
            const second: Message = { ...message("250"), author: { id: ME, username: "me", display_name: "Me" }, nonce: "n1" };
            client.applyEvent({ t: "MESSAGE_CREATE", data: second }, 0);
          }
          return Promise.resolve(message(String(200 + sent.length)));
        },
      }),
    );
    client.user = start.user;
    client.applyReady(start);
    client.pendingMessages = ["first", "second", "third"].map((content, index) => ({
      nonce: `n${index}`,
      channelId: GENERAL,
      content,
      replyToId: null,
      attachments: [],
      poll: null,
      status: "failed" as const,
    }));
    await client["resendFailedMessages"]();
    expect(sent).toEqual(["first", "third"]);
    expect(client.pendingMessages).toEqual([]);
  });

  it("resends failed messages in order and stops at a failure that may pass", async () => {
    const sent: string[] = [];
    let isInstanceBusy = true;
    const client = new MellowClient(
      fakeRest({
        ...QUIET_REST,
        sendMessage: (_channelId: string, content: string) => {
          if (content === "second" && isInstanceBusy) {
            return Promise.reject(new ApiError(503, "SERVER_BUSY"));
          }
          sent.push(content);
          return Promise.resolve(message(String(200 + sent.length)));
        },
      }),
    );
    client.applyReady(ready());
    client.pendingMessages = ["first", "second", "third"].map(
      (content, index) => ({
        nonce: `n${index}`,
        channelId: GENERAL,
        content,
        replyToId: null,
        attachments: [],
        poll: null,
        status: "failed" as const,
      }),
    );
    await client["resendFailedMessages"]();
    expect(sent).toEqual(["first"]);
    expect(
      client.pendingMessages.map((pending) => [
        pending.content,
        pending.status,
      ]),
    ).toEqual([
      ["second", "failed"],
      ["third", "failed"],
    ]);
    isInstanceBusy = false;
    await client["resendFailedMessages"]();
    expect(sent).toEqual(["first", "second", "third"]);
  });

  it("never discards a message while it is being sent", () => {
    const client = new MellowClient(fakeRest(QUIET_REST));
    client.pendingMessages = [
      {
        nonce: "n",
        channelId: GENERAL,
        content: "x",
        replyToId: null,
        attachments: [],
        poll: null,
        status: "sending",
      },
    ];
    client.discardMessage("n");
    expect(client.pendingMessages).toHaveLength(1);
  });

  it("loads a server's history again after leaving and joining it", async () => {
    let historyRequests = 0;
    const client = new MellowClient(
      fakeRest({
        ...QUIET_REST,
        listMessages: () => {
          historyRequests += 1;
          return Promise.resolve([message("150")]);
        },
      }),
    );
    client.applyReady(ready());
    await Promise.resolve();
    client.applyEvent({ t: "GUILD_DELETE", data: { id: GUILD } }, 0);
    client.applyEvent({ t: "GUILD_CREATE", data: guild() }, 0);
    client.selectGuild(GUILD, null);
    await Promise.resolve();
    expect(historyRequests).toBe(2);
  });

  it("keeps a hidden channel hidden when a late update about it arrives", () => {
    const client = new MellowClient(fakeRest(QUIET_REST));
    client.applyReady(
      ready({ guilds: [guild([channel(GENERAL), channel(RULES)])] }),
    );
    client.applyEvent(
      { t: "GUILD_CREATE", data: guild([channel(GENERAL)]) },
      0,
    );
    client.applyEvent(
      { t: "CHANNEL_UPDATE", data: { ...channel(RULES), name: "renamed" } },
      0,
    );
    expect(client.guilds[0]?.channels.map((candidate) => candidate.id)).toEqual(
      [GENERAL],
    );
  });

  it("keeps why the instance refused a message, for Not sent", async () => {
    const refusal = new ApiError(400, "VALIDATION_FAILED");
    const client = new MellowClient(
      fakeRest({ ...QUIET_REST, sendMessage: () => Promise.reject(refusal) }),
    );
    client.applyReady(ready());
    client.selectGuild(GUILD, GENERAL);
    await client.sendMessage("hello");
    expect(client.pendingMessages[0]?.status).toBe("failed");
    expect(client.pendingMessages[0]?.failureReason).toBe(errorReason(refusal));
  });

  it("knows from Ready whether the user may create servers, and assumes so with older servers", () => {
    const client = new MellowClient(fakeRest(QUIET_REST));
    client.applyReady(ready({ may_create_guilds: false }));
    expect(client.mayCreateGuilds).toBe(false);
    client.applyReady(ready());
    expect(client.mayCreateGuilds).toBe(true);
  });

  it("opens a created text channel but stays put on a created category", async () => {
    const category: Channel = { ...channel("104"), kind: "category" };
    const text: Channel = { ...channel("105"), parent_id: "104" };
    const created = [category, text];
    const client = new MellowClient(
      fakeRest({
        ...QUIET_REST,
        createChannel: () => Promise.resolve(created.shift()),
      }),
    );
    client.applyReady(ready());
    client.selectGuild(GUILD, GENERAL);
    await client.createChannel("category", "Games");
    expect(client.selectedChannelId).toBe(GENERAL);
    await client.createChannel("text", "Chess", "", "104");
    expect(client.selectedChannelId).toBe("105");
  });

  it("removes a deleted category at once and leaves its channels uncategorised", async () => {
    const category: Channel = { ...channel("104"), kind: "category" };
    const client = new MellowClient(
      fakeRest({ ...QUIET_REST, deleteChannel: () => Promise.resolve() }),
    );
    client.applyReady(
      ready({
        guilds: [guild([category, { ...channel(GENERAL), parent_id: "104" }])],
      }),
    );
    await client.deleteChannel(GUILD, "104");
    expect(
      client.guilds[0]?.channels.map((candidate) => [
        candidate.id,
        candidate.parent_id,
      ]),
    ).toEqual([[GENERAL, null]]);
  });

  it("applies a new avatar and a removed banner from USER_UPDATE to authors and to the signed-in user", () => {
    const client = new MellowClient(fakeRest(QUIET_REST));
    client.user = { ...ready().user, banner: { id: "70", is_animated: false } };
    client.applyReady(ready({ user: client.user }));
    client.applyEvent({ t: "MESSAGE_CREATE", data: message("150") }, 0);
    const avatar = { id: "71", is_animated: true };
    client.applyEvent(
      {
        t: "USER_UPDATE",
        data: { id: OTHER, username: "other", display_name: "Other", avatar },
      },
      0,
    );
    client.applyEvent(
      {
        t: "USER_UPDATE",
        data: { id: ME, username: "me", display_name: "Me" },
      },
      0,
    );
    expect(client.messages(GENERAL)[0]?.author.avatar).toEqual(avatar);
    expect(client.user?.banner).toBeNull();
    expect(client.user?.email).toBe("me@example.org");
  });

  it("replaces only what shows the user a USER_UPDATE is about", async () => {
    const third = { id: "3", username: "third", display_name: "Third" };
    const member = (user: typeof third) => ({
      user,
      role_ids: [],
      joined_at_unix_milliseconds: 0,
    });
    const otherUser = { id: OTHER, username: "other", display_name: "Other" };
    const client = new MellowClient(
      fakeRest({
        ...QUIET_REST,
        listMembers: () => Promise.resolve([member(otherUser), member(third)]),
      }),
    );
    client.applyReady(
      ready({ guilds: [guild([channel(GENERAL), channel(RULES)])] }),
    );
    await new Promise((resolve) => setTimeout(resolve, 0));
    client.applyEvent({ t: "MESSAGE_CREATE", data: message("150") }, 0);
    client.applyEvent(
      { t: "MESSAGE_CREATE", data: { ...message("151"), author: third } },
      0,
    );
    client.applyEvent({ t: "MESSAGE_CREATE", data: message("152", RULES) }, 0);
    client.upsertConversation({
      id: "500",
      recipients: [otherUser],
      last_message_id: null,
    });
    const general = client.messages(GENERAL);
    const rules = client.messages(RULES);
    const members = client.membersByGuild.get(GUILD);
    const conversations = client.conversations;

    client.applyEvent(
      {
        t: "USER_UPDATE",
        data: { ...third, avatar: { id: "71", is_animated: false } },
      },
      0,
    );

    expect(client.messages(GENERAL)[0]).toBe(general[0]);
    expect(client.messages(GENERAL)[1]?.author.avatar).toEqual({
      id: "71",
      is_animated: false,
    });
    expect(client.messages(RULES)).toBe(rules);
    expect(client.membersByGuild.get(GUILD)?.[0]).toBe(members?.[0]);
    expect(client.membersByGuild.get(GUILD)?.[1]?.user.avatar).toEqual({
      id: "71",
      is_animated: false,
    });
    expect(client.conversations).toBe(conversations);
  });

  describe("member lists on their way", () => {
    const person = (id: string) => ({
      user: { id, username: id, display_name: id },
      role_ids: [],
      joined_at_unix_milliseconds: 0,
    });
    /** Each `listMembers` waits until the test answers it, in any order. */
    function deferredMembers() {
      const answers: ((members: ReturnType<typeof person>[]) => void)[] = [];
      const listMembers = () =>
        new Promise<ReturnType<typeof person>[]>((resolve) =>
          answers.push(resolve),
        );
      return { answers, listMembers };
    }

    it("asks again when a member joins while the list loads", async () => {
      const { answers, listMembers } = deferredMembers();
      const client = new MellowClient(fakeRest({ ...QUIET_REST, listMembers }));
      client.applyReady(ready());
      client.applyEvent(
        {
          t: "GUILD_MEMBER_ADD",
          data: { guild_id: GUILD, member: person("7") },
        },
        0,
      );
      answers[0]?.([person(OTHER)]);
      await new Promise((resolve) => setTimeout(resolve, 0));
      expect(client.membersByGuild.has(GUILD)).toBe(false);
      answers[1]?.([person(OTHER), person("7")]);
      await new Promise((resolve) => setTimeout(resolve, 0));
      expect(
        client.membersByGuild.get(GUILD)?.map((member) => member.user.id),
      ).toEqual([OTHER, "7"]);
    });

    it("drops a list asked before the last Ready", async () => {
      const { answers, listMembers } = deferredMembers();
      const client = new MellowClient(fakeRest({ ...QUIET_REST, listMembers }));
      client.applyReady(ready());
      client.applyReady(ready());
      answers[1]?.([person("8")]);
      await new Promise((resolve) => setTimeout(resolve, 0));
      answers[0]?.([person("stale")]);
      await new Promise((resolve) => setTimeout(resolve, 0));
      expect(
        client.membersByGuild.get(GUILD)?.map((member) => member.user.id),
      ).toEqual(["8"]);
    });
  });

  it("keeps an edit that arrived while an older history page was on its way", async () => {
    let answer: (page: Message[]) => void = () => undefined;
    const client = new MellowClient(
      fakeRest({
        ...QUIET_REST,
        listMessages: () =>
          new Promise<Message[]>((resolve) => (answer = resolve)),
      }),
    );
    client.applyReady(ready());
    client.applyEvent({ t: "MESSAGE_CREATE", data: message("150") }, 0);
    client.applyEvent(
      {
        t: "MESSAGE_UPDATE",
        data: { ...message("150", GENERAL, 20), content: "edited" },
      },
      0,
    );
    answer([message("149"), message("150")]);
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(client.messages(GENERAL).map((cached) => cached.content)).toEqual([
      "message 149",
      "edited",
    ]);
  });

  it("keeps the newer edit when an older one comes back late", () => {
    const client = new MellowClient(fakeRest(QUIET_REST));
    client.applyReady(ready());
    client.applyEvent({ t: "MESSAGE_CREATE", data: message("150") }, 0);
    client.applyEvent(
      {
        t: "MESSAGE_UPDATE",
        data: { ...message("150", GENERAL, 20), content: "newer" },
      },
      0,
    );
    client.applyEvent(
      {
        t: "MESSAGE_UPDATE",
        data: { ...message("150", GENERAL, 10), content: "older" },
      },
      0,
    );
    expect(client.messages(GENERAL)[0]?.content).toBe("newer");
  });

  it("reads channel overwrites: a read-only channel refuses sending", () => {
    const client = new MellowClient(fakeRest(QUIET_REST));
    const readOnly = channel(RULES, [
      { id: GUILD, kind: "role", allow: "0", deny: String(1n << 2n) },
    ]);
    client.applyReady(ready({ guilds: [guild([channel(GENERAL), readOnly])] }));
    expect(
      BigInt(client.myChannelPermissions(GENERAL) ?? "0") & (1n << 2n),
    ).toBe(1n << 2n);
    expect(BigInt(client.myChannelPermissions(RULES) ?? "0") & (1n << 2n)).toBe(
      0n,
    );
  });

  it("stops asking for older history after a failure until Try again", async () => {
    let olderRequests = 0;
    const client = new MellowClient(
      fakeRest({
        ...QUIET_REST,
        listMessages: (_channelId: string, before?: string) => {
          if (!before) {
            return Promise.resolve(
              Array.from({ length: 50 }, (_, index) =>
                message(String(300 + index)),
              ),
            );
          }
          olderRequests += 1;
          return Promise.reject(new ApiError(0, "NETWORK"));
        },
      }),
    );
    client.applyReady(ready());
    await new Promise((resolve) => setTimeout(resolve, 0));
    await client.loadOlderMessages();
    await client.loadOlderMessages();
    expect(olderRequests).toBe(1);
    expect(client.failedHistoryChannelIds.has(GENERAL)).toBe(true);
    client.retryLoadingHistory();
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(olderRequests).toBe(2);
  });

  it("takes a purge's rows away at once, keeps the others as they were and never brings them back", async () => {
    let answerPage: (page: Message[]) => void = () => {};
    const client = new MellowClient(
      fakeRest({
        ...QUIET_REST,
        listMessages: () => new Promise<Message[]>((resolve) => (answerPage = resolve)),
      }),
    );
    client.applyReady(ready());
    for (const id of ["300", "301", "302"]) {
      client.applyEvent({ t: "MESSAGE_CREATE", data: message(id) }, 0);
    }
    const kept = client.messages(GENERAL)[1];
    client.applyEvent({ t: "MESSAGE_DELETE_BULK", data: { guild_id: GUILD, channel_id: GENERAL, ids: ["302", "300"] } }, 0);
    expect(client.messages(GENERAL)).toEqual([kept]);
    expect(client.messages(GENERAL)[0]).toBe(kept);
    answerPage([message("300"), message("301"), message("302")]);
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(client.messages(GENERAL).map((cached) => cached.id)).toEqual(["301"]);
  });

  it("never brings back a message deleted while a history page was on its way", async () => {
    let answerFirstPage: (page: Message[]) => void = () => {};
    const client = new MellowClient(
      fakeRest({
        ...QUIET_REST,
        listMessages: () =>
          new Promise<Message[]>((resolve) => (answerFirstPage = resolve)),
      }),
    );
    client.applyReady(ready());
    client.applyEvent(
      { t: "MESSAGE_DELETE", data: { channel_id: GENERAL, id: "301" } },
      0,
    );
    answerFirstPage([message("300"), message("301")]);
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(client.messages(GENERAL).map((cached) => cached.id)).toEqual([
      "300",
    ]);
  });

  it("drops an older page that comes back after a Ready emptied the cache, so no gap opens", async () => {
    let answerOlderPage: (page: Message[]) => void = () => {};
    const latestPage = Array.from({ length: 50 }, (_, index) =>
      message(String(300 + index)),
    );
    const client = new MellowClient(
      fakeRest({
        ...QUIET_REST,
        listMessages: (_channelId: string, before?: string) =>
          before
            ? new Promise<Message[]>((resolve) => (answerOlderPage = resolve))
            : Promise.resolve(latestPage),
      }),
    );
    client.applyReady(ready());
    await new Promise((resolve) => setTimeout(resolve, 0));
    const olderLoad = client.loadOlderMessages();
    client.applyReady(ready());
    await new Promise((resolve) => setTimeout(resolve, 0));
    answerOlderPage([message("100"), message("101")]);
    await olderLoad;
    expect(client.messages(GENERAL).map((cached) => cached.id)).toEqual(
      latestPage.map((page) => page.id),
    );
  });

  it("keeps the open channel on screen through a new Ready, then swaps in the same stretch fetched again", async () => {
    const ids = (from: number, to: number) => Array.from({ length: to - from + 1 }, (_, index) => String(from + index));
    const pages: Message[][] = [ids(200, 249).map((id) => message(id)), ids(150, 199).map((id) => message(id))];
    let answerRefresh: (page: Message[]) => void = () => {};
    let isRefreshing = false;
    const client = new MellowClient(
      fakeRest({
        ...QUIET_REST,
        listMessages: () =>
          isRefreshing ? new Promise<Message[]>((resolve) => (answerRefresh = resolve)) : Promise.resolve(pages.shift() ?? []),
      }),
    );
    client.applyReady(ready());
    await new Promise((resolve) => setTimeout(resolve, 0));
    await client.loadOlderMessages();
    expect(client.messages(GENERAL)).toHaveLength(100);

    isRefreshing = true;
    client.applyReady(ready());
    // The reader still sees what they were reading while the instance answers.
    expect(client.messages(GENERAL).map((cached) => cached.id)).toEqual(ids(150, 249));
    // Meanwhile 175 was deleted and 250 was sent; the newest 100 reach back to the kept oldest.
    answerRefresh(ids(150, 250).filter((id) => id !== "175").map((id) => message(id)));
    await new Promise((resolve) => setTimeout(resolve, 0));

    expect(client.messages(GENERAL).map((cached) => cached.id)).toEqual(ids(150, 250).filter((id) => id !== "175"));
  });

  it("keeps an edit the gateway brought while the open channel was being fetched again", async () => {
    let answerRefresh: (page: Message[]) => void = () => {};
    let isRefreshing = false;
    const client = new MellowClient(
      fakeRest({
        ...QUIET_REST,
        listMessages: () =>
          isRefreshing
            ? new Promise<Message[]>((resolve) => (answerRefresh = resolve))
            : Promise.resolve([message("300"), message("301")]),
      }),
    );
    client.applyReady(ready());
    await new Promise((resolve) => setTimeout(resolve, 0));
    isRefreshing = true;
    client.applyReady(ready());

    // Edited after the instance read the page, before its answer arrived.
    client.applyEvent({ t: "MESSAGE_UPDATE", data: { ...message("300", GENERAL, 5_000), content: "edited" } }, 0);
    answerRefresh([message("300"), message("301")]);
    await new Promise((resolve) => setTimeout(resolve, 0));

    expect(client.messages(GENERAL).find((cached) => cached.id === "300")?.content).toBe("edited");
  });

  it("keeps an older page loaded while the open channel was being fetched again", async () => {
    const ids = (from: number, to: number) => Array.from({ length: to - from + 1 }, (_, index) => String(from + index));
    let answerRefresh: (page: Message[]) => void = () => {};
    let isRefreshing = false;
    const client = new MellowClient(
      fakeRest({
        ...QUIET_REST,
        listMessages: (_channelId: string, before?: string) => {
          if (isRefreshing && before === undefined) {
            return new Promise<Message[]>((resolve) => (answerRefresh = resolve));
          }
          const [from, to] = before === "250" ? [200, 249] : before === "200" ? [150, 199] : [250, 299];
          return Promise.resolve(ids(from, to).map((id) => message(id)));
        },
      }),
    );
    client.applyReady(ready());
    await new Promise((resolve) => setTimeout(resolve, 0));
    await client.loadOlderMessages();
    isRefreshing = true;
    client.applyReady(ready());
    // The reader at the top of the kept stretch: the list asks for the older page meanwhile.
    await client.loadOlderMessages();
    answerRefresh(ids(200, 299).map((id) => message(id)));
    await new Promise((resolve) => setTimeout(resolve, 0));

    expect(client.messages(GENERAL).map((cached) => cached.id)).toEqual(ids(150, 299));
  });

  it("empties the open channel when every kept message was deleted while the link was down", async () => {
    let isRefreshing = false;
    const client = new MellowClient(
      fakeRest({
        ...QUIET_REST,
        listMessages: () => Promise.resolve(isRefreshing ? [] : [message("300"), message("301")]),
      }),
    );
    client.applyReady(ready());
    await new Promise((resolve) => setTimeout(resolve, 0));
    isRefreshing = true;
    client.applyReady(ready());
    await new Promise((resolve) => setTimeout(resolve, 0));

    expect(client.messages(GENERAL)).toEqual([]);
  });

  it("keeps a message the gateway brought while the open channel was being fetched again", async () => {
    let answerRefresh: (page: Message[]) => void = () => {};
    let isRefreshing = false;
    const client = new MellowClient(
      fakeRest({
        ...QUIET_REST,
        listMessages: () =>
          isRefreshing ? new Promise<Message[]>((resolve) => (answerRefresh = resolve)) : Promise.resolve([message("300")]),
      }),
    );
    client.applyReady(ready());
    await new Promise((resolve) => setTimeout(resolve, 0));
    isRefreshing = true;
    client.applyReady(ready());

    client.applyEvent({ t: "MESSAGE_CREATE", data: message("302") }, 0);
    answerRefresh([message("300"), message("301")]);
    await new Promise((resolve) => setTimeout(resolve, 0));

    expect(client.messages(GENERAL).map((cached) => cached.id)).toEqual(["300", "301", "302"]);
  });

  it("deletes in the message's own channel, and treats an already deleted message as deleted", async () => {
    const deletions: string[] = [];
    const client = new MellowClient(
      fakeRest({
        ...QUIET_REST,
        listMessages: (channelId: string) =>
          Promise.resolve(channelId === GENERAL ? [message("300")] : []),
        deleteMessage: (channelId: string, messageId: string) => {
          deletions.push(`${channelId}/${messageId}`);
          return Promise.reject(new ApiError(404, "NOT_FOUND"));
        },
      }),
    );
    client.applyReady(
      ready({ guilds: [guild([channel(GENERAL), channel(RULES)])] }),
    );
    await new Promise((resolve) => setTimeout(resolve, 0));
    const deleted = client.messages(GENERAL)[0];
    expect(deleted).toBeDefined();
    client.selectChannel(RULES);
    await client.deleteMessage(deleted as Message);
    expect(deletions).toEqual([`${GENERAL}/300`]);
    expect(client.messages(GENERAL)).toEqual([]);
  });

  it("shows a new display name at once, in the user panel and on own messages", async () => {
    const client = new MellowClient(
      fakeRest({
        ...QUIET_REST,
        updateCurrentUser: (changes: { display_name?: string }) =>
          Promise.resolve({
            ...ready().user,
            display_name: changes.display_name ?? "Me",
          }),
      }),
    );
    client.applyReady(ready());
    client.applyEvent(
      {
        t: "MESSAGE_CREATE",
        data: {
          ...message("150"),
          author: { id: ME, username: "me", display_name: "Me" },
        },
      },
      0,
    );
    await client.updateDisplayName("  Paul  ");
    expect(client.user?.display_name).toBe("Paul");
    expect(client.messages(GENERAL)[0]?.author.display_name).toBe("Paul");
  });

  it("keeps the last read message of the visit for the New divider, until the channel is left", async () => {
    const acknowledged: string[] = [];
    const client = new MellowClient(
      fakeRest({
        ...QUIET_REST,
        listMessages: () => Promise.resolve([message("200"), message("201")]),
        acknowledge: (_channelId: string, messageId: string) => {
          acknowledged.push(messageId);
          return Promise.resolve();
        },
      }),
    );
    const start = ready({
      guilds: [guild([channel(GENERAL), channel(RULES)])],
      read_states: [{ channel_id: GENERAL, last_read_message_id: "200" }],
    });
    client.user = start.user;
    client.applyReady(start);
    await new Promise((resolve) => setTimeout(resolve, 0));

    expect(client.unreadMarkers.get(GENERAL)).toEqual({
      lastReadMessageId: "200",
      newestAtOpenMessageId: "201",
    });
    client.noteTabHidden();
    expect(acknowledged).toEqual(["201"]);
    // A message arriving during the visit is read at once and moves no line.
    client.applyEvent(
      { t: "MESSAGE_CREATE", data: message("202") },
      Date.now(),
    );
    expect(client.unreadMarkers.get(GENERAL)).toEqual({
      lastReadMessageId: "200",
      newestAtOpenMessageId: "201",
    });

    client.selectChannel(RULES);
    expect(client.unreadMarkers.has(GENERAL)).toBe(false);
  });

  it("draws no New divider for a channel read up to its last message", async () => {
    const client = new MellowClient(
      fakeRest({
        ...QUIET_REST,
        listMessages: () => Promise.resolve([message("200")]),
      }),
    );
    const start = ready({
      read_states: [{ channel_id: GENERAL, last_read_message_id: "200" }],
    });
    client.user = start.user;
    client.applyReady(start);
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(client.unreadMarkers.has(GENERAL)).toBe(false);
  });

  it("renames a server and changes its icon from GUILD_UPDATE", () => {
    const client = new MellowClient(fakeRest(QUIET_REST));
    client.applyReady(ready());
    const icon = { id: "900", is_animated: true };
    client.applyEvent(
      { t: "GUILD_UPDATE", data: { id: GUILD, name: "Book club", icon } },
      0,
    );
    expect(client.selectedGuild?.name).toBe("Book club");
    expect(client.selectedGuild?.icon).toEqual(icon);
    client.applyEvent(
      { t: "GUILD_UPDATE", data: { id: GUILD, name: "Book club" } },
      0,
    );
    expect(client.selectedGuild?.icon).toBeNull();
  });

  it("drops a deleted role from members and from the user's own roles", async () => {
    const helper: Role = {
      id: "201",
      name: "Helper",
      color: 0,
      position: 1,
      permissions: "0",
      is_displayed_separately: false,
    };
    const everyone: Role = {
      id: GUILD,
      name: "@everyone",
      color: 0,
      position: 0,
      permissions: "6",
      is_displayed_separately: false,
    };
    const member = {
      user: { id: OTHER, username: "other", display_name: "Other" },
      role_ids: [helper.id],
      joined_at_unix_milliseconds: 0,
    };
    const client = new MellowClient(
      fakeRest({ ...QUIET_REST, listMembers: () => Promise.resolve([member]) }),
    );
    client.applyReady(
      ready({
        guilds: [
          { ...guild(), roles: [everyone, helper], my_role_ids: [helper.id] },
        ],
      }),
    );
    await new Promise((resolve) => setTimeout(resolve, 0));
    client.applyEvent(
      { t: "GUILD_ROLES_UPDATE", data: { guild_id: GUILD, roles: [everyone] } },
      0,
    );
    expect(client.selectedGuild?.my_role_ids).toEqual([]);
    expect(client.membersByGuild.get(GUILD)?.[0]?.role_ids).toEqual([]);
  });

  it("puts a created role above @everyone at once, and once only when the gateway came first", async () => {
    const everyone: Role = {
      id: GUILD,
      name: "@everyone",
      color: 0,
      position: 0,
      permissions: "6",
      is_displayed_separately: false,
    };
    const helper: Role = {
      id: "201",
      name: "Helper",
      color: 0,
      position: 1,
      permissions: "0",
      is_displayed_separately: false,
    };
    const created: Role = {
      id: "202",
      name: "new role",
      color: 0,
      position: 1,
      permissions: "0",
      is_displayed_separately: false,
    };
    const client = new MellowClient(
      fakeRest({ ...QUIET_REST, createRole: () => Promise.resolve(created) }),
    );
    client.applyReady(
      ready({ guilds: [{ ...guild(), roles: [everyone, helper] }] }),
    );
    await client.createRole(GUILD, "new role");
    const positions = () =>
      client.selectedGuild?.roles.map((role) => [role.id, role.position]);
    expect(positions()).toEqual([
      [GUILD, 0],
      ["201", 2],
      ["202", 1],
    ]);
    await client.createRole(GUILD, "new role");
    expect(positions()).toHaveLength(3);
  });

  it("never lets a late settings answer undo newer state from the gateway", async () => {
    const helper: Role = {
      id: "201",
      name: "Helper",
      color: 0,
      position: 1,
      permissions: "0",
      is_displayed_separately: false,
    };
    const everyone: Role = {
      id: GUILD,
      name: "@everyone",
      color: 0,
      position: 0,
      permissions: "6",
      is_displayed_separately: false,
    };
    const member = {
      user: { id: OTHER, username: "other", display_name: "Other" },
      role_ids: [],
      joined_at_unix_milliseconds: 0,
    };
    const answers: (() => void)[] = [];
    const late = <T>(value: T) =>
      new Promise<T>((resolve) => answers.push(() => resolve(value)));
    const client = new MellowClient(
      fakeRest({
        ...QUIET_REST,
        listMembers: () => Promise.resolve([member]),
        renameGuild: () => late({ ...guild(), name: "Old answer" }),
        updateRole: () => late({ ...helper, name: "Old answer" }),
        reorderRoles: () => late([everyone, helper]),
        addMemberRole: () => late(undefined),
      }),
    );
    client.applyReady(
      ready({ guilds: [{ ...guild(), roles: [everyone, helper] }] }),
    );
    await new Promise((resolve) => setTimeout(resolve, 0));
    const requests = [
      client.renameServer(GUILD, "Old answer"),
      client.updateRole(GUILD, helper.id, { name: "Old answer" }),
      client.reorderRoles(GUILD, [helper.id]),
      client.setMemberRole(GUILD, OTHER, helper.id, true),
    ];
    // Newer changes reach the gateway before the answers.
    client.applyEvent(
      { t: "GUILD_UPDATE", data: { id: GUILD, name: "Newest" } },
      0,
    );
    client.applyEvent(
      {
        t: "GUILD_ROLES_UPDATE",
        data: {
          guild_id: GUILD,
          roles: [everyone, { ...helper, name: "Newest" }],
        },
      },
      0,
    );
    for (const answer of answers) {
      answer();
    }
    await Promise.all(requests);
    expect(client.selectedGuild?.name).toBe("Newest");
    expect(client.selectedGuild?.roles.map((role) => role.name)).toEqual([
      "@everyone",
      "Newest",
    ]);
    expect(client.membersByGuild.get(GUILD)?.[0]?.role_ids).toEqual([]);
  });
});

describe("reactions and pins", () => {
  async function clientWithHistory(
    rest: Partial<Record<keyof RestClient, unknown>> = {},
  ) {
    const client = new MellowClient(
      fakeRest({
        ...QUIET_REST,
        listMessages: () => Promise.resolve([message("200")]),
        ...rest,
      }),
    );
    const start = ready();
    client.user = start.user;
    client.applyReady(start);
    await new Promise((resolve) => setTimeout(resolve, 0));
    return client;
  }
  const reactionsOf = (client: MellowClient) =>
    client.messages(GENERAL)[0]?.reactions ?? [];
  const reaction = (userId: string, emoji = "👍") => ({
    channel_id: GENERAL,
    message_id: "200",
    user_id: userId,
    emoji,
  });

  it("count reactions from events, with `me` for the user's own", async () => {
    const client = await clientWithHistory();
    client.applyEvent({ t: "MESSAGE_REACTION_ADD", data: reaction(OTHER) }, 0);
    client.applyEvent({ t: "MESSAGE_REACTION_ADD", data: reaction(ME) }, 0);
    client.applyEvent(
      { t: "MESSAGE_REACTION_ADD", data: reaction(OTHER, "🔥") },
      0,
    );
    expect(reactionsOf(client)).toEqual([
      { emoji: "👍", count: 2, me: true },
      { emoji: "🔥", count: 1, me: false },
    ]);
    client.applyEvent({ t: "MESSAGE_REACTION_REMOVE", data: reaction(ME) }, 0);
    client.applyEvent(
      {
        t: "MESSAGE_REACTION_REMOVE_EMOJI",
        data: { channel_id: GENERAL, message_id: "200", emoji: "🔥" },
      },
      0,
    );
    expect(reactionsOf(client)).toEqual([{ emoji: "👍", count: 1, me: false }]);
    client.applyEvent(
      {
        t: "MESSAGE_REACTION_REMOVE_ALL",
        data: { channel_id: GENERAL, message_id: "200" },
      },
      0,
    );
    expect(reactionsOf(client)).toEqual([]);
  });

  it("take a message's link previews from their event and leave other rows as they were", async () => {
    const client = await clientWithHistory();
    const before = client.messages(GENERAL);
    const preview = {
      id: "900",
      url: "https://example.org/",
      title: "Example",
    };
    client.applyEvent(
      {
        t: "MESSAGE_LINK_PREVIEWS_UPDATE",
        data: {
          channel_id: GENERAL,
          message_id: "200",
          link_previews: [preview],
        },
      },
      0,
    );
    const after = client.messages(GENERAL);
    expect(after[0]?.link_previews).toEqual([preview]);
    expect(after.slice(1)).toEqual(before.slice(1));
    after
      .slice(1)
      .forEach((message, index) => expect(message).toBe(before[index + 1]));
    client.applyEvent(
      {
        t: "MESSAGE_LINK_PREVIEWS_UPDATE",
        data: { channel_id: GENERAL, message_id: "200", link_previews: [] },
      },
      0,
    );
    expect(client.messages(GENERAL)[0]?.link_previews).toEqual([]);
  });

  it("keep link previews over a message update that is not a newer edit", async () => {
    const client = await clientWithHistory();
    const preview = {
      id: "900",
      url: "https://example.org/",
      title: "Example",
    };
    client.applyEvent(
      {
        t: "MESSAGE_LINK_PREVIEWS_UPDATE",
        data: {
          channel_id: GENERAL,
          message_id: "200",
          link_previews: [preview],
        },
      },
      0,
    );
    const cached = client.messages(GENERAL)[0];
    if (!cached) throw new Error("no message");
    client.applyEvent(
      {
        t: "MESSAGE_UPDATE",
        data: { ...cached, pinned: true, link_previews: [] },
      },
      0,
    );
    expect(client.messages(GENERAL)[0]?.link_previews).toEqual([preview]);
    client.applyEvent(
      {
        t: "MESSAGE_UPDATE",
        data: {
          ...cached,
          content: "edited",
          edited_at_unix_milliseconds: 5,
          link_previews: [],
        },
      },
      0,
    );
    expect(client.messages(GENERAL)[0]?.link_previews).toEqual([]);
  });

  it("keep link previews and reactions that arrived before the send's answer", async () => {
    let answer: (sent: Message) => void = () => undefined;
    const client = await clientWithHistory({
      sendMessage: () => new Promise<Message>((resolve) => (answer = resolve)),
    });
    client.selectChannel(GENERAL);
    const sent: Message = { ...message("300"), author: { id: ME, username: "me", display_name: "Me" } };
    const sending = client.sendMessage("https://example.org/");
    const preview = { id: "900", url: "https://example.org/", title: "Example" };
    client.applyEvent({ t: "MESSAGE_CREATE", data: sent }, 0);
    client.applyEvent(
      { t: "MESSAGE_LINK_PREVIEWS_UPDATE", data: { channel_id: GENERAL, message_id: "300", link_previews: [preview] } },
      0,
    );
    client.applyEvent({ t: "MESSAGE_REACTION_ADD", data: { ...reaction(OTHER), message_id: "300" } }, 0);
    answer({ ...sent, nonce: "n" });
    await sending;
    const row = client.messages(GENERAL).find((candidate) => candidate.id === "300");
    expect(row?.link_previews).toEqual([preview]);
    expect(row?.reactions).toEqual([{ emoji: "👍", count: 1, me: false }]);
  });

  it("show the user's reaction at once, count its event once, and undo it if refused", async () => {
    let refuse = false;
    const client = await clientWithHistory({
      addReaction: () =>
        refuse
          ? Promise.reject(new ApiError(403, "MISSING_PERMISSIONS"))
          : Promise.resolve(),
      removeOwnReaction: () => Promise.resolve(),
    });
    const adding = client.toggleReaction(GENERAL, "200", "❤️");
    expect(reactionsOf(client)).toEqual([{ emoji: "❤", count: 1, me: true }]);
    await adding;
    client.applyEvent(
      { t: "MESSAGE_REACTION_ADD", data: reaction(ME, "❤") },
      0,
    );
    expect(reactionsOf(client)).toEqual([{ emoji: "❤", count: 1, me: true }]);

    await client.toggleReaction(GENERAL, "200", "❤");
    expect(reactionsOf(client)).toEqual([]);

    refuse = true;
    const refused = client.toggleReaction(GENERAL, "200", "👍");
    expect(reactionsOf(client)).toEqual([{ emoji: "👍", count: 1, me: true }]);
    await expect(refused).rejects.toBeInstanceOf(ApiError);
    expect(reactionsOf(client)).toEqual([]);
  });

  it("ignore a second click while the first is on its way", async () => {
    let finish: () => void = () => undefined;
    let calls = 0;
    const client = await clientWithHistory({
      addReaction: () => {
        calls += 1;
        return new Promise<void>((resolve) => (finish = resolve));
      },
    });
    const first = client.toggleReaction(GENERAL, "200", "👍");
    await client.toggleReaction(GENERAL, "200", "👍");
    finish();
    await first;
    expect(calls).toBe(1);
    expect(reactionsOf(client)).toEqual([{ emoji: "👍", count: 1, me: true }]);
  });

  it("settle a reaction whose answer was lost from the instance's copy, kept or not", async () => {
    let isKeptByInstance = false;
    const reloads: unknown[] = [];
    const client = await clientWithHistory({
      addReaction: () => Promise.reject(new ApiError(0, "NETWORK")),
      listMessages: (...parameters: unknown[]) => {
        reloads.push(parameters);
        const reactions = isKeptByInstance ? [{ emoji: "👍", count: 1, me: true }] : [];
        return Promise.resolve([{ ...message("200"), reactions }]);
      },
    });
    reloads.length = 0;
    isKeptByInstance = true;
    // The echo came, then the answer was lost: the instance kept the reaction.
    const kept = client.toggleReaction(GENERAL, "200", "👍");
    client.applyEvent({ t: "MESSAGE_REACTION_ADD", data: reaction(ME) }, 0);
    await expect(kept).rejects.toBeInstanceOf(ApiError);
    expect(reactionsOf(client)).toEqual([{ emoji: "👍", count: 1, me: true }]);
    expect(reloads).toEqual([[GENERAL, "201", 1]]);

    // The request never reached the instance: no phantom reaction stays.
    client.applyEvent({ t: "MESSAGE_REACTION_REMOVE", data: reaction(ME) }, 0);
    isKeptByInstance = false;
    await expect(client.toggleReaction(GENERAL, "200", "👍")).rejects.toBeInstanceOf(ApiError);
    expect(reactionsOf(client)).toEqual([]);
  });

  it("undo a reaction whose answer was lost when the instance's copy is out of reach too", async () => {
    let isOffline = false;
    const client = await clientWithHistory({
      addReaction: () => Promise.reject(new ApiError(0, "NETWORK")),
      listMessages: () => (isOffline ? Promise.reject(new ApiError(0, "NETWORK")) : Promise.resolve([message("200")])),
    });
    isOffline = true;
    await expect(client.toggleReaction(GENERAL, "200", "👍")).rejects.toBeInstanceOf(ApiError);
    expect(reactionsOf(client)).toEqual([]);
  });

  it("settle only the emoji whose answer was lost, so another one in flight keeps its state", async () => {
    let isLoaded = false;
    let loseAnswer: () => void = () => undefined;
    const client = await clientWithHistory({
      addReaction: (_channelId: string, _messageId: string, emoji: string) =>
        emoji === "👍"
          ? new Promise((_resolve, reject) => (loseAnswer = () => reject(new ApiError(0, "NETWORK"))))
          : new Promise(() => undefined),
      listMessages: () =>
        Promise.resolve([{ ...message("200"), reactions: isLoaded ? [{ emoji: "👍", count: 1, me: true }] : [] }]),
    });
    isLoaded = true;
    const lost = client.toggleReaction(GENERAL, "200", "👍");
    void client.toggleReaction(GENERAL, "200", "❤");
    loseAnswer();
    await expect(lost).rejects.toBeInstanceOf(ApiError);
    expect(reactionsOf(client)).toEqual([
      { emoji: "👍", count: 1, me: true },
      { emoji: "❤", count: 1, me: true },
    ]);
  });

  describe("polls", () => {
    const poll = (allowsMultipleAnswers: boolean, endedAt?: number) => ({
      question: "Lunch?",
      answers: [
        { id: 1, text: "Pizza", vote_count: 2, me_voted: false },
        { id: 2, text: "Soup", vote_count: 0, me_voted: false },
      ],
      allows_multiple_answers: allowsMultipleAnswers,
      expires_at_unix_milliseconds: 10_000,
      ...(endedAt === undefined ? {} : { ended_at_unix_milliseconds: endedAt }),
    });
    const pollMessage = (
      allowsMultipleAnswers = false,
      endedAt?: number,
    ): Message => ({
      ...message("200"),
      content: "",
      poll: poll(allowsMultipleAnswers, endedAt),
    });
    const countsOf = (client: MellowClient) =>
      client
        .messages(GENERAL)[0]
        ?.poll?.answers.map((answer) => [answer.vote_count, answer.me_voted]);
    const vote = (answerId: number, userId = ME) => ({
      channel_id: GENERAL,
      message_id: "200",
      answer_id: answerId,
      user_id: userId,
    });

    it("move a single choice at once, count its events once, and undo it if refused", async () => {
      let refuse = false;
      const added: number[] = [];
      const client = await clientWithHistory({
        listMessages: () => Promise.resolve([pollMessage()]),
        addPollVote: (_channel: string, _message: string, answerId: number) => {
          added.push(answerId);
          return refuse
            ? Promise.reject(new ApiError(400, "VALIDATION_FAILED"))
            : Promise.resolve();
        },
      });
      await client.choosePollAnswer(GENERAL, "200", 1);
      client.applyEvent({ t: "MESSAGE_POLL_VOTE_ADD", data: vote(1) }, 0);
      expect(countsOf(client)).toEqual([
        [3, true],
        [0, false],
      ]);

      const moving = client.choosePollAnswer(GENERAL, "200", 2);
      expect(countsOf(client)).toEqual([
        [2, false],
        [1, true],
      ]);
      await moving;
      client.applyEvent({ t: "MESSAGE_POLL_VOTE_REMOVE", data: vote(1) }, 0);
      client.applyEvent({ t: "MESSAGE_POLL_VOTE_ADD", data: vote(2) }, 0);
      expect(countsOf(client)).toEqual([
        [2, false],
        [1, true],
      ]);
      // One PUT per move: the instance takes the old vote back itself.
      expect(added).toEqual([1, 2]);

      refuse = true;
      await expect(
        client.choosePollAnswer(GENERAL, "200", 1),
      ).rejects.toBeInstanceOf(ApiError);
      expect(countsOf(client)).toEqual([
        [2, false],
        [1, true],
      ]);
    });

    it("take back every vote of a multiple-choice poll, keeping those the instance removed", async () => {
      let removals = 0;
      const client = await clientWithHistory({
        listMessages: () => Promise.resolve([pollMessage(true)]),
        addPollVote: () => Promise.resolve(),
        removePollVote: () => {
          removals += 1;
          return removals === 2
            ? Promise.reject(new ApiError(429, "RATE_LIMITED"))
            : Promise.resolve();
        },
      });
      await client.choosePollAnswer(GENERAL, "200", 1);
      await client.choosePollAnswer(GENERAL, "200", 2);
      expect(countsOf(client)).toEqual([
        [3, true],
        [1, true],
      ]);
      await expect(
        client.removeOwnPollVotes(GENERAL, "200"),
      ).rejects.toBeInstanceOf(ApiError);
      expect(countsOf(client)).toEqual([
        [2, false],
        [1, true],
      ]);
    });

    it("ignore a vote while the poll's previous change is on its way", async () => {
      let finish: () => void = () => undefined;
      let calls = 0;
      const client = await clientWithHistory({
        listMessages: () => Promise.resolve([pollMessage()]),
        addPollVote: () => {
          calls += 1;
          return new Promise<void>((resolve) => (finish = resolve));
        },
      });
      const first = client.choosePollAnswer(GENERAL, "200", 1);
      await client.choosePollAnswer(GENERAL, "200", 2);
      finish();
      await first;
      expect(calls).toBe(1);
      expect(countsOf(client)).toEqual([
        [3, true],
        [0, false],
      ]);
    });

    it("settle a vote whose answer was lost from the instance's copy, kept or not", async () => {
      let isKeptByInstance = false;
      const keptVote = (answer: { id: number; vote_count: number; me_voted: boolean }) =>
        answer.id === 1 ? { ...answer, vote_count: 3, me_voted: true } : answer;
      const client = await clientWithHistory({
        listMessages: () => {
          const stored = poll(false);
          const answers = isKeptByInstance ? stored.answers.map(keptVote) : stored.answers;
          return Promise.resolve([{ ...pollMessage(), poll: { ...stored, answers } }]);
        },
        addPollVote: () => Promise.reject(new ApiError(0, "NETWORK")),
      });
      isKeptByInstance = true;
      // The echo came, then the answer was lost: the instance kept the vote.
      const kept = client.choosePollAnswer(GENERAL, "200", 1);
      client.applyEvent({ t: "MESSAGE_POLL_VOTE_ADD", data: vote(1) }, 0);
      await expect(kept).rejects.toBeInstanceOf(ApiError);
      expect(countsOf(client)).toEqual([
        [3, true],
        [0, false],
      ]);

      // The request never reached the instance: no phantom vote stays.
      client.applyEvent({ t: "MESSAGE_POLL_VOTE_REMOVE", data: vote(1) }, 0);
      isKeptByInstance = false;
      await expect(client.choosePollAnswer(GENERAL, "200", 1)).rejects.toBeInstanceOf(ApiError);
      expect(countsOf(client)).toEqual([
        [2, false],
        [0, false],
      ]);
    });

    it("undo a vote whose answer was lost when the instance's copy is out of reach too", async () => {
      let isOffline = false;
      const client = await clientWithHistory({
        listMessages: () =>
          isOffline ? Promise.reject(new ApiError(0, "NETWORK")) : Promise.resolve([pollMessage()]),
        addPollVote: () => Promise.reject(new ApiError(0, "NETWORK")),
      });
      isOffline = true;
      await expect(client.choosePollAnswer(GENERAL, "200", 1)).rejects.toBeInstanceOf(ApiError);
      expect(countsOf(client)).toEqual([
        [2, false],
        [0, false],
      ]);
    });

    it("end a poll at once, and keep vote counts over its update", async () => {
      const client = await clientWithHistory({
        listMessages: () => Promise.resolve([pollMessage()]),
        endPoll: () => Promise.resolve(),
      });
      client.applyEvent(
        { t: "MESSAGE_POLL_VOTE_ADD", data: vote(2, OTHER) },
        0,
      );
      const cached = client.messages(GENERAL)[0];
      if (!cached) throw new Error("no message");
      await client.endPoll(cached);
      expect(
        client.messages(GENERAL)[0]?.poll?.ended_at_unix_milliseconds,
      ).toBeTypeOf("number");
      client.applyEvent(
        { t: "MESSAGE_UPDATE", data: pollMessage(false, 5) },
        0,
      );
      expect(
        client.messages(GENERAL)[0]?.poll?.ended_at_unix_milliseconds,
      ).toBe(5);
      expect(countsOf(client)).toEqual([
        [2, false],
        [1, false],
      ]);
    });

    it("send a poll through the outbox with its nonce, alone", async () => {
      const calls: unknown[] = [];
      const client = await clientWithHistory({
        sendMessage: (...parameters: unknown[]) => {
          calls.push(parameters);
          return Promise.resolve({ ...pollMessage(), id: "300" });
        },
      });
      client.selectChannel(GENERAL);
      const newPoll = {
        question: "Lunch?",
        answers: ["Pizza", "Soup"],
        allows_multiple_answers: false,
        duration_hours: 24,
      };
      await client.sendPoll(newPoll);
      expect(calls).toEqual([
        [GENERAL, "", expect.any(String), null, [], newPoll, null, null, null],
      ]);
      expect(client.pendingMessages).toEqual([]);
      expect(
        client.messages(GENERAL).map((candidate) => candidate.id),
      ).toContain("300");
    });
  });

  describe("checklists and progress bars", () => {
    const checklist = (revision: number, isFirstTicked = false) => ({
      title: "Release",
      items: [
        {
          id: 1,
          text: "Tag",
          ...(isFirstTicked ? { checked: { user_id: OTHER, at_unix_milliseconds: 5 } } : {}),
        },
        { id: 2, text: "Deploy" },
      ],
      revision,
    });
    const checklistMessage = (revision = 0, isFirstTicked = false): Message => ({
      ...message("200"),
      content: "",
      checklist: checklist(revision, isFirstTicked),
    });
    const ticksOf = (client: MellowClient) =>
      client.messages(GENERAL)[0]?.checklist?.items.map((item) => item.checked?.user_id ?? null);
    const checklistUpdate = (revision: number, isFirstTicked = false) =>
      ({
        t: "MESSAGE_CHECKLIST_UPDATE",
        data: { channel_id: GENERAL, message_id: "200", checklist: checklist(revision, isFirstTicked) },
      }) as const;

    it("tick at once as the user, take the answer, and keep the newest revision", async () => {
      const client = await clientWithHistory({
        listMessages: () => Promise.resolve([checklistMessage()]),
        setChecklistItemTicked: () => Promise.resolve(checklist(1, true)),
      });
      const ticking = client.toggleChecklistItem(GENERAL, "200", 2);
      expect(ticksOf(client)).toEqual([null, ME]);
      await ticking;
      expect(ticksOf(client)).toEqual([OTHER, null]);
      // A pin's update read before the tick does not undo it.
      client.applyEvent({ t: "MESSAGE_UPDATE", data: { ...checklistMessage(0), pinned: true } }, 0);
      expect(ticksOf(client)).toEqual([OTHER, null]);
      client.applyEvent(checklistUpdate(2), 0);
      expect(ticksOf(client)).toEqual([null, null]);
    });

    it("undo a refused tick, but not over a newer change", async () => {
      let refuse: () => void = () => undefined;
      const client = await clientWithHistory({
        listMessages: () => Promise.resolve([checklistMessage()]),
        setChecklistItemTicked: () =>
          new Promise((_resolve, reject) => {
            refuse = () => reject(new ApiError(403, "MISSING_PERMISSIONS"));
          }),
      });
      const refused = client.toggleChecklistItem(GENERAL, "200", 1);
      refuse();
      await expect(refused).rejects.toBeInstanceOf(ApiError);
      expect(ticksOf(client)).toEqual([null, null]);

      const overtaken = client.toggleChecklistItem(GENERAL, "200", 2);
      client.applyEvent(checklistUpdate(3, true), 0);
      refuse();
      await expect(overtaken).rejects.toBeInstanceOf(ApiError);
      expect(ticksOf(client)).toEqual([OTHER, null]);
    });

    it("settle a tick whose answer was lost from the instance's copy", async () => {
      let isStored = false;
      const client = await clientWithHistory({
        listMessages: () => Promise.resolve([isStored ? checklistMessage(1, true) : checklistMessage()]),
        setChecklistItemTicked: () => Promise.reject(new ApiError(0, "NETWORK")),
      });
      isStored = true;
      await expect(client.toggleChecklistItem(GENERAL, "200", 1)).rejects.toBeInstanceOf(ApiError);
      expect(ticksOf(client)).toEqual([OTHER, null]);
    });

    it("drop a lost tick the instance never got", async () => {
      const client = await clientWithHistory({
        listMessages: () => Promise.resolve([checklistMessage()]),
        setChecklistItemTicked: () => Promise.reject(new ApiError(0, "NETWORK")),
      });
      await expect(client.toggleChecklistItem(GENERAL, "200", 1)).rejects.toBeInstanceOf(ApiError);
      expect(ticksOf(client)).toEqual([null, null]);
    });

    it("send a checklist and a progress bar through the outbox, alone", async () => {
      const calls: unknown[] = [];
      const client = await clientWithHistory({
        sendMessage: (...parameters: unknown[]) => {
          calls.push(parameters);
          return Promise.resolve({ ...checklistMessage(), id: String(300 + calls.length) });
        },
      });
      client.selectChannel(GENERAL);
      const newChecklist = { title: "Release", items: ["Tag"] };
      const newBar = { label: "Sync", value: 3, maximum: 5 };
      await client.sendChecklist(newChecklist);
      await client.sendProgressBar(newBar);
      expect(calls).toEqual([
        [GENERAL, "", expect.any(String), null, [], null, newChecklist, null, null],
        [GENERAL, "", expect.any(String), null, [], null, null, newBar, null],
      ]);
      expect(client.pendingMessages).toEqual([]);
    });

    it("keep the newest progress bar over a late answer", async () => {
      const bar = (value: number, revision: number) => ({ label: "Sync", value, maximum: 5, revision });
      const client = await clientWithHistory({
        listMessages: () => Promise.resolve([{ ...message("200"), content: "", progress_bar: bar(1, 0) }]),
        updateProgressBar: () => Promise.resolve(bar(3, 1)),
      });
      client.applyEvent(
        {
          t: "MESSAGE_PROGRESS_BAR_UPDATE",
          data: { channel_id: GENERAL, message_id: "200", progress_bar: bar(4, 2) },
        },
        0,
      );
      await client.updateProgressBar(GENERAL, "200", { label: "Sync", value: 3, maximum: 5 });
      expect(client.messages(GENERAL)[0]?.progress_bar?.value).toBe(4);
    });
  });

  describe("role menus (ADR-0069)", () => {
    const COLOURS = "500";
    const PINGS = "501";
    const roleMenu = (revision: number, isClosed = false): RoleMenu => ({
      title: "Colours",
      mode: "multiple",
      options: [
        { role_id: COLOURS, label: "Red" },
        { role_id: PINGS, label: "Pings", emoji: "🔔" },
      ],
      ...(isClosed ? { is_closed: true } : {}),
      revision,
    });
    const roleMenuMessage = (revision = 0, isClosed = false): Message => ({
      ...message("200"),
      content: "",
      role_menu: roleMenu(revision, isClosed),
    });
    const roleMenuUpdate = (revision: number, isClosed = false) =>
      ({
        t: "MESSAGE_ROLE_MENU_UPDATE",
        data: { guild_id: GUILD, channel_id: GENERAL, message_id: "200", role_menu: roleMenu(revision, isClosed) },
      }) as const;
    const isClosedNow = (client: MellowClient) => client.messages(GENERAL)[0]?.role_menu?.is_closed === true;

    it("keep the highest revision from events, edits and a pin's update", async () => {
      const client = await clientWithHistory({
        listMessages: () => Promise.resolve([roleMenuMessage()]),
        setRoleMenuClosed: () => Promise.resolve(roleMenu(1, true)),
      });
      client.applyEvent(roleMenuUpdate(2), 0);
      // The close's answer is older than the reopening the event brought.
      await client.setRoleMenuClosed(GENERAL, "200", true);
      expect(isClosedNow(client)).toBe(false);
      client.applyEvent(roleMenuUpdate(3, true), 0);
      expect(isClosedNow(client)).toBe(true);
      // A pin's update read before the close does not undo it.
      client.applyEvent({ t: "MESSAGE_UPDATE", data: { ...roleMenuMessage(2), pinned: true } }, 0);
      expect(isClosedNow(client)).toBe(true);
      expect(client.messages(GENERAL)[0]?.pinned).toBe(true);
      // An equal revision keeps the cached menu, so the row does not render again.
      const cached = client.messages(GENERAL)[0]?.role_menu;
      client.applyEvent(roleMenuUpdate(3, true), 0);
      expect(client.messages(GENERAL)[0]?.role_menu).toBe(cached);
    });

    it("send a role menu through the outbox, alone", async () => {
      const calls: unknown[] = [];
      const client = await clientWithHistory({
        sendMessage: (...parameters: unknown[]) => {
          calls.push(parameters);
          return Promise.resolve({ ...roleMenuMessage(), id: "300" });
        },
      });
      client.selectChannel(GENERAL);
      const newMenu: NewRoleMenu = { title: "Colours", mode: "single", options: [{ role_id: COLOURS, label: "Red" }] };
      await client.sendRoleMenu(newMenu);
      expect(calls).toEqual([[GENERAL, "", expect.any(String), null, [], null, null, null, newMenu]]);
      expect(client.pendingMessages).toEqual([]);
    });

    it("apply the user's roles from a take's answer at once, and from their own member update", async () => {
      const client = await clientWithHistory({
        setRoleMenuRoleTaken: () => Promise.resolve({ role_ids: [COLOURS] }),
      });
      const myRoleIds = () => client.guilds.find((candidate) => candidate.id === GUILD)?.my_role_ids;
      await client.setRoleMenuRoleTaken(GUILD, GENERAL, "200", COLOURS, true);
      expect(myRoleIds()).toEqual([COLOURS]);
      client.applyEvent({ t: "GUILD_MEMBER_UPDATE", data: { guild_id: GUILD, user_id: OTHER, role_ids: [PINGS] } }, 0);
      expect(myRoleIds()).toEqual([COLOURS]);
      client.applyEvent({ t: "GUILD_MEMBER_UPDATE", data: { guild_id: GUILD, user_id: ME, role_ids: [PINGS] } }, 0);
      expect(myRoleIds()).toEqual([PINGS]);
    });

    it("ignore a take's answer when the user's own member update came while it was on the way", async () => {
      let answer: (roles: { role_ids: string[] }) => void = () => undefined;
      const client = await clientWithHistory({
        setRoleMenuRoleTaken: () => new Promise((resolve) => (answer = resolve)),
      });
      const myRoleIds = () => client.guilds.find((candidate) => candidate.id === GUILD)?.my_role_ids;
      const take = client.setRoleMenuRoleTaken(GUILD, GENERAL, "200", COLOURS, true);
      // A later change (a moderator, another session) reached the gateway first.
      client.applyEvent({ t: "GUILD_MEMBER_UPDATE", data: { guild_id: GUILD, user_id: ME, role_ids: [PINGS] } }, 0);
      answer({ role_ids: [COLOURS] });
      await take;
      expect(myRoleIds()).toEqual([PINGS]);
    });

    it("leave the user's roles as they were when a take is refused", async () => {
      const client = await clientWithHistory({
        setRoleMenuRoleTaken: () => Promise.reject(new ApiError(403, "MISSING_PERMISSIONS")),
      });
      await expect(client.setRoleMenuRoleTaken(GUILD, GENERAL, "200", COLOURS, true)).rejects.toBeInstanceOf(ApiError);
      expect(client.guilds.find((candidate) => candidate.id === GUILD)?.my_role_ids).toEqual([]);
    });
  });

  it("keep loaded pins in step with pins, unpins, edits and deletions", async () => {
    const pinned = { ...message("150"), pinned: true };
    const client = await clientWithHistory({
      listPins: () => Promise.resolve([pinned]),
      pinMessage: () => Promise.resolve(),
    });
    await client.loadPins(GENERAL);
    expect(
      client.pinnedMessages(GENERAL).map((candidate) => candidate.id),
    ).toEqual(["150"]);

    await client.setPinned(message("200"), true);
    expect(client.messages(GENERAL)[0]?.pinned).toBe(true);
    expect(
      client.pinnedMessages(GENERAL).map((candidate) => candidate.id),
    ).toEqual(["200", "150"]);

    client.applyEvent(
      { t: "MESSAGE_UPDATE", data: { ...pinned, content: "edited" } },
      0,
    );
    expect(client.pinnedMessages(GENERAL)[1]?.content).toBe("edited");
    client.applyEvent(
      { t: "MESSAGE_UPDATE", data: { ...message("200"), pinned: false } },
      0,
    );
    client.applyEvent(
      { t: "MESSAGE_DELETE", data: { channel_id: GENERAL, id: "150" } },
      0,
    );
    expect(client.pinnedMessages(GENERAL)).toEqual([]);
    expect(client.pinsByChannel.get(GENERAL)?.status).toBe("loaded");
  });

  it("tell a failed pins load, and load again on Try again", async () => {
    let fail = true;
    const client = await clientWithHistory({
      listPins: () =>
        fail ? Promise.reject(new ApiError(0, "NETWORK")) : Promise.resolve([]),
    });
    await client.loadPins(GENERAL);
    expect(client.pinsByChannel.get(GENERAL)?.status).toBe("failed");
    fail = false;
    await client.loadPins(GENERAL, true);
    expect(client.pinsByChannel.get(GENERAL)).toEqual({
      status: "loaded",
      messages: [],
    });
  });
});

describe("reaction and pin edge cases", () => {
  async function clientWithHistory(
    rest: Partial<Record<keyof RestClient, unknown>> = {},
  ) {
    const client = new MellowClient(
      fakeRest({
        ...QUIET_REST,
        listMessages: () => Promise.resolve([message("200")]),
        ...rest,
      }),
    );
    const start = ready();
    client.user = start.user;
    client.applyReady(start);
    await new Promise((resolve) => setTimeout(resolve, 0));
    return client;
  }
  const reaction = (userId: string, emoji = "👍") => ({
    channel_id: GENERAL,
    message_id: "200",
    user_id: userId,
    emoji,
  });

  it("put back a reaction whose removal the instance refused", async () => {
    const client = await clientWithHistory({
      removeOwnReaction: () => Promise.reject(new ApiError(503, "SERVER_BUSY")),
    });
    client.applyEvent({ t: "MESSAGE_REACTION_ADD", data: reaction(ME) }, 0);
    const removing = client.toggleReaction(GENERAL, "200", "👍");
    expect(client.messages(GENERAL)[0]?.reactions).toEqual([]);
    await expect(removing).rejects.toBeInstanceOf(ApiError);
    expect(client.messages(GENERAL)[0]?.reactions).toEqual([
      { emoji: "👍", count: 1, me: true },
    ]);
  });

  it("ignore the removal of the user's own reaction when it is not counted", async () => {
    const client = await clientWithHistory();
    client.applyEvent({ t: "MESSAGE_REACTION_ADD", data: reaction(OTHER) }, 0);
    client.applyEvent({ t: "MESSAGE_REACTION_REMOVE", data: reaction(ME) }, 0);
    expect(client.messages(GENERAL)[0]?.reactions).toEqual([
      { emoji: "👍", count: 1, me: false },
    ]);
  });

  it("count reactions on loaded pins too, and keep them when a pin arrives by MESSAGE_UPDATE", async () => {
    const client = await clientWithHistory({
      listPins: () => Promise.resolve([]),
    });
    await client.loadPins(GENERAL);
    client.applyEvent({ t: "MESSAGE_REACTION_ADD", data: reaction(OTHER) }, 0);
    client.applyEvent(
      { t: "MESSAGE_UPDATE", data: { ...message("200"), pinned: true } },
      0,
    );
    expect(client.pinnedMessages(GENERAL)[0]?.reactions).toEqual([
      { emoji: "👍", count: 1, me: false },
    ]);
    client.applyEvent({ t: "MESSAGE_REACTION_ADD", data: reaction(ME) }, 0);
    expect(client.pinnedMessages(GENERAL)[0]?.reactions).toEqual([
      { emoji: "👍", count: 2, me: true },
    ]);
    expect(client.messages(GENERAL)[0]?.reactions).toEqual([
      { emoji: "👍", count: 2, me: true },
    ]);
  });

  it("ask for the pins again when one changed while they were loading", async () => {
    const answers = [[], [{ ...message("200"), pinned: true }]];
    let requests = 0;
    let answerFirst: () => void = () => undefined;
    const client = await clientWithHistory({
      listPins: () => {
        const answer = answers[requests] ?? [];
        requests += 1;
        return requests === 1
          ? new Promise((resolve) => (answerFirst = () => resolve(answer)))
          : Promise.resolve(answer);
      },
    });
    const loading = client.loadPins(GENERAL);
    client.applyEvent(
      { t: "MESSAGE_UPDATE", data: { ...message("200"), pinned: true } },
      0,
    );
    answerFirst();
    await loading;
    expect(requests).toBe(2);
    expect(client.pinnedMessages(GENERAL).map((pinned) => pinned.id)).toEqual([
      "200",
    ]);
  });
});

describe("unread state and mention counts", () => {
  const CONVERSATION = "500";
  const conversation = {
    id: CONVERSATION,
    recipients: [{ id: OTHER, username: "other", display_name: "Other" }],
    last_message_id: "400",
  };
  const mentioning = (id: string, channelId = RULES): Message => ({
    ...message(id, channelId),
    mention_ids: [ME],
  });
  const flush = () => new Promise((resolve) => setTimeout(resolve, 0));

  /** GENERAL is open and read; RULES was read up to 300, has 310 and 3 unread mentions. */
  async function clientWithUnreadRules(
    rest: Partial<Record<keyof RestClient, unknown>> = {},
  ) {
    const client = new MellowClient(fakeRest({ ...QUIET_REST, ...rest }));
    client.applyReady(
      ready({
        guilds: [guild([channel(GENERAL), channel(RULES)])],
        read_states: [{ channel_id: RULES, last_read_message_id: "300" }],
        direct_message_channels: [conversation],
        channel_unreads: [
          { channel_id: GENERAL, last_message_id: "290", mention_count: 0 },
          { channel_id: RULES, last_message_id: "310", mention_count: 3 },
          {
            channel_id: CONVERSATION,
            last_message_id: "400",
            mention_count: 2,
          },
        ],
      }),
    );
    await flush();
    return client;
  }

  it("show a channel never opened as unread, with its mentions, from Ready", async () => {
    const client = await clientWithUnreadRules();
    expect(client.hasUnread(RULES)).toBe(true);
    expect(client.mentionCount(RULES)).toBe(3);
    expect(client.guildMentionCount(client.guilds[0] as Guild)).toBe(3);
    expect(client.conversationsMentionCount()).toBe(2);
    expect(client.doesServerFindMentions).toBe(true);
  });

  it("keep the unread state and the counts through GUILD_CREATE and CHANNEL_UPDATE", async () => {
    const client = await clientWithUnreadRules();
    client.applyEvent(
      { t: "GUILD_CREATE", data: guild([channel(GENERAL), channel(RULES)]) },
      0,
    );
    client.applyEvent(
      { t: "CHANNEL_UPDATE", data: { ...channel(RULES), name: "renamed" } },
      0,
    );
    expect(client.hasUnread(RULES)).toBe(true);
    expect(client.mentionCount(RULES)).toBe(3);
  });

  it("show a channel read up to its newest message as read", async () => {
    const client = new MellowClient(fakeRest(QUIET_REST));
    client.applyReady(
      ready({
        guilds: [guild([channel(GENERAL), channel(RULES)])],
        read_states: [{ channel_id: RULES, last_read_message_id: "310" }],
        channel_unreads: [
          { channel_id: RULES, last_message_id: "310", mention_count: 0 },
        ],
      }),
    );
    expect(client.hasUnread(RULES)).toBe(false);
    client.applyEvent({ t: "MESSAGE_CREATE", data: message("320", RULES) }, 0);
    expect(client.hasUnread(RULES)).toBe(true);
    expect(client.mentionCount(RULES)).toBe(0);
  });

  it("count a new mention outside the open channel, never one in it or from the user", async () => {
    const client = await clientWithUnreadRules();
    client.applyEvent({ t: "MESSAGE_CREATE", data: mentioning("320") }, 0);
    client.applyEvent({ t: "MESSAGE_CREATE", data: mentioning("320") }, 0);
    client.applyEvent({ t: "MESSAGE_CREATE", data: message("321", RULES) }, 0);
    client.applyEvent(
      {
        t: "MESSAGE_CREATE",
        data: {
          ...mentioning("322"),
          author: { id: ME, username: "me", display_name: "Me" },
        },
      },
      0,
    );
    client.applyEvent(
      { t: "MESSAGE_CREATE", data: mentioning("330", GENERAL) },
      0,
    );
    expect(client.mentionCount(RULES)).toBe(4);
    expect(client.mentionCount(GENERAL)).toBe(0);
  });

  it("count @everyone and the roles the user holds as mentions, not other roles (ADR-0040)", async () => {
    const client = new MellowClient(fakeRest(QUIET_REST));
    client.applyReady(
      ready({
        guilds: [
          {
            ...guild([channel(GENERAL), channel(RULES)]),
            my_role_ids: ["201"],
          },
        ],
        channel_unreads: [
          { channel_id: RULES, last_message_id: "310", mention_count: 0 },
        ],
      }),
    );
    client.applyEvent(
      {
        t: "MESSAGE_CREATE",
        data: { ...message("320", RULES), mention_role_ids: ["202"] },
      },
      0,
    );
    expect(client.mentionCount(RULES)).toBe(0);
    client.applyEvent(
      {
        t: "MESSAGE_CREATE",
        data: { ...message("321", RULES), mention_role_ids: ["201"] },
      },
      0,
    );
    client.applyEvent(
      {
        t: "MESSAGE_CREATE",
        data: { ...message("322", RULES), mention_role_ids: [GUILD] },
      },
      0,
    );
    expect(client.mentionCount(RULES)).toBe(2);
  });

  it("never count a message from a blocked author", async () => {
    const client = await clientWithUnreadRules();
    client.applyEvent(
      {
        t: "RELATIONSHIP_ADD",
        data: {
          user: { id: OTHER, username: "other", display_name: "" },
          kind: "blocked",
          since_unix_milliseconds: 0,
        },
      },
      0,
    );
    client.applyEvent({ t: "MESSAGE_CREATE", data: mentioning("340") }, 0);
    client.applyEvent(
      { t: "MESSAGE_CREATE", data: message("420", CONVERSATION) },
      0,
    );
    expect(client.mentionCount(RULES)).toBe(3);
    expect(client.mentionCount(CONVERSATION)).toBe(2);
  });

  it("count every message from someone else in a conversation", async () => {
    const client = await clientWithUnreadRules();
    client.applyEvent(
      { t: "MESSAGE_CREATE", data: message("410", CONVERSATION) },
      0,
    );
    client.applyEvent(
      {
        t: "MESSAGE_CREATE",
        data: {
          ...message("411", CONVERSATION),
          author: { id: ME, username: "me", display_name: "Me" },
        },
      },
      0,
    );
    expect(client.conversationsMentionCount()).toBe(3);
  });

  it("clear the count when the channel is opened and read", async () => {
    const client = await clientWithUnreadRules({
      listMessages: () => Promise.resolve([mentioning("310")]),
    });
    client.selectChannel(RULES);
    await flush();
    expect(client.mentionCount(RULES)).toBe(0);
    expect(client.hasUnread(RULES)).toBe(false);
    expect(client.guildMentionCount(client.guilds[0] as Guild)).toBe(0);
  });

  it("follow edits that add or remove the user, and deletions, never below zero", async () => {
    const client = await clientWithUnreadRules();
    client.applyEvent({ t: "MESSAGE_CREATE", data: message("320", RULES) }, 0);
    client.applyEvent(
      {
        t: "MESSAGE_UPDATE",
        data: { ...mentioning("320"), edited_at_unix_milliseconds: 1 },
      },
      0,
    );
    expect(client.mentionCount(RULES)).toBe(4);
    client.applyEvent(
      { t: "MESSAGE_UPDATE", data: { ...message("320", RULES, 2) } },
      0,
    );
    expect(client.mentionCount(RULES)).toBe(3);
    client.applyEvent(
      {
        t: "MESSAGE_UPDATE",
        data: { ...mentioning("320"), edited_at_unix_milliseconds: 3 },
      },
      0,
    );
    client.applyEvent(
      { t: "MESSAGE_DELETE", data: { channel_id: RULES, id: "320" } },
      0,
    );
    expect(client.mentionCount(RULES)).toBe(3);
    // Counted in Ready only: the client cannot tell, so the count stays.
    client.applyEvent(
      { t: "MESSAGE_DELETE", data: { channel_id: RULES, id: "305" } },
      0,
    );
    expect(client.mentionCount(RULES)).toBe(3);
  });

  it("count a message Ready already counted once, even when the gateway replays it", async () => {
    const client = await clientWithUnreadRules();
    // 310 was committed while the server built Ready: counted there, then replayed.
    client.applyEvent({ t: "MESSAGE_CREATE", data: mentioning("310") }, 0);
    expect(client.mentionCount(RULES)).toBe(3);
    client.applyEvent(
      { t: "MESSAGE_DELETE", data: { channel_id: RULES, id: "310" } },
      0,
    );
    expect(client.mentionCount(RULES)).toBe(2);
    client.applyEvent({ t: "MESSAGE_CREATE", data: mentioning("311") }, 0);
    expect(client.mentionCount(RULES)).toBe(3);
  });

  it("hand each new message to the notifier once: never a replay Ready counted, never a repeat", async () => {
    const client = await clientWithUnreadRules();
    const handed: string[] = [];
    client.onIncomingMessage = (incoming) => handed.push(incoming.id);
    client.applyEvent({ t: "MESSAGE_CREATE", data: mentioning("310") }, 0);
    client.applyEvent({ t: "MESSAGE_CREATE", data: mentioning("311") }, 0);
    client.applyEvent({ t: "MESSAGE_CREATE", data: mentioning("311") }, 0);
    client.applyEvent(
      {
        t: "MESSAGE_UPDATE",
        data: { ...mentioning("311"), content: "edited" },
      },
      0,
    );
    expect(handed).toEqual(["311"]);
  });

  it("keep a saturated count when a counted message goes", async () => {
    const client = new MellowClient(fakeRest(QUIET_REST));
    client.applyReady(
      ready({
        guilds: [guild([channel(GENERAL), channel(RULES)])],
        channel_unreads: [
          { channel_id: RULES, last_message_id: "310", mention_count: 100 },
        ],
      }),
    );
    await flush();
    client.applyEvent({ t: "MESSAGE_CREATE", data: mentioning("320") }, 0);
    client.applyEvent(
      { t: "MESSAGE_DELETE", data: { channel_id: RULES, id: "320" } },
      0,
    );
    expect(client.mentionCount(RULES)).toBe(101);
  });

  it("leave counts alone for an older server, which highlights mentions on its own", () => {
    const client = new MellowClient(fakeRest(QUIET_REST));
    client.applyReady(ready({ direct_message_channels: [conversation] }));
    expect(client.doesServerFindMentions).toBe(false);
    expect(client.mentionCount(GENERAL)).toBe(0);
    client.applyEvent(
      { t: "MESSAGE_CREATE", data: message("410", CONVERSATION) },
      0,
    );
    client.applyEvent(
      { t: "MESSAGE_CREATE", data: mentioning("411", GENERAL) },
      0,
    );
    expect(client.mentionCount(CONVERSATION)).toBe(0);
    expect(client.mentionCount(GENERAL)).toBe(0);
  });
});

describe("Presence", () => {
  it("reads statuses from Ready, and every online user of an older server as online", () => {
    const client = new MellowClient(fakeRest(QUIET_REST));
    client.applyReady(
      ready({
        online_user_ids: [OTHER],
        presences: [
          { user_id: OTHER, status: "do_not_disturb", custom_status: "Focus" },
        ],
      }),
    );
    expect(client.presenceOf(OTHER)).toBe("do_not_disturb");
    expect(client.customStatusOf(OTHER)).toBe("Focus");

    client.applyReady(ready({ online_user_ids: [OTHER] }));
    expect(client.presenceOf(OTHER)).toBe("online");
    expect(client.customStatusOf(OTHER)).toBeNull();
  });

  it("follows presence updates, offline dropping the custom status", () => {
    const client = new MellowClient(fakeRest(QUIET_REST));
    client.applyReady(ready());
    expect(client.presenceOf(OTHER)).toBe("offline");
    client.applyEvent(
      {
        t: "PRESENCE_UPDATE",
        data: { user_id: OTHER, status: "idle", custom_status: "Lunch" },
      },
      0,
    );
    expect(client.presenceOf(OTHER)).toBe("idle");
    expect(client.customStatusOf(OTHER)).toBe("Lunch");
    client.applyEvent(
      { t: "PRESENCE_UPDATE", data: { user_id: OTHER, status: "offline" } },
      0,
    );
    expect(client.presenceOf(OTHER)).toBe("offline");
    expect(client.customStatusOf(OTHER)).toBeNull();
  });

  it("shows the signed-in user their own pick, invisible as offline", async () => {
    const me = ready().user;
    const client = new MellowClient(
      fakeRest({
        ...QUIET_REST,
        updatePresence: (status: string, customStatus: string | null) =>
          Promise.resolve({ ...me, status, custom_status: customStatus }),
      }),
    );
    client.user = me;
    client.applyReady(ready());
    expect(client.presenceOf(ME)).toBe("online");
    await client.updatePresence("invisible", "  Hidden  ");
    expect(client.user?.custom_status).toBe("Hidden");
    expect(client.presenceOf(ME)).toBe("offline");
    expect(client.customStatusOf(ME)).toBeNull();
    await client.updatePresence("idle", "   ");
    expect(client.presenceOf(ME)).toBe("idle");
    expect(client.user?.custom_status).toBeNull();
  });

  it("takes the signed-in user's pick from another device", () => {
    const client = new MellowClient(fakeRest(QUIET_REST));
    client.user = { ...ready().user, custom_status: "Old" };
    client.applyReady(ready());
    client.applyEvent(
      {
        t: "PRESENCE_UPDATE",
        data: { user_id: ME, status: "idle", custom_status: "Lunch" },
      },
      0,
    );
    expect(client.user?.status).toBe("idle");
    expect(client.user?.custom_status).toBe("Lunch");
    client.applyEvent(
      { t: "PRESENCE_UPDATE", data: { user_id: ME, status: "offline" } },
      0,
    );
    expect(client.user?.status).toBe("invisible");
    expect(client.user?.custom_status).toBe("Lunch");
    expect(client.presenceOf(ME)).toBe("offline");
  });
});

describe("Friends", () => {
  const relationshipWith = (
    id: string,
    kind: Relationship["kind"],
    name = `user${id}`,
  ): Relationship => ({
    user: { id, username: name, display_name: "" },
    kind,
    since_unix_milliseconds: 0,
  });

  it("follow Ready, gateway events and the answers to the user's own actions", async () => {
    const sentTo: string[] = [];
    const client = new MellowClient(
      fakeRest({
        ...QUIET_REST,
        sendFriendRequest: (target: { username: string }) => {
          sentTo.push(target.username);
          return Promise.resolve(
            relationshipWith("30", "outgoing_request", target.username),
          );
        },
        setRelationship: (userId: string, kind: "friend" | "blocked") =>
          Promise.resolve(relationshipWith(userId, kind)),
        removeRelationship: () => Promise.resolve(),
      }),
    );
    client.applyReady(
      ready({
        relationships: [
          relationshipWith("20", "incoming_request"),
          relationshipWith("21", "friend", "zoe"),
          relationshipWith("22", "friend", "anna"),
        ],
      }),
    );
    expect(client.incomingRequestCount()).toBe(1);
    expect(
      client
        .relationshipsOfKind("friend")
        .map((relationship) => relationship.user.username),
    ).toEqual(["anna", "zoe"]);

    await client.acceptFriendRequest("20");
    await client.sendFriendRequest({ username: "  carol " });
    await client.blockUser("22");
    await client.removeRelationship("21");
    client.applyEvent(
      {
        t: "RELATIONSHIP_ADD",
        data: relationshipWith("40", "incoming_request"),
      },
      0,
    );
    client.applyEvent({ t: "RELATIONSHIP_REMOVE", data: { user_id: "30" } }, 0);
    client.applyEvent(
      {
        t: "USER_UPDATE",
        data: { id: "20", username: "renamed", display_name: "" },
      },
      0,
    );

    expect(sentTo).toEqual(["carol"]);
    expect(client.relationshipByUserId.get("20")?.kind).toBe("friend");
    expect(client.isBlocked("22")).toBe(true);
    expect(client.relationshipByUserId.has("21")).toBe(false);
    expect(client.relationshipByUserId.has("30")).toBe(false);
    expect(client.incomingRequestCount()).toBe(1);
    expect(client.relationshipByUserId.get("20")?.user.username).toBe(
      "renamed",
    );
  });

  it("open at Home without a conversation, as Discord's Home opens Friends", () => {
    const client = new MellowClient(fakeRest(QUIET_REST));
    expect(client.isFriendsSpaceOpen).toBe(false);
    const conversation = {
      id: "500",
      recipients: [{ id: OTHER, username: "other", display_name: "" }],
      last_message_id: "501",
    };
    client.applyReady(
      ready({ guilds: [], direct_message_channels: [conversation] }),
    );
    expect(client.selectedChannelId).toBeNull();
    expect(client.isFriendsSpaceOpen).toBe(true);
    client.selectGuild(null, "500");
    expect(client.isFriendsSpaceOpen).toBe(false);
    client.selectGuild(null, null);
    expect(client.isFriendsSpaceOpen).toBe(true);
  });

  it("stay open across a new Ready, and take over when the open conversation is gone", () => {
    const client = new MellowClient(fakeRest(QUIET_REST));
    const conversation = {
      id: "500",
      recipients: [{ id: OTHER, username: "other", display_name: "" }],
      last_message_id: "501",
    };
    client.applyReady(ready({ direct_message_channels: [conversation] }));
    expect(client.selectedGuildId).toBe(GUILD);
    client.selectGuild(null, null);
    client.applyReady(ready({ direct_message_channels: [conversation] }));
    expect(client.isFriendsSpaceOpen).toBe(true);

    client.selectGuild(null, "500");
    expect(client.isFriendsSpaceOpen).toBe(false);
    client.applyReady(ready({ direct_message_channels: [] }));
    expect(client.selectedGuildId).toBeNull();
    expect(client.isFriendsSpaceOpen).toBe(true);
  });

  it("count a removal already done elsewhere as done, and report other refusals", async () => {
    let refusal = new ApiError(404, "NOT_FOUND");
    const client = new MellowClient(
      fakeRest({
        ...QUIET_REST,
        removeRelationship: () => Promise.reject(refusal),
      }),
    );
    client.applyReady(
      ready({
        relationships: [
          relationshipWith("21", "friend"),
          relationshipWith("22", "blocked"),
        ],
      }),
    );
    await client.removeRelationship("21");
    expect(client.relationshipByUserId.has("21")).toBe(false);

    refusal = new ApiError(429, "RATE_LIMITED");
    await expect(client.removeRelationship("22")).rejects.toBe(refusal);
    expect(client.isBlocked("22")).toBe(true);
  });

  it("start empty with an older server", () => {
    const client = new MellowClient(fakeRest(QUIET_REST));
    client.applyReady(ready());
    expect(client.relationshipByUserId.size).toBe(0);
  });
});

describe("Group conversations", () => {
  const group = (
    id: string,
    recipientIds: string[],
    name = "",
  ): DirectMessageChannel => ({
    id,
    recipients: recipientIds.map((recipientId) => ({
      id: recipientId,
      username: `user${recipientId}`,
      display_name: "",
    })),
    last_message_id: null,
    owner_id: ME,
    name,
  });

  it("open one person's conversation, or a new group for several, then follow its changes", async () => {
    const calls: string[] = [];
    const client = new MellowClient(
      fakeRest({
        ...QUIET_REST,
        openDirectMessage: (userId: string) => {
          calls.push(`open:${userId}`);
          return Promise.resolve({
            id: "600",
            recipients: [],
            last_message_id: null,
          });
        },
        createGroupConversation: (recipientIds: string[], name: string) => {
          calls.push(`group:${recipientIds.join(",")}:${name}`);
          return Promise.resolve(group("700", recipientIds, name));
        },
        removeGroupParticipant: () => Promise.resolve(),
      }),
    );
    client.applyReady(ready());

    await client.startConversation(["20"]);
    await client.startConversation(["20", "21"], "  Trip ");
    expect(calls).toEqual(["open:20", "group:20,21:Trip"]);
    expect(client.selectedChannelId).toBe("700");

    client.applyEvent(
      {
        t: "DIRECT_MESSAGE_CHANNEL_UPDATE",
        data: group("700", ["20", "21", "22"], "Trip"),
      },
      0,
    );
    expect(
      client.conversations.find((channel) => channel.id === "700")?.recipients,
    ).toHaveLength(3);

    await client.leaveGroupConversation("700");
    expect(client.conversations.some((channel) => channel.id === "700")).toBe(
      false,
    );
    expect(client.selectedChannelId).toBeNull();
    expect(client.isFriendsSpaceOpen).toBe(true);
    expect(client.closedConversation).toMatchObject({
      reason: "left",
      conversation: { id: "700", name: "Trip" },
    });
  });

  it("never bring back a group whose delete event came before the answer to a rename or an add", async () => {
    const answers: (() => void)[] = [];
    const client = new MellowClient(
      fakeRest({
        ...QUIET_REST,
        renameGroupConversation: (channelId: string, name: string) =>
          new Promise((resolve) =>
            answers.push(() => resolve(group(channelId, ["20", "21"], name))),
          ),
        addGroupParticipant: (channelId: string, userId: string) =>
          new Promise((resolve) =>
            answers.push(() => resolve(group(channelId, ["20", "21", userId]))),
          ),
      }),
    );
    client.applyReady(
      ready({ direct_message_channels: [group("860", ["20", "21"])] }),
    );
    const renaming = client.renameGroupConversation("860", "Trip");
    const adding = client.addGroupParticipant("860", "22");
    client.applyEvent(
      { t: "DIRECT_MESSAGE_CHANNEL_DELETE", data: { id: "860" } },
      0,
    );
    for (const answer of answers) {
      answer();
    }
    await Promise.all([renaming, adding]);
    expect(client.conversations).toEqual([]);
  });

  it("take someone the owner removed out of the group at once", async () => {
    const client = new MellowClient(
      fakeRest({
        ...QUIET_REST,
        removeGroupParticipant: () => Promise.resolve(),
      }),
    );
    client.applyReady(
      ready({
        direct_message_channels: [group("850", ["20", "21", "22"], "Trip")],
      }),
    );
    await client.removeGroupParticipant("850", "21");
    expect(
      client.conversations[0]?.recipients.map((recipient) => recipient.id),
    ).toEqual(["20", "22"]);
    expect(client.conversations[0]?.name).toBe("Trip");
  });

  it("drop a group the user was removed from, and say so only when it was open", () => {
    const client = new MellowClient(fakeRest(QUIET_REST));
    client.applyReady(
      ready({
        direct_message_channels: [
          group("800", ["20", "21"]),
          group("801", ["20", "22"]),
        ],
      }),
    );
    client.applyEvent(
      { t: "DIRECT_MESSAGE_CHANNEL_DELETE", data: { id: "801" } },
      0,
    );
    expect(client.closedConversation).toBeNull();

    client.selectGuild(null, "800");
    client.applyEvent(
      { t: "DIRECT_MESSAGE_CHANNEL_DELETE", data: { id: "800" } },
      0,
    );
    expect(client.conversations).toEqual([]);
    expect(client.isFriendsSpaceOpen).toBe(true);
    expect(client.closedConversation).toMatchObject({
      reason: "removed",
      conversation: { id: "800" },
    });
  });

  it("count leaving as leaving when the gateway's delete comes before the instance's answer", async () => {
    let answer: () => void = () => undefined;
    const client = new MellowClient(
      fakeRest({
        ...QUIET_REST,
        removeGroupParticipant: () =>
          new Promise<void>((resolve) => (answer = resolve)),
      }),
    );
    client.applyReady(
      ready({ direct_message_channels: [group("900", ["20", "21"])] }),
    );
    client.selectGuild(null, "900");
    const leaving = client.leaveGroupConversation("900");
    client.applyEvent(
      { t: "DIRECT_MESSAGE_CHANNEL_DELETE", data: { id: "900" } },
      0,
    );
    answer();
    await leaving;
    expect(client.closedConversation?.reason).toBe("left");
  });
  it("archive a conversation, bring it back with a new message, and delete or leave as the instance decides", async () => {
    const calls: string[] = [];
    const client = new MellowClient(
      fakeRest({
        ...QUIET_REST,
        setConversationArchived: (channelId: string, isArchived: boolean) => {
          calls.push(`${isArchived ? "archive" : "unarchive"} ${channelId}`);
          return Promise.resolve();
        },
        deleteConversation: (channelId: string) => {
          calls.push(`delete ${channelId}`);
          return Promise.resolve();
        },
        removeGroupParticipant: (channelId: string, userId: string) => {
          calls.push(`leave ${channelId} ${userId}`);
          return Promise.resolve();
        },
      }),
    );
    client.applyReady(
      ready({
        direct_message_channels: [
          group("950", ["20", "21"]),
          { ...group("951", ["20", "21"]), owner_id: OTHER },
          { ...group("952", ["20"]), owner_id: undefined },
        ],
      }),
    );

    await client.setConversationArchived("950", true);
    expect(client.conversations.find((row) => row.id === "950")?.is_archived).toBe(true);
    client.applyEvent({ t: "MESSAGE_CREATE", data: message("960", "950") }, 0);
    expect(client.conversations.find((row) => row.id === "950")?.is_archived).toBe(false);
    // Another device archived it: the gateway's update says so.
    client.applyEvent({ t: "DIRECT_MESSAGE_CHANNEL_UPDATE", data: { ...group("952", ["20"]), owner_id: undefined, is_archived: true } }, 0);
    expect(client.conversations.find((row) => row.id === "952")?.is_archived).toBe(true);

    client.selectGuild(null, "952");
    expect(await client.removeConversation("952")).toBe("delete-for-everyone");
    expect(client.closedConversation?.reason).toBe("deleted");
    expect(await client.removeConversation("951")).toBe("leave-group");
    expect(await client.removeConversation("950")).toBe("delete-for-everyone");
    expect(calls).toEqual(["archive 950", "delete 952", `leave 951 ${ME}`, "delete 950"]);
    expect(client.conversations).toEqual([]);
  });

  it("never let a late archive answer hide a conversation a new message brought back", async () => {
    let answer: () => void = () => undefined;
    const client = new MellowClient(
      fakeRest({
        ...QUIET_REST,
        setConversationArchived: () => new Promise<void>((resolve) => (answer = resolve)),
      }),
    );
    client.applyReady(ready({ direct_message_channels: [group("980", ["20"])] }));
    const archiving = client.setConversationArchived("980", true);
    client.applyEvent({ t: "MESSAGE_CREATE", data: message("981", "980") }, 0);
    answer();
    await archiving;
    expect(client.conversations.find((row) => row.id === "980")?.is_archived).toBe(false);
  });

  it("say a conversation someone else deleted was deleted", () => {
    const client = new MellowClient(fakeRest(QUIET_REST));
    client.applyReady(ready({ direct_message_channels: [group("970", ["20"])] }));
    client.selectGuild(null, "970");
    client.applyEvent({ t: "DIRECT_MESSAGE_CHANNEL_DELETE", data: { id: "970", is_deleted_for_everyone: true } }, 0);
    expect(client.closedConversation?.reason).toBe("deleted");
  });
  it("create an invite and leave a server for the server given, not the open one", async () => {
    const invited: string[] = [];
    const left: string[] = [];
    const other = { ...guild([channel("202")]), id: "200" };
    const client = new MellowClient(
      fakeRest({
        ...QUIET_REST,
        createInvite: (guildId: string) => {
          invited.push(guildId);
          return Promise.resolve({ code: `code-${guildId}` });
        },
        leaveGuild: (guildId: string) => {
          left.push(guildId);
          return Promise.resolve();
        },
      }),
    );
    client.applyReady(ready({ guilds: [guild(), other] }));
    expect(client.selectedGuildId).toBe(GUILD);

    expect(
      (
        await client.createInvite("200", {
          maxUses: null,
          expiresInSeconds: null,
        })
      ).code,
    ).toBe("code-200");
    expect(invited).toEqual(["200"]);

    await client.leaveServer("200");
    expect(left).toEqual(["200"]);
    expect(client.guilds.map((candidate) => candidate.id)).toEqual([GUILD]);
    expect(client.selectedGuildId).toBe(GUILD);
  });

  it("leave the open server and move to another one", async () => {
    const other = { ...guild([channel("202")]), id: "200" };
    const client = new MellowClient(
      fakeRest({ ...QUIET_REST, leaveGuild: () => Promise.resolve() }),
    );
    client.applyReady(ready({ guilds: [guild(), other] }));
    await client.leaveServer(GUILD);
    expect(client.selectedGuildId).toBe("200");
  });

  it("keep the server when leaving fails", async () => {
    const client = new MellowClient(
      fakeRest({
        ...QUIET_REST,
        leaveGuild: () => Promise.reject(new ApiError(500, "SERVER_BUSY")),
      }),
    );
    client.applyReady(ready());
    await expect(client.leaveServer(GUILD)).rejects.toBeInstanceOf(ApiError);
    expect(client.guilds).toHaveLength(1);
  });
});

describe("Custom emoji", () => {
  const party = { id: "500", name: "party", is_animated: false };
  const parrot = { id: "501", name: "parrot", is_animated: true };

  it("follow the instance's list, older instances having none", () => {
    const client = new MellowClient(fakeRest(QUIET_REST));
    client.applyReady(ready());
    expect(client.emojisOf(GUILD)).toEqual([]);
    client.applyEvent(
      {
        t: "GUILD_EMOJIS_UPDATE",
        data: { guild_id: GUILD, emojis: [party, parrot] },
      },
      0,
    );
    expect(client.emojisOf(GUILD)).toEqual([party, parrot]);
    client.applyEvent(
      { t: "GUILD_EMOJIS_UPDATE", data: { guild_id: "999", emojis: [party] } },
      0,
    );
    expect(client.emojisOf("999")).toEqual([]);
  });

  it("are known by id across servers, the same map until a list changes", () => {
    const client = new MellowClient(fakeRest(QUIET_REST));
    client.applyReady(ready({ guilds: [{ ...guild(), emojis: [party] }] }));
    const known = client.knownCustomEmojis;
    expect([...known.values()]).toEqual([party]);
    client.applyEvent(
      { t: "GUILD_ROLES_UPDATE", data: { guild_id: GUILD, roles: [] } },
      0,
    );
    expect(client.knownCustomEmojis).toBe(known);
    client.applyEvent(
      {
        t: "GUILD_EMOJIS_UPDATE",
        data: { guild_id: GUILD, emojis: [party, parrot] },
      },
      0,
    );
    expect(client.knownCustomEmojis).not.toBe(known);
    expect(client.knownCustomEmojis.get(parrot.id)).toEqual(parrot);
  });

  it("show a creation or deletion at once, and a rename with the gateway's list", async () => {
    const calls: unknown[][] = [];
    const client = new MellowClient(
      fakeRest({
        ...QUIET_REST,
        createEmoji: (...args: unknown[]) => {
          calls.push(["create", ...args]);
          return Promise.resolve(parrot);
        },
        renameEmoji: (...args: unknown[]) => {
          calls.push(["rename", ...args]);
          return Promise.resolve({ ...party, name: "fiesta" });
        },
        deleteEmoji: (...args: unknown[]) => {
          calls.push(["delete", ...args]);
          return Promise.resolve();
        },
      }),
    );
    client.applyReady(ready({ guilds: [{ ...guild(), emojis: [party] }] }));
    const file = new File(["gif"], "parrot.gif");

    expect(await client.createEmoji(GUILD, "parrot", file)).toEqual(parrot);
    expect(client.emojisOf(GUILD)).toEqual([party, parrot]);
    client.applyEvent(
      {
        t: "GUILD_EMOJIS_UPDATE",
        data: { guild_id: GUILD, emojis: [party, parrot] },
      },
      0,
    );
    await client.createEmoji(GUILD, "parrot", file);
    expect(client.emojisOf(GUILD)).toEqual([party, parrot]);

    await client.renameEmoji(GUILD, party.id, "fiesta");
    expect(client.emojisOf(GUILD).map((emoji) => emoji.name)).toEqual([
      "party",
      "parrot",
    ]);
    const renamedParty = { ...party, name: "fiesta" };
    client.applyEvent(
      {
        t: "GUILD_EMOJIS_UPDATE",
        data: { guild_id: GUILD, emojis: [renamedParty, parrot] },
      },
      0,
    );
    expect(client.emojisOf(GUILD).map((emoji) => emoji.name)).toEqual([
      "fiesta",
      "parrot",
    ]);
    await client.deleteEmoji(GUILD, parrot.id);
    expect(client.emojisOf(GUILD).map((emoji) => emoji.id)).toEqual([party.id]);
    expect(calls).toEqual([
      ["create", GUILD, "parrot", file],
      ["create", GUILD, "parrot", file],
      ["rename", GUILD, party.id, "fiesta"],
      ["delete", GUILD, parrot.id],
    ]);
  });

  it("stay as they were when the instance refuses", async () => {
    const client = new MellowClient(
      fakeRest({
        ...QUIET_REST,
        deleteEmoji: () =>
          Promise.reject(new ApiError(403, "MISSING_PERMISSIONS")),
      }),
    );
    client.applyReady(ready({ guilds: [{ ...guild(), emojis: [party] }] }));
    await expect(client.deleteEmoji(GUILD, party.id)).rejects.toBeInstanceOf(
      ApiError,
    );
    expect(client.emojisOf(GUILD)).toEqual([party]);
  });
});

describe("Message search", () => {
  it("passes the query on with this browser's offset east of UTC", async () => {
    const calls: unknown[][] = [];
    const results = {
      hits: [],
      total_count: 0,
      total_count_is_lower_bound: false,
      channel_facets: [],
      author_facets: [],
    };
    const client = new MellowClient(
      fakeRest({
        searchMessages: (...parameters: unknown[]) => {
          calls.push(parameters);
          return Promise.resolve(results);
        },
      }),
    );
    const answer = await client.searchMessages(GUILD, {
      q: "pizza",
      sort: "newest",
    });
    expect(answer).toBe(results);
    expect(calls).toEqual([
      [
        GUILD,
        {
          q: "pizza",
          sort: "newest",
          utc_offset_minutes: -new Date().getTimezoneOffset() || 0,
        },
      ],
    ]);
  });
});

describe("Reaching a message far back", () => {
  /** A channel of `count` messages with ids 1000 and up, served like the instance: `limit` at most, oldest first. */
  function historyOf(count: number, requests: (string | undefined)[] = []) {
    const all = Array.from({ length: count }, (_, index) =>
      message(String(1000 + index)),
    );
    return (_channelId: string, before?: string, limit = 50) => {
      requests.push(before);
      const older = before
        ? all.filter((candidate) => Number(candidate.id) < Number(before))
        : all;
      return Promise.resolve(older.slice(-limit));
    };
  }

  it("loads older pages until the message is cached, without leaving a gap", async () => {
    const requests: (string | undefined)[] = [];
    const client = new MellowClient(
      fakeRest({ ...QUIET_REST, listMessages: historyOf(200, requests) }),
    );
    client.applyReady(ready());
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(await client.loadHistoryUntilMessage(GENERAL, "1020")).toBe(
      "loaded",
    );
    const ids = client.messages(GENERAL).map((cached) => Number(cached.id));
    expect(ids[0]).toBeLessThanOrEqual(1020);
    expect(ids).toEqual(
      Array.from({ length: ids.length }, (_, index) => (ids[0] ?? 0) + index),
    );
    // The first page is the usual 50; the jump asks for 100 at a time.
    expect(requests).toEqual([undefined, "1150", "1050"]);
  });

  it("says the message is missing once an older one or the start is cached", async () => {
    const client = new MellowClient(
      fakeRest({ ...QUIET_REST, listMessages: historyOf(30) }),
    );
    client.applyReady(ready());
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(await client.loadHistoryUntilMessage(GENERAL, "999")).toBe(
      "missing",
    );
  });

  it("reaches a message 900 back in 9 requests", async () => {
    const requests: (string | undefined)[] = [];
    const client = new MellowClient(
      fakeRest({ ...QUIET_REST, listMessages: historyOf(1_000, requests) }),
    );
    client.applyReady(ready());
    await new Promise((resolve) => setTimeout(resolve, 0));
    requests.length = 0;
    expect(await client.loadHistoryUntilMessage(GENERAL, "1050")).toBe(
      "loaded",
    );
    expect(requests).toHaveLength(9);
  });

  it("knows the start is cached from a page shorter than the 100 it asked for", async () => {
    const client = new MellowClient(
      fakeRest({ ...QUIET_REST, listMessages: historyOf(230) }),
    );
    client.applyReady(ready());
    await new Promise((resolve) => setTimeout(resolve, 0));
    // 1180 to 1229 first, then 1080 to 1179, then the last 80.
    expect(await client.loadHistoryUntilMessage(GENERAL, "1000")).toBe(
      "loaded",
    );
    expect(client.reachedStartChannelIds.has(GENERAL)).toBe(true);
  });

  it("keeps only the newest 500 of the open channel once the reader is back at the latest", async () => {
    const client = new MellowClient(
      fakeRest({ ...QUIET_REST, listMessages: historyOf(700) }),
    );
    client.applyReady(ready());
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(await client.loadHistoryUntilMessage(GENERAL, "1000")).toBe(
      "loaded",
    );
    expect(client.messages(GENERAL)).toHaveLength(700);
    expect(client.reachedStartChannelIds.has(GENERAL)).toBe(true);
    client.noteReaderAtLatest(RULES);
    expect(client.messages(GENERAL)).toHaveLength(700);
    client.noteReaderAtLatest(GENERAL);
    expect(client.messages(GENERAL).map((cached) => cached.id)[0]).toBe("1200");
    expect(client.messages(GENERAL)).toHaveLength(500);
    expect(client.reachedStartChannelIds.has(GENERAL)).toBe(false);
  });

  it("keeps the open channel at 500 while new messages arrive at the latest, never while reading older ones", async () => {
    const client = new MellowClient(
      fakeRest({ ...QUIET_REST, listMessages: historyOf(700) }),
    );
    client.applyReady(ready());
    await new Promise((resolve) => setTimeout(resolve, 0));
    client.noteReaderAtLatest(GENERAL);
    // Going to an older message loads pages on the way: none of them is trimmed.
    expect(await client.loadHistoryUntilMessage(GENERAL, "1000")).toBe("loaded");
    client.applyEvent({ t: "MESSAGE_CREATE", data: message("1700") }, 0);
    expect(client.messages(GENERAL)).toHaveLength(701);

    client.noteReaderAtLatest(GENERAL);
    client.applyEvent({ t: "MESSAGE_CREATE", data: message("1701") }, 0);
    expect(client.messages(GENERAL)).toHaveLength(500);
    expect(client.messages(GENERAL).at(-1)?.id).toBe("1701");

    client.noteReaderAwayFromLatest(GENERAL);
    client.applyEvent({ t: "MESSAGE_CREATE", data: message("1702") }, 0);
    expect(client.messages(GENERAL)).toHaveLength(501);

    // Another channel opened, then this one again: its list says where the reader is.
    client.noteReaderAtLatest(GENERAL);
    client.selectChannel(RULES);
    client.selectChannel(GENERAL);
    client.applyEvent({ t: "MESSAGE_CREATE", data: message("1703") }, 0);
    expect(client.messages(GENERAL)).toHaveLength(501);
  });

  it("gives up 1 000 messages back, and stops for a channel that is not open", async () => {
    const client = new MellowClient(
      fakeRest({ ...QUIET_REST, listMessages: historyOf(2_000) }),
    );
    client.applyReady(ready());
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(await client.loadHistoryUntilMessage(GENERAL, "1000")).toBe(
      "too-far",
    );
    expect(await client.loadHistoryUntilMessage(RULES, "1000")).toBe("left");
  });
});

describe("Voice states", () => {
  const LOUNGE = "104";
  const STAGE = "105";
  const voiceChannel = (id: string): Channel => ({
    ...channel(id),
    kind: "voice",
  });
  const voiceState = (
    userId: string,
    channelId: string,
    overrides: Partial<VoiceState> = {},
  ): VoiceState => ({
    user_id: userId,
    guild_id: GUILD,
    channel_id: channelId,
    self_mute: false,
    self_deaf: false,
    suppressed: false,
    ...overrides,
  });

  /** A peer connection whose ICE the test turns on, so the session reaches "connected" offline. */
  function connectablePeer() {
    let onIceChange = () => {};
    const peer = {
      iceGatheringState: "complete",
      iceConnectionState: "new",
      signalingState: "stable",
      localDescription: { sdp: "offer" },
      addTransceiver: () => ({
        sender: { replaceTrack: () => Promise.resolve() },
      }),
      createOffer: () => Promise.resolve({ type: "offer", sdp: "offer" }),
      setLocalDescription: () => Promise.resolve(),
      addEventListener: (type: string, listener: () => void) => {
        if (type === "iceconnectionstatechange") {
          onIceChange = listener;
        }
      },
      removeEventListener: () => {},
      getStats: () => Promise.resolve(new Map()),
      close: () => {},
      connect() {
        peer.iceConnectionState = "connected";
        onIceChange();
      },
    };
    return peer;
  }

  function voiceClient() {
    const peer = connectablePeer();
    const cues: string[] = [];
    const noiseSuppressorLoads = { count: 0 };
    // The cast is limited to this fake peer, which implements what the session calls.
    const client = new MellowClient(fakeRest(QUIET_REST), {
      createPeerConnection: () => peer as unknown as RTCPeerConnection,
      requestMicrophone: () =>
        Promise.reject(new TypeError("no microphone in tests")),
      prepareNoiseSuppressor: () => {
        noiseSuppressorLoads.count += 1;
        return Promise.resolve(null);
      },
      processMicrophone: () => Promise.resolve(null),
      playTrack: () => ({
        setGain: () => {},
        setOutputDevice: () => {},
        stop: () => {},
      }),
      meterLevel: () => null,
      amplify: () => null,
      listDevices: () => Promise.resolve([]),
      watchDevices: () => () => {},
      storage: () => null,
      requestScreen: () => Promise.reject(new TypeError("no screen in tests")),
      requestCamera: () => Promise.reject(new TypeError("no camera in tests")),
      listCameras: () => Promise.resolve([]),
      requestSoundSource: () =>
        Promise.reject(new TypeError("no sound source in tests")),
      codecPreferences: () => null,
    });
    client.voice.onCue = (cue) => cues.push(cue);
    client.applyReady(
      ready({
        guilds: [
          guild([channel(GENERAL), voiceChannel(LOUNGE), voiceChannel(STAGE)]),
        ],
        voice_states: [voiceState(OTHER, LOUNGE), voiceState("3", "999")],
        voice_enabled: true,
      }),
    );
    return { client, peer, cues, noiseSuppressorLoads };
  }

  it("takes who is where from Ready, leaving out channels this reader cannot see", () => {
    const { client, noiseSuppressorLoads } = voiceClient();
    expect(client.voice.isVoiceEnabledOnInstance).toBe(true);
    // The instance has voice, but RNNoise stays out of the start (the shell preloads it later).
    expect(noiseSuppressorLoads.count).toBe(0);
    expect(
      client.voiceParticipants(LOUNGE).map((state) => state.user_id),
    ).toEqual([OTHER]);
    expect(client.voiceStatesByUserId.has("3")).toBe(false);
  });

  it("never opens a voice channel as the first channel of a server", () => {
    const client = new MellowClient(fakeRest(QUIET_REST));
    client.applyReady(
      ready({
        guilds: [
          guild([{ ...voiceChannel(LOUNGE), position: 0 }, channel(GENERAL)]),
        ],
      }),
    );
    expect(client.selectedChannelId).toBe(GENERAL);
    // An instance that does not say voice is on (an older one) has none.
    expect(client.voice.isVoiceEnabledOnInstance).toBe(false);
  });

  it("follows moves in join order, and drops speaking with the move", () => {
    const { client } = voiceClient();
    client.applyEvent(
      {
        t: "VOICE_STATE_UPDATE",
        data: { voice_state: voiceState("3", STAGE) },
      },
      0,
    );
    client.applyEvent(
      {
        t: "VOICE_STATE_UPDATE",
        data: { voice_state: voiceState("4", STAGE) },
      },
      0,
    );
    client.applyEvent(
      {
        t: "SPEAKING",
        data: {
          guild_id: GUILD,
          channel_id: LOUNGE,
          user_id: OTHER,
          speaking: true,
        },
      },
      0,
    );
    expect(client.speakingUserIds.has(OTHER)).toBe(true);
    client.applyEvent(
      {
        t: "VOICE_STATE_UPDATE",
        data: { voice_state: voiceState(OTHER, STAGE) },
      },
      0,
    );
    expect(client.voiceParticipants(LOUNGE)).toEqual([]);
    expect(
      client.voiceParticipants(STAGE).map((state) => state.user_id),
    ).toEqual(["3", "4", OTHER]);
    expect(client.speakingUserIds.has(OTHER)).toBe(false);
  });

  it("keeps a mute change in place and ignores a late delete for a channel already left", () => {
    const { client } = voiceClient();
    client.applyEvent(
      {
        t: "VOICE_STATE_UPDATE",
        data: { voice_state: voiceState(OTHER, LOUNGE, { self_mute: true }) },
      },
      0,
    );
    expect(client.voiceStatesByUserId.get(OTHER)?.self_mute).toBe(true);
    client.applyEvent(
      {
        t: "VOICE_STATE_UPDATE",
        data: { voice_state: voiceState(OTHER, STAGE) },
      },
      0,
    );
    client.applyEvent(
      {
        t: "VOICE_STATE_DELETE",
        data: { guild_id: GUILD, channel_id: LOUNGE, user_id: OTHER },
      },
      0,
    );
    expect(
      client.voiceParticipants(STAGE).map((state) => state.user_id),
    ).toEqual([OTHER]);
    client.applyEvent(
      {
        t: "VOICE_STATE_DELETE",
        data: { guild_id: GUILD, channel_id: STAGE, user_id: OTHER },
      },
      0,
    );
    expect(client.voiceStatesByUserId.size).toBe(0);
  });

  it("lights speaking only for someone in that channel", () => {
    const { client } = voiceClient();
    client.applyEvent(
      {
        t: "SPEAKING",
        data: {
          guild_id: GUILD,
          channel_id: STAGE,
          user_id: OTHER,
          speaking: true,
        },
      },
      0,
    );
    expect(client.speakingUserIds.size).toBe(0);
    client.applyEvent(
      {
        t: "SPEAKING",
        data: {
          guild_id: GUILD,
          channel_id: LOUNGE,
          user_id: OTHER,
          speaking: true,
        },
      },
      0,
    );
    client.applyEvent(
      {
        t: "SPEAKING",
        data: {
          guild_id: GUILD,
          channel_id: LOUNGE,
          user_id: OTHER,
          speaking: false,
        },
      },
      0,
    );
    expect(client.speakingUserIds.size).toBe(0);
  });

  it("forgets the people of a deleted channel, and someone gone where the reader cannot see", () => {
    const { client } = voiceClient();
    client.applyEvent(
      {
        t: "VOICE_STATE_UPDATE",
        data: { voice_state: voiceState("3", STAGE) },
      },
      0,
    );
    client.applyEvent(
      { t: "CHANNEL_DELETE", data: { guild_id: GUILD, id: LOUNGE } },
      0,
    );
    expect(client.voiceStatesByUserId.has(OTHER)).toBe(false);
    client.applyEvent(
      {
        t: "VOICE_STATE_UPDATE",
        data: { voice_state: voiceState("3", "999") },
      },
      0,
    );
    expect(client.voiceStatesByUserId.has("3")).toBe(false);
  });

  it("plays a sound and reads out who joins or leaves your channel, only once connected", async () => {
    const { client, peer, cues } = voiceClient();
    client.applyEvent(
      {
        t: "VOICE_STATE_UPDATE",
        data: { voice_state: voiceState("3", LOUNGE) },
      },
      0,
    );
    expect(cues).toEqual([]);
    await client.voice.join(LOUNGE);
    peer.connect();
    expect(client.voice.phase).toBe("connected");
    client.applyEvent(
      {
        t: "VOICE_STATE_UPDATE",
        data: { voice_state: voiceState("4", LOUNGE) },
      },
      0,
    );
    client.applyEvent(
      {
        t: "VOICE_STATE_UPDATE",
        data: { voice_state: voiceState("3", STAGE) },
      },
      0,
    );
    client.applyEvent(
      {
        t: "VOICE_STATE_UPDATE",
        data: { voice_state: voiceState(ME, LOUNGE) },
      },
      0,
    );
    expect(cues).toEqual(["self-join", "peer-join", "peer-leave"]);
    expect(client.voiceAnnouncement).toBe(`Someone left c${LOUNGE}.`);
  });

  describe("soundboard", () => {
    const HORN = {
      id: "900",
      name: "horn",
      emoji: "📯",
      duration_milliseconds: 800,
    };
    const CLAP = { id: "901", name: "clap", duration_milliseconds: 300 };

    async function connectedWithSounds(
      permissions: bigint = (1n << 1n) |
        (1n << 18n) |
        (1n << 19n) |
        (1n << 20n),
    ) {
      const { client, peer, cues } = voiceClient();
      const played: [string, string, string | null][] = [];
      client.onSound = (soundId, playerId, fallbackCue) =>
        played.push([soundId, playerId, fallbackCue]);
      client.applyEvent(
        {
          t: "GUILD_SOUNDS_UPDATE",
          data: { guild_id: GUILD, sounds: [HORN, CLAP] },
        },
        0,
      );
      client.applyEvent(
        {
          t: "GUILD_CREATE",
          data: { ...client.guilds[0]!, my_permissions: String(permissions) },
        },
        0,
      );
      await client.voice.join(LOUNGE);
      peer.connect();
      return { client, cues, played };
    }

    it("keeps the server's list and your join sound from the gateway", () => {
      const { client } = voiceClient();
      client.applyEvent(
        { t: "GUILD_SOUNDS_UPDATE", data: { guild_id: GUILD, sounds: [HORN] } },
        0,
      );
      client.applyEvent(
        {
          t: "MY_JOIN_SOUND_UPDATE",
          data: { guild_id: GUILD, sound_id: HORN.id },
        },
        0,
      );
      expect(client.soundsOf(GUILD)).toEqual([HORN]);
      expect(client.guilds[0]?.my_join_sound_id).toBe(HORN.id);
      client.applyEvent(
        {
          t: "MY_JOIN_SOUND_UPDATE",
          data: { guild_id: GUILD, sound_id: null },
        },
        0,
      );
      expect(client.guilds[0]?.my_join_sound_id).toBeNull();
    });

    it("plays sounds of your channel, shows the player's emoji, and skips them deafened or muted for you", async () => {
      const { client, played } = await connectedWithSounds();
      client.applyEvent(
        {
          t: "VOICE_SOUND_PLAYED",
          data: { channel_id: LOUNGE, user_id: OTHER, sound_id: HORN.id },
        },
        0,
      );
      client.applyEvent(
        {
          t: "VOICE_SOUND_PLAYED",
          data: { channel_id: STAGE, user_id: "3", sound_id: CLAP.id },
        },
        0,
      );
      expect(played).toEqual([[HORN.id, OTHER, null]]);
      expect(client.soundIndicators.get(OTHER)).toEqual({
        soundId: HORN.id,
        guildId: GUILD,
      });
      expect(client.soundIndicators.has("3")).toBe(false);

      client.voice.togglePersonMuted(OTHER);
      client.applyEvent(
        {
          t: "VOICE_SOUND_PLAYED",
          data: { channel_id: LOUNGE, user_id: OTHER, sound_id: CLAP.id },
        },
        0,
      );
      client.voice.togglePersonMuted(OTHER);
      client.voice.toggleDeafened();
      client.applyEvent(
        {
          t: "VOICE_SOUND_PLAYED",
          data: { channel_id: LOUNGE, user_id: OTHER, sound_id: CLAP.id },
        },
        0,
      );
      expect(played).toEqual([[HORN.id, OTHER, null]]);
      // Still shown: who played what is not sound.
      expect(client.soundIndicators.get(OTHER)?.soundId).toBe(CLAP.id);
    });

    it("waits 2 s after your own sound, from the instance's echo", async () => {
      const { client } = await connectedWithSounds();
      expect(client.soundboardBlock(10_000)).toBeNull();
      client.applyEvent(
        {
          t: "VOICE_SOUND_PLAYED",
          data: { channel_id: LOUNGE, user_id: ME, sound_id: HORN.id },
        },
        10_000,
      );
      expect(client.soundboardBlock(11_999)).toBe("cooling-down");
      expect(client.soundboardBlock(12_000)).toBeNull();
    });

    it("greys the soundboard without its permission, without Speak, deafened, or not connected", async () => {
      const { client } = await connectedWithSounds(
        (1n << 1n) | (1n << 18n) | (1n << 19n),
      );
      expect(client.soundboardBlock(0)).toBe("no-permission");
      expect(client.playSound(HORN.id, 0)).toBe(false);
      const speechless = await connectedWithSounds(
        (1n << 1n) | (1n << 18n) | (1n << 20n),
      );
      expect(speechless.client.soundboardBlock(0)).toBe("cannot-speak");
      const allowed = await connectedWithSounds();
      allowed.client.voice.toggleDeafened();
      expect(allowed.client.soundboardBlock(0)).toBe("deafened");
      expect(voiceClient().client.soundboardBlock(0)).toBe("not-connected");
    });

    it("plays a newcomer's join sound instead of the chime, else the chime", async () => {
      const { client, cues, played } = await connectedWithSounds();
      client.applyEvent(
        {
          t: "VOICE_STATE_UPDATE",
          data: {
            voice_state: voiceState("3", LOUNGE, { join_sound_id: HORN.id }),
          },
        },
        0,
      );
      client.applyEvent(
        {
          t: "VOICE_STATE_UPDATE",
          data: {
            voice_state: voiceState("4", LOUNGE, { join_sound_id: "404" }),
          },
        },
        0,
      );
      expect(played).toEqual([[HORN.id, "3", "peer-join"]]);
      expect(cues).toEqual(["self-join", "peer-join"]);
      expect(client.soundIndicators.get("3")?.soundId).toBe(HORN.id);
    });

    it("plays a join sound once per arrival, not again when the newcomer mutes", async () => {
      const { client, cues, played } = await connectedWithSounds();
      const arrival = voiceState("3", LOUNGE, { join_sound_id: HORN.id });
      client.applyEvent(
        { t: "VOICE_STATE_UPDATE", data: { voice_state: arrival } },
        0,
      );
      client.applyEvent(
        {
          t: "VOICE_STATE_UPDATE",
          data: { voice_state: { ...arrival, self_mute: true } },
        },
        0,
      );
      expect(played).toEqual([[HORN.id, "3", "peer-join"]]);
      expect(cues).toEqual(["self-join"]);
    });

    it("plays a join sound for a move into your channel, and nothing for an arrival elsewhere", async () => {
      const { client, cues, played } = await connectedWithSounds();
      client.applyEvent(
        {
          t: "VOICE_STATE_UPDATE",
          data: {
            voice_state: voiceState("3", STAGE, { join_sound_id: HORN.id }),
          },
        },
        0,
      );
      expect(played).toEqual([]);
      expect(cues).toEqual(["self-join"]);
      client.applyEvent(
        {
          t: "VOICE_STATE_UPDATE",
          data: {
            voice_state: voiceState("3", LOUNGE, { join_sound_id: HORN.id }),
          },
        },
        0,
      );
      expect(played).toEqual([[HORN.id, "3", "peer-join"]]);
    });

    it("plays nothing for someone already there when Ready came", async () => {
      const { client, cues, played } = await connectedWithSounds();
      client.applyEvent(
        {
          t: "VOICE_STATE_UPDATE",
          data: {
            voice_state: voiceState(OTHER, LOUNGE, { join_sound_id: HORN.id }),
          },
        },
        0,
      );
      expect(played).toEqual([]);
      expect(cues).toEqual(["self-join"]);
    });

    it("finds your own join sound once your state is in the channel", async () => {
      const { client } = await connectedWithSounds();
      expect(client.startOwnJoinSound()).toBeNull();
      client.applyEvent(
        {
          t: "VOICE_STATE_UPDATE",
          data: {
            voice_state: voiceState(ME, LOUNGE, { join_sound_id: CLAP.id }),
          },
        },
        0,
      );
      expect(client.startOwnJoinSound()).toBe(CLAP.id);
      expect(client.soundIndicators.get(ME)?.soundId).toBe(CLAP.id);
    });

    it("adds, edits and deletes sounds, and clears a deleted join sound", async () => {
      const created = {
        id: "902",
        name: "tada",
        emoji: null,
        duration_milliseconds: 1_000,
      };
      const requests: unknown[][] = [];
      const client = new MellowClient(
        fakeRest({
          ...QUIET_REST,
          createSound: (...args: unknown[]) => (
            requests.push(["create", ...args]),
            Promise.resolve(created)
          ),
          updateSound: (...args: unknown[]) => (
            requests.push(["update", ...args]),
            Promise.resolve({ ...created, name: "ta-da", emoji: "🎉" })
          ),
          deleteSound: (...args: unknown[]) => (
            requests.push(["delete", ...args]),
            Promise.resolve()
          ),
          setJoinSound: (...args: unknown[]) => (
            requests.push(["join", ...args]),
            Promise.resolve()
          ),
        }),
      );
      client.applyReady(ready());
      const wav = new Blob(["x"]);
      await client.createSound(GUILD, "tada", null, wav);
      // The gateway's list arriving first is not doubled.
      client.applyEvent(
        {
          t: "GUILD_SOUNDS_UPDATE",
          data: { guild_id: GUILD, sounds: [created] },
        },
        0,
      );
      await client.createSound(GUILD, "tada", null, wav);
      expect(client.soundsOf(GUILD)).toEqual([created]);
      await client.updateSound(GUILD, created.id, "ta-da", "🎉");
      expect(client.soundsOf(GUILD)[0]?.name).toBe("ta-da");
      await client.setJoinSound(GUILD, created.id);
      expect(client.guilds[0]?.my_join_sound_id).toBe(created.id);
      await client.deleteSound(GUILD, created.id);
      expect(client.soundsOf(GUILD)).toEqual([]);
      expect(client.guilds[0]?.my_join_sound_id).toBeNull();
      expect(requests[0]).toEqual(["create", GUILD, "tada", null, wav]);
      expect(requests.map((request) => request[0])).toEqual([
        "create",
        "create",
        "update",
        "join",
        "delete",
      ]);
    });
  });

  it("routes the instance's refusals to the voice connection", async () => {
    const { client } = voiceClient();
    await client.voice.join(LOUNGE);
    client.applyEvent(
      {
        t: "VOICE_JOIN_REFUSED",
        data: {
          channel_id: LOUNGE,
          offer_id: client.voice.currentOfferId,
          reason: "missing_permissions",
        },
      },
      0,
    );
    expect(client.voice.problem).toEqual({
      kind: "refused",
      channelId: LOUNGE,
      reason: "missing_permissions",
    });
  });
});

describe("Read state sends", () => {
  beforeEach(() => {
    vi.useFakeTimers();
  });
  afterEach(() => {
    vi.useRealTimers();
  });

  /** Read positions as the instance hears them; `refuse` answers the next ones 429. */
  function readStateServer() {
    const server = { sent: [] as string[], refuse: false };
    const rest = {
      ...QUIET_REST,
      listMessages: () => Promise.resolve([message("200")]),
      acknowledge: (_channelId: string, messageId: string) => {
        if (server.refuse) {
          return Promise.reject(new ApiError(429, "RATE_LIMITED"));
        }
        server.sent.push(messageId);
        return Promise.resolve();
      },
    };
    return { server, rest };
  }

  it("sends a busy channel's newest read position once per second at most", async () => {
    const { server, rest } = readStateServer();
    const client = new MellowClient(fakeRest(rest));
    client.applyReady(ready());
    await vi.advanceTimersByTimeAsync(1_000);
    expect(server.sent).toEqual(["200"]);
    for (let index = 0; index < 50; index += 1) {
      client.applyEvent(
        { t: "MESSAGE_CREATE", data: message(String(300 + index)) },
        Date.now(),
      );
      // Read here at once, whatever the server has heard so far.
      expect(client.lastReadByChannel.get(GENERAL)).toBe(String(300 + index));
      await vi.advanceTimersByTimeAsync(200);
    }
    await vi.advanceTimersByTimeAsync(1_000);
    expect(server.sent.length - 1).toBeLessThanOrEqual(10);
    expect(server.sent.at(-1)).toBe("349");
  });

  it("keeps a refused position for the next send and never moves the local one back", async () => {
    const { server, rest } = readStateServer();
    const client = new MellowClient(fakeRest(rest));
    client.applyReady(
      ready({ guilds: [guild([channel(GENERAL), channel(RULES)])] }),
    );
    await vi.advanceTimersByTimeAsync(1_000);
    server.refuse = true;
    client.applyEvent(
      { t: "MESSAGE_CREATE", data: message("201") },
      Date.now(),
    );
    await vi.advanceTimersByTimeAsync(1_000);
    expect(client.lastReadByChannel.get(GENERAL)).toBe("201");
    server.refuse = false;
    // Switching channels sends at once, the refused position included.
    client.selectChannel(RULES);
    await vi.advanceTimersByTimeAsync(0);
    expect(server.sent).toEqual(["200", "201"]);
  });

  it("drops a position the server refuses for good instead of sending it again", async () => {
    const sent: string[] = [];
    let refusal: ApiError | null = null;
    const rest = {
      ...QUIET_REST,
      listMessages: () => Promise.resolve([message("200")]),
      acknowledge: (channelId: string, messageId: string) => {
        sent.push(`${channelId}:${messageId}`);
        return refusal ? Promise.reject(refusal) : Promise.resolve();
      },
    };
    const client = new MellowClient(fakeRest(rest));
    client.applyReady(
      ready({ guilds: [guild([channel(GENERAL), channel(RULES)])] }),
    );
    await vi.advanceTimersByTimeAsync(1_000);
    // The message read was deleted before the send went out.
    refusal = new ApiError(404, "NOT_FOUND");
    client.applyEvent(
      { t: "MESSAGE_CREATE", data: message("201") },
      Date.now(),
    );
    await vi.advanceTimersByTimeAsync(1_000);
    refusal = null;
    client.selectChannel(RULES);
    client.noteTabHidden();
    await vi.advanceTimersByTimeAsync(1_000);
    expect(sent.filter((entry) => entry.startsWith(`${GENERAL}:`))).toEqual([
      `${GENERAL}:200`,
      `${GENERAL}:201`,
    ]);
  });

  it("sends at once when the tab hides, and keeps an unsent read through a Ready", async () => {
    const { server, rest } = readStateServer();
    const client = new MellowClient(fakeRest(rest));
    client.applyReady(ready());
    await vi.advanceTimersByTimeAsync(0);
    client.noteTabHidden();
    expect(server.sent).toEqual(["200"]);
    client.applyEvent(
      { t: "MESSAGE_CREATE", data: message("201") },
      Date.now(),
    );
    client.applyReady(
      ready({
        read_states: [{ channel_id: GENERAL, last_read_message_id: "200" }],
      }),
    );
    expect(client.lastReadByChannel.get(GENERAL)).toBe("201");
    await vi.advanceTimersByTimeAsync(1_000);
    expect(server.sent).toEqual(["200", "201"]);
  });
});

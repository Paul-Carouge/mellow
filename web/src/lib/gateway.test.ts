import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import {
  GatewayConnection,
  type GatewayUpdate,
  NETWORK_CHANGE_HEARTBEAT_ACKNOWLEDGEMENT_TIMEOUT_MILLISECONDS,
} from "./gateway";

const HEARTBEAT_INTERVAL_MILLISECONDS = 30_000;

/** Records every socket opened, so a test can close one as the network would. */
class FakeWebSocket extends EventTarget {
  static readonly OPEN = 1;
  static opened: FakeWebSocket[] = [];
  readyState = 0;
  readonly sentFrames: unknown[] = [];

  constructor(readonly url: string) {
    super();
    FakeWebSocket.opened.push(this);
  }

  send(frame: string): void {
    this.sentFrames.push(JSON.parse(frame));
  }

  close(): void {}

  /** Opens the socket and delivers a server frame, as the instance would. */
  receive(frame: object): void {
    this.readyState = FakeWebSocket.OPEN;
    this.dispatchEvent(new MessageEvent("message", { data: JSON.stringify(frame) }));
  }

  dropByNetwork(): void {
    this.dispatchEvent(new Event("close"));
  }
}

/** The page's visibility, which a phone flips when the app goes to the background or comes back. */
class FakeDocument extends EventTarget {
  visibilityState: DocumentVisibilityState = "visible";

  show(): void {
    this.visibilityState = "visible";
    this.dispatchEvent(new Event("visibilitychange"));
  }

  hide(): void {
    this.visibilityState = "hidden";
    this.dispatchEvent(new Event("visibilitychange"));
  }
}

describe("GatewayConnection", () => {
  let fakeWindow: EventTarget;
  let fakeDocument: FakeDocument;

  beforeEach(() => {
    vi.useFakeTimers();
    FakeWebSocket.opened = [];
    fakeWindow = new EventTarget();
    fakeDocument = new FakeDocument();
    vi.stubGlobal("WebSocket", FakeWebSocket);
    vi.stubGlobal("window", fakeWindow);
    vi.stubGlobal("document", fakeDocument);
    vi.stubGlobal("location", { protocol: "https:", host: "mellow.example" });
  });

  afterEach(() => {
    vi.useRealTimers();
    vi.unstubAllGlobals();
  });

  /** A gateway that lost its first socket after `ready` and waits out its backoff. */
  function gatewayWaitingToReconnect(): GatewayConnection {
    const gateway = new GatewayConnection("", () => {}, () => Promise.resolve(false));
    gateway.open();
    FakeWebSocket.opened[0]!.dropByNetwork();
    expect(FakeWebSocket.opened).toHaveLength(1);
    return gateway;
  }

  it("reconnects at once when the network comes back instead of waiting out the backoff", () => {
    gatewayWaitingToReconnect();

    fakeWindow.dispatchEvent(new Event("online"));

    expect(FakeWebSocket.opened).toHaveLength(2);
    // The cancelled backoff timer does not open a third socket later.
    vi.runOnlyPendingTimers();
    expect(FakeWebSocket.opened).toHaveLength(2);
  });

  it("ignores the network coming back while a socket is already open", () => {
    const gateway = new GatewayConnection("", () => {}, () => Promise.resolve(false));
    gateway.open();

    fakeWindow.dispatchEvent(new Event("online"));

    expect(FakeWebSocket.opened).toHaveLength(1);
  });

  it("reconnects at once when asked instead of waiting out the backoff", () => {
    const gateway = gatewayWaitingToReconnect();

    gateway.reconnectNow();

    expect(FakeWebSocket.opened).toHaveLength(2);
    vi.runOnlyPendingTimers();
    expect(FakeWebSocket.opened).toHaveLength(2);
  });

  it("does not open a second socket when asked to reconnect while one is opening", () => {
    const gateway = new GatewayConnection("", () => {}, () => Promise.resolve(false));
    gateway.open();

    gateway.reconnectNow();

    expect(FakeWebSocket.opened).toHaveLength(1);
  });

  it("ignores the network coming back once the backoff timer has already reopened", () => {
    gatewayWaitingToReconnect();
    vi.advanceTimersToNextTimer();
    expect(FakeWebSocket.opened).toHaveLength(2);

    fakeWindow.dispatchEvent(new Event("online"));

    expect(FakeWebSocket.opened).toHaveLength(2);
  });

  /** A gateway attached to a session on its first socket: `hello` then `ready` came back. */
  function attachedGateway(onUpdate: (update: GatewayUpdate) => void = () => {}): GatewayConnection {
    const gateway = new GatewayConnection("", onUpdate, () => Promise.resolve(false));
    gateway.open();
    const socket = FakeWebSocket.opened[0]!;
    socket.receive({ op: "hello", d: { heartbeat_interval_milliseconds: HEARTBEAT_INTERVAL_MILLISECONDS } });
    socket.receive({ op: "ready", d: { session_id: "session" } });
    return gateway;
  }

  it("resumes on a new socket when an open one does not answer a heartbeat after a network change", () => {
    attachedGateway();
    const firstSocket = FakeWebSocket.opened[0]!;

    fakeWindow.dispatchEvent(new Event("online"));

    // The check goes out at once, without waiting for the next regular heartbeat.
    expect(firstSocket.sentFrames.at(-1)).toEqual({ op: "heartbeat" });
    expect(FakeWebSocket.opened).toHaveLength(1);
    vi.advanceTimersByTime(NETWORK_CHANGE_HEARTBEAT_ACKNOWLEDGEMENT_TIMEOUT_MILLISECONDS);
    vi.advanceTimersToNextTimer();
    expect(FakeWebSocket.opened).toHaveLength(2);
    const secondSocket = FakeWebSocket.opened[1]!;
    secondSocket.receive({ op: "hello", d: { heartbeat_interval_milliseconds: HEARTBEAT_INTERVAL_MILLISECONDS } });
    expect(secondSocket.sentFrames).toEqual([
      { op: "resume", d: { token: "", session_id: "session", last_sequence: 0 } },
    ]);
  });

  it("keeps an open socket that answers the heartbeat sent after a network change", () => {
    attachedGateway();
    const socket = FakeWebSocket.opened[0]!;

    fakeWindow.dispatchEvent(new Event("online"));
    socket.receive({ op: "heartbeat_ack" });
    vi.advanceTimersByTime(NETWORK_CHANGE_HEARTBEAT_ACKNOWLEDGEMENT_TIMEOUT_MILLISECONDS + 1);

    expect(FakeWebSocket.opened).toHaveLength(1);
  });

  it("says when it checks the open socket after a network change and when the socket answers", () => {
    const kinds: string[] = [];
    attachedGateway((update) => kinds.push(update.kind));
    const socket = FakeWebSocket.opened[0]!;

    fakeWindow.dispatchEvent(new Event("online"));
    expect(kinds.at(-1)).toBe("checking-link");
    socket.receive({ op: "heartbeat_ack" });
    expect(kinds.at(-1)).toBe("link-answered");

    // A regular heartbeat's ack confirms nothing new.
    vi.advanceTimersByTime(HEARTBEAT_INTERVAL_MILLISECONDS);
    socket.receive({ op: "heartbeat_ack" });
    expect(kinds.filter((kind) => kind === "link-answered")).toHaveLength(1);
  });

  it("keeps an open socket when a regular heartbeat tick falls inside the network change check", () => {
    attachedGateway();
    const socket = FakeWebSocket.opened[0]!;
    vi.advanceTimersByTime(HEARTBEAT_INTERVAL_MILLISECONDS - 1_000);

    fakeWindow.dispatchEvent(new Event("online"));
    // The regular tick fires while the check still waits for its ack.
    vi.advanceTimersByTime(2_000);
    socket.receive({ op: "heartbeat_ack" });
    vi.advanceTimersByTime(NETWORK_CHANGE_HEARTBEAT_ACKNOWLEDGEMENT_TIMEOUT_MILLISECONDS);

    expect(FakeWebSocket.opened).toHaveLength(1);
  });

  it("stops listening for the network once closed", () => {
    const gateway = gatewayWaitingToReconnect();
    gateway.close();

    fakeWindow.dispatchEvent(new Event("online"));

    expect(FakeWebSocket.opened).toHaveLength(1);
  });

  it("resumes on a new socket at once when the page shows again after a silence longer than a heartbeat", () => {
    attachedGateway();
    fakeDocument.hide();
    // A frozen page runs no timer: only the clock moves while the phone sleeps.
    vi.setSystemTime(Date.now() + 10 * 60_000);

    fakeDocument.show();

    expect(FakeWebSocket.opened).toHaveLength(2);
    const secondSocket = FakeWebSocket.opened[1]!;
    secondSocket.receive({ op: "hello", d: { heartbeat_interval_milliseconds: HEARTBEAT_INTERVAL_MILLISECONDS } });
    expect(secondSocket.sentFrames).toEqual([
      { op: "resume", d: { token: "", session_id: "session", last_sequence: 0 } },
    ]);
  });

  it("checks the open socket with a heartbeat when the page shows again after a short background", () => {
    attachedGateway();
    const socket = FakeWebSocket.opened[0]!;
    fakeDocument.hide();
    vi.setSystemTime(Date.now() + 5_000);

    fakeDocument.show();

    expect(socket.sentFrames.at(-1)).toEqual({ op: "heartbeat" });
    expect(FakeWebSocket.opened).toHaveLength(1);
    socket.receive({ op: "heartbeat_ack" });
    vi.advanceTimersByTime(NETWORK_CHANGE_HEARTBEAT_ACKNOWLEDGEMENT_TIMEOUT_MILLISECONDS + 1);
    expect(FakeWebSocket.opened).toHaveLength(1);
  });

  it("reconnects at once when the page shows again while waiting out the backoff", () => {
    gatewayWaitingToReconnect();
    fakeDocument.hide();

    fakeDocument.show();

    expect(FakeWebSocket.opened).toHaveLength(2);
  });

  it("does nothing when the page is hidden", () => {
    gatewayWaitingToReconnect();

    fakeDocument.hide();

    expect(FakeWebSocket.opened).toHaveLength(1);
  });

  it("resumes at once when the page comes back from the back-forward cache", () => {
    attachedGateway();
    vi.setSystemTime(Date.now() + 10 * 60_000);

    fakeWindow.dispatchEvent(Object.assign(new Event("pageshow"), { persisted: true }));

    expect(FakeWebSocket.opened).toHaveLength(2);
  });

  it("checks the open socket when the phone switches networks without going offline", () => {
    const connection = new EventTarget();
    vi.stubGlobal("navigator", { connection });
    attachedGateway();
    const socket = FakeWebSocket.opened[0]!;

    connection.dispatchEvent(new Event("change"));

    expect(socket.sentFrames.at(-1)).toEqual({ op: "heartbeat" });
  });

  it("stops listening for the page showing again once closed", () => {
    const gateway = gatewayWaitingToReconnect();
    gateway.close();

    fakeDocument.show();

    expect(FakeWebSocket.opened).toHaveLength(1);
  });
});

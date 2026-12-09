import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { BROWSER_VOICE_PORTS, keepAudioContextRunning, limitNoiseSuppressor } from "./voice-browser";
import { NOISE_SUPPRESSOR_ATTENUATION_LIMIT_DECIBELS, noiseSuppressorStageOf } from "./voice-processing";

/** The few Web Audio and media element members playback uses. */
class FakeAudioContext extends EventTarget {
  static created: FakeAudioContext[] = [];
  state = "running";
  isClosed = false;
  constructor() {
    super();
    FakeAudioContext.created.push(this);
  }
  createMediaStreamDestination() {
    return { stream: {} };
  }
  createMediaStreamSource() {
    return { connect: (node: unknown) => node, disconnect: () => {} };
  }
  createGain() {
    return { gain: { value: 1 }, connect: (node: unknown) => node, disconnect: () => {} };
  }
  close() {
    this.isClosed = true;
    return Promise.resolve();
  }
}

class FakeAudio {
  static created: FakeAudio[] = [];
  autoplay = false;
  muted = false;
  volume = 1;
  srcObject: unknown = null;
  paused = true;
  plays = 0;
  constructor() {
    FakeAudio.created.push(this);
  }
  play() {
    this.plays += 1;
    this.paused = false;
    return Promise.resolve();
  }
  pause() {
    this.paused = true;
  }
}

describe("voice playback", () => {
  beforeEach(() => {
    FakeAudioContext.created = [];
    FakeAudio.created = [];
    vi.stubGlobal("AudioContext", FakeAudioContext);
    vi.stubGlobal("Audio", FakeAudio);
    vi.stubGlobal("MediaStream", class {});
    vi.stubGlobal("document", Object.assign(new EventTarget(), { visibilityState: "visible" }));
  });
  afterEach(() => {
    vi.unstubAllGlobals();
    vi.stubGlobal("navigator", { languages: ["en-GB"] });
  });

  it("shares one amplification graph above 100 %, and closes it when the last voice leaves it", () => {
    const track = {} as MediaStreamTrack;
    const first = BROWSER_VOICE_PORTS.playTrack(track);
    const second = BROWSER_VOICE_PORTS.playTrack(track);
    first.setGain(2);
    second.setGain(1.5);
    expect(FakeAudioContext.created).toHaveLength(1);
    const graph = FakeAudioContext.created[0];
    // The element playing the graph: created after the two voices' own elements.
    const graphElement = FakeAudio.created[2];
    first.setGain(1);
    expect(graph?.isClosed).toBe(false);
    second.stop();
    expect(graph?.isClosed).toBe(true);
    expect(graphElement?.srcObject).toBeNull();
    // The next voice above 100 % gets a fresh graph.
    first.setGain(3);
    expect(FakeAudioContext.created).toHaveLength(2);
    first.stop();
    expect(FakeAudioContext.created[1]?.isClosed).toBe(true);
  });

  it("plays a voice again when the page shows after the system paused it in the background", () => {
    const output = BROWSER_VOICE_PORTS.playTrack({} as MediaStreamTrack);
    const element = FakeAudio.created[0]!;
    element.paused = true;
    const page = document as unknown as EventTarget;

    page.dispatchEvent(new Event("visibilitychange"));
    expect(element.plays).toBe(2);
    output.stop();
    element.paused = true;
    page.dispatchEvent(new Event("visibilitychange"));

    expect(element.plays).toBe(2);
  });

  it("keeps voices at or under 100 % on their own element, without Web Audio", () => {
    const output = BROWSER_VOICE_PORTS.playTrack({} as MediaStreamTrack);
    output.setGain(0.4);
    output.setGain(0);
    expect(FakeAudioContext.created).toHaveLength(0);
    expect(FakeAudio.created[0]).toMatchObject({ muted: true, volume: 0 });
    output.stop();
  });
});

/** A node that records where it is connected; `connect` returns its target, as Web Audio's does. */
class FakeNode {
  readonly targets: FakeNode[] = [];
  readonly gain = { value: 1 };
  readonly delayTime = { value: 0 };
  constructor(readonly maxDelaySeconds = 0) {}
  connect(target: FakeNode) {
    this.targets.push(target);
    return target;
  }
}

describe("noise suppressor limit", () => {
  it("sums RNNoise and its input delayed by its latency, at the limit's gains", () => {
    const context = { createGain: () => new FakeNode(), createDelay: (maxDelaySeconds: number) => new FakeNode(maxDelaySeconds) };
    const suppressor = new FakeNode();
    const stage = noiseSuppressorStageOf(NOISE_SUPPRESSOR_ATTENUATION_LIMIT_DECIBELS);
    if (stage.kind !== "noise-suppressor") {
      throw new Error("expected the noise suppressor");
    }
    const stageNodes = limitNoiseSuppressor(context as unknown as BaseAudioContext, suppressor as unknown as AudioNode, stage);
    const input = stageNodes.input as unknown as FakeNode;
    const output = stageNodes.output as unknown as FakeNode;
    const [toSuppressor, delay] = input.targets;
    expect(toSuppressor).toBe(suppressor);
    const wet = suppressor.targets[0];
    expect(wet?.gain.value).toBe(stage.wetGain);
    expect(wet?.targets).toEqual([output]);
    expect(delay?.delayTime.value).toBe(stage.dryDelaySeconds);
    expect(delay?.maxDelaySeconds).toBeGreaterThanOrEqual(stage.dryDelaySeconds);
    const dry = delay?.targets[0];
    expect(dry?.gain.value).toBe(stage.dryGain);
    expect(dry?.targets).toEqual([output]);
    expect(output.targets).toEqual([]);
  });
});

describe("keepAudioContextRunning", () => {
  /** An audio context the system suspended (iOS in the background, or a phone call). */
  function suspendedContext() {
    const context = Object.assign(new EventTarget(), {
      state: "suspended" as AudioContextState,
      resume: vi.fn(() => Promise.resolve()),
    });
    return context;
  }

  function page(visibilityState: DocumentVisibilityState) {
    return Object.assign(new EventTarget(), { visibilityState });
  }

  it("resumes a context the system suspended once the page shows again", () => {
    const context = suspendedContext();
    const hiddenPage = page("hidden");
    keepAudioContextRunning(context, hiddenPage);
    expect(context.resume).not.toHaveBeenCalled();

    hiddenPage.visibilityState = "visible";
    hiddenPage.dispatchEvent(new Event("visibilitychange"));

    expect(context.resume).toHaveBeenCalledOnce();
  });

  it("resumes at the next touch, which iOS may require", () => {
    const context = suspendedContext();
    const shownPage = page("visible");
    keepAudioContextRunning(context, shownPage);

    shownPage.dispatchEvent(new Event("pointerdown"));

    expect(context.resume).toHaveBeenCalledOnce();
  });

  it("resumes a context suspended while the page shows", () => {
    const context = Object.assign(suspendedContext(), { state: "running" as AudioContextState });
    keepAudioContextRunning(context, page("visible"));

    context.state = "suspended";
    context.dispatchEvent(new Event("statechange"));

    expect(context.resume).toHaveBeenCalledOnce();
  });

  it("leaves running and closed contexts alone, and stops listening once released", () => {
    const context = Object.assign(suspendedContext(), { state: "running" as AudioContextState });
    const shownPage = page("visible");
    const release = keepAudioContextRunning(context, shownPage);
    shownPage.dispatchEvent(new Event("visibilitychange"));
    context.state = "closed";
    context.dispatchEvent(new Event("statechange"));

    release();
    context.state = "suspended";
    shownPage.dispatchEvent(new Event("visibilitychange"));

    expect(context.resume).not.toHaveBeenCalled();
  });
});

import { describe, expect, it } from "vitest";
import {
  INTERFACE_SOUND_GROUPS,
  INTERFACE_SOUND_URLS,
  PITCH_VARIATION,
  SAMPLE_OF_GROUP,
  groupOfSound,
  mutedGroupsAsText,
  mutedGroupsOfText,
  pitchOfPlay,
  shortestRepeatMilliseconds,
  typingSound,
  variantOfPlay,
} from "./interface-sounds";

describe("interface sounds", () => {
  it("vary the pitch within the allowed range, never twice the same in a row", () => {
    for (let count = 0; count < 200; count += 1) {
      const pitch = pitchOfPlay(count);
      expect(Math.abs(pitch - 1)).toBeLessThanOrEqual(PITCH_VARIATION + 1e-9);
      expect(pitch).not.toBe(pitchOfPlay(count + 1));
    }
  });

  it("take turns between a sound's files", () => {
    expect(INTERFACE_SOUND_URLS.press).toHaveLength(2);
    expect([0, 1, 2, 3].map((count) => variantOfPlay("press", count))).toEqual([0, 1, 0, 1]);
    expect(variantOfPlay("send", 5)).toBe(0);
  });

  it("give every group a sample of its own and store groups as the desktop does", () => {
    for (const group of INTERFACE_SOUND_GROUPS) {
      expect(groupOfSound(SAMPLE_OF_GROUP[group])).toBe(group);
    }
    expect(mutedGroupsAsText(new Set(["typing", "clicks"]))).toBe("clicks,typing");
    expect([...mutedGroupsOfText("typing, future-sound,clicks")]).toEqual(["clicks", "typing"]);
    expect(mutedGroupsOfText(null).size).toBe(0);
  });

  it("keep rare sounds further apart than presses", () => {
    expect(shortestRepeatMilliseconds("press")).toBeLessThan(shortestRepeatMilliseconds("open"));
    expect(shortestRepeatMilliseconds("open")).toBeLessThan(shortestRepeatMilliseconds("error"));
  });
});

describe("typingSound", () => {
  it("sounds deletions apart from keys", () => {
    expect(typingSound("deleteContentBackward")).toBe("delete");
    expect(typingSound("deleteByCut")).toBe("delete");
    expect(typingSound("insertText")).toBe("type");
    expect(typingSound("insertFromPaste")).toBe("type");
  });

  it("puts deletions in the typing group, so one switch mutes both", () => {
    expect(groupOfSound("delete")).toBe(groupOfSound("type"));
  });
});

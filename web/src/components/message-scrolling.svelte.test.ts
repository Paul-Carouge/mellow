import { afterEach, beforeEach, expect, it, vi } from "vitest";

import { MESSAGE_SCROLL_SETTLE_MILLISECONDS, areMessagesScrolling, noteMessagesScrolled } from "./message-scrolling.svelte";

beforeEach(() => {
  vi.useFakeTimers();
});

afterEach(() => {
  vi.runAllTimers();
  vi.useRealTimers();
});

it("counts as scrolling from the first scroll until the scrolls pause", () => {
  expect(areMessagesScrolling()).toBe(false);
  noteMessagesScrolled();
  expect(areMessagesScrolling()).toBe(true);
  vi.advanceTimersByTime(MESSAGE_SCROLL_SETTLE_MILLISECONDS - 1);
  noteMessagesScrolled();
  vi.advanceTimersByTime(MESSAGE_SCROLL_SETTLE_MILLISECONDS - 1);
  expect(areMessagesScrolling()).toBe(true);
  vi.advanceTimersByTime(1);
  expect(areMessagesScrolling()).toBe(false);
});

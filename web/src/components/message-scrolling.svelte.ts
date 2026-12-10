// Whether the reader is scrolling the messages right now: the rail's Melli rests meanwhile, so
// each scrolled frame does not also repaint an animated picture (owner, 2026-12-09).

/** Wheel and touch scrolls send events at least this often; a longer pause ends the scroll. */
export const MESSAGE_SCROLL_SETTLE_MILLISECONDS = 200;

const activity = $state({ isScrolling: false });
let settleTimer: ReturnType<typeof setTimeout> | undefined;

/** Called on each scroll of the message list that the list did not make itself. */
export function noteMessagesScrolled(): void {
  activity.isScrolling = true;
  clearTimeout(settleTimer);
  settleTimer = setTimeout(() => (activity.isScrolling = false), MESSAGE_SCROLL_SETTLE_MILLISECONDS);
}

export function areMessagesScrolling(): boolean {
  return activity.isScrolling;
}

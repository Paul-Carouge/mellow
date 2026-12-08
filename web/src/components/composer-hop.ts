// The composer's buttons hopping between the bar and its bubble (DESIGN.md §5.5, owner's mockup of
// 2026-12-08), FLIP style: each button is already in its new place and flies there from the old
// one, one after the other. A squash, an arc stretched upward, a landing squash, a small settle.
// Reduced motion keeps only a short fade in place.

import { durationTokenInMilliseconds, easingTokenValue, lengthTokenInPixels, numberTokenValue } from "./tokens";

// Where each pose falls in a hop, as a share of its duration (the owner's mockup).
const SQUASH_AT = 0.12;
const ARC_TOP_AT = 0.55;
const LANDING_AT = 0.82;
const SETTLE_AT = 0.92;
/** At the arc's top, this share of the way is still ahead, before the lift. */
const ARC_TOP_SHARE_AHEAD = 0.45;
/** The disc fades out (or in) from this share of the hop, mid-flight. */
const DISC_FADE_AT = 0.3;

/** How long the whole hop of `count` buttons lasts, in milliseconds. */
export function hopTotalMilliseconds(count: number, isReducedMotion: boolean): number {
  if (isReducedMotion) {
    return durationTokenInMilliseconds("component-composer-hop-reduced-duration");
  }
  return (
    durationTokenInMilliseconds("component-composer-hop-delay") +
    Math.max(count - 1, 0) * durationTokenInMilliseconds("component-composer-hop-stagger") +
    durationTokenInMilliseconds("component-composer-hop-duration")
  );
}

/**
 * Plays the hop of `buttons` (in toolbar order) from the boxes they had in `before`. Up to the
 * bubble, the one nearest its end goes first; home, the first one does.
 */
export function hopButtons(
  buttons: readonly HTMLElement[],
  before: ReadonlyMap<HTMLElement, DOMRect>,
  isGoingUp: boolean,
  isReducedMotion: boolean,
): Animation[] {
  if (isReducedMotion) {
    const duration = durationTokenInMilliseconds("component-composer-hop-reduced-duration");
    return buttons.map((button) => button.animate([{ opacity: 0 }, { opacity: 1 }], { duration }));
  }
  const number = (name: string) => numberTokenValue(`component-composer-hop-${name}`);
  const duration = durationTokenInMilliseconds("component-composer-hop-duration");
  const delay = durationTokenInMilliseconds("component-composer-hop-delay");
  const stagger = durationTokenInMilliseconds("component-composer-hop-stagger");
  const lift = lengthTokenInPixels(isGoingUp ? "component-composer-hop-lift-up" : "component-composer-hop-lift-down");
  const scale = (name: string) => `scale(${number(`${name}-x`)}, ${number(`${name}-y`)})`;
  return buttons.flatMap((button, index) => {
    const from = before.get(button);
    if (!from) {
      return [];
    }
    const to = button.getBoundingClientRect();
    const dx = from.left - to.left;
    const dy = from.top - to.top;
    const order = isGoingUp ? buttons.length - 1 - index : index;
    const start = delay + order * stagger;
    // The disc fades into the toolbar's quiet look (or back) while the button flies.
    button.style.transitionDelay = `${start + duration * DISC_FADE_AT}ms`;
    const animation = button.animate(
      [
        { transform: `translate(${dx}px, ${dy}px) scale(1)` },
        { transform: `translate(${dx}px, ${dy}px) ${scale("squash")}`, offset: SQUASH_AT },
        { transform: `translate(${dx * ARC_TOP_SHARE_AHEAD}px, ${dy * ARC_TOP_SHARE_AHEAD - lift}px) ${scale("stretch")}`, offset: ARC_TOP_AT },
        { transform: `translate(0, 0) ${scale("land")}`, offset: LANDING_AT },
        { transform: `translate(0, 0) ${scale("settle")}`, offset: SETTLE_AT },
        { transform: "translate(0, 0) scale(1)" },
      ],
      { duration, delay: start, easing: easingTokenValue("component-composer-hop-easing"), fill: "backwards" },
    );
    const clearDelay = () => {
      button.style.transitionDelay = "";
    };
    animation.addEventListener("finish", clearDelay);
    animation.addEventListener("cancel", clearDelay);
    return [animation];
  });
}

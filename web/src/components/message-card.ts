// The raised card a message's sound, link, checklist, progress bar and poll stand on (owner's
// validated Soft Anime mockups 3B, 4B, 5C, 6A; `component.message-card.*`), as Tailwind classes the
// cards share. The lip is a solid shadow, so the card needs no wrapper.

/** The card itself: its colour, corners, padding, rows and lip. */
export const MESSAGE_CARD_CLASS =
  "flex w-full flex-col gap-(--mw-component-message-card-gap) rounded-(--mw-component-message-card-radius) bg-(--mw-component-message-card-background) px-(--mw-component-message-card-padding-inline) py-(--mw-component-message-card-padding-block) shadow-[0_var(--mw-component-message-card-lip-height)_0_0_var(--mw-component-message-card-lip)]";

/** A fact in a pill: a length, a size, a count, a licence. Wraps, never cut. */
export const MESSAGE_CARD_CHIP_CLASS =
  "inline-flex min-h-(--mw-component-message-card-chip-height) items-center gap-(--mw-component-message-card-chip-gap) rounded-full bg-(--mw-component-message-card-disc-background) px-(--mw-component-message-card-chip-padding-inline) type-body-sm font-bold text-(--mw-component-message-card-chip-text)";

/** The level of a progress bar in an apricot chip on its lip. */
export const MESSAGE_CARD_ACCENT_CHIP_CLASS =
  "inline-flex min-h-(--mw-component-message-card-chip-height) shrink-0 items-center gap-(--mw-component-message-card-chip-gap) rounded-full bg-(--mw-component-message-card-accent-chip-background) px-(--mw-component-message-card-chip-padding-inline) type-body font-bold tabular-nums text-(--mw-component-message-card-accent-chip-text) shadow-[0_var(--mw-component-message-card-accent-chip-lip-height)_0_0_var(--mw-component-message-card-accent-chip-lip)]";

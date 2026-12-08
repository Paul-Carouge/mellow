// Fill, text and lip of `Button.svelte` per variant (DESIGN.md §6.1). A disabled or busy filled
// button takes the disabled wash instead of its own fill at half opacity, which made a dimmed
// apricot read as a brown button; a ghost one has no fill to swap, so it dims. A filled button
// stands on a solid lip (`--mw-button-lip`, drawn by `.mw-button[data-lip]` in app.css).

export type ButtonVariant = "primary" | "secondary" | "danger" | "ghost" | "on-accent" | "dark";

const ENABLED_CLASSES_BY_VARIANT: Record<ButtonVariant, string> = {
  primary:
    "bg-(--mw-component-button-primary-background) text-(--mw-component-button-primary-text) [--mw-button-lip:var(--mw-component-button-primary-lip)] hover:bg-(--mw-component-button-primary-background-hover) active:bg-(--mw-component-button-primary-background-pressed)",
  secondary:
    "bg-(--mw-component-button-secondary-background) text-(--mw-component-button-secondary-text) [--mw-button-lip:var(--mw-component-button-secondary-lip)] hover:bg-(--mw-component-button-secondary-background-hover)",
  danger:
    "bg-(--mw-component-button-danger-background) text-(--mw-component-button-danger-text) [--mw-button-lip:var(--mw-component-button-danger-lip)] hover:bg-(--mw-component-button-danger-background-hover)",
  // Cancel and other quiet actions beside a primary one: the accent's wash and ink under the
  // pointer, as an icon button's.
  ghost:
    "text-text-normal hover:bg-(--mw-component-icon-button-background-hover) hover:text-(--mw-component-icon-button-icon-hover)",
  // Standing on an accent bar (the jump bar's "Mark as read"): a cream pill on its own lip.
  "on-accent":
    "bg-(--mw-component-button-on-accent-background) text-(--mw-component-button-on-accent-text) [--mw-button-lip:var(--mw-component-button-on-accent-lip)] hover:bg-(--mw-component-button-on-accent-background-hover)",
  // Cancel in a framed dialog (owner's mockups, 2026-12-08): a dark pebble pill on a black lip.
  dark: "bg-(--mw-component-button-dark-background) text-(--mw-component-button-dark-text) [--mw-button-lip:var(--mw-component-button-dark-lip)] hover:bg-(--mw-component-button-dark-background-hover)",
};

const DISABLED_FILLED_CLASSES = "bg-(--mw-component-button-disabled-background) text-(--mw-component-button-disabled-text)";
const DISABLED_GHOST_CLASSES = "text-text-normal opacity-(--mw-component-button-disabled-opacity)";

export function buttonVariantClasses(variant: ButtonVariant, isDisabled: boolean): string {
  if (!isDisabled) {
    return ENABLED_CLASSES_BY_VARIANT[variant];
  }
  return variant === "ghost" ? DISABLED_GHOST_CLASSES : DISABLED_FILLED_CLASSES;
}

/** Whether the variant stands on a lip: every filled one while it can be pressed. */
export function hasButtonLip(variant: ButtonVariant, isDisabled: boolean): boolean {
  return variant !== "ghost" && !isDisabled;
}

// Utilities a caller's class may carry that the pebble replaces: its corners, and the neutral
// hover the accent's wash and ink now take (owner, 2026-12-07). Colours that say something (a
// danger or hang-up hover, a selected fill) stay.
const PEBBLE_REPLACED_CLASS = /^(?:[\w-]+:)*rounded(?:-.*)?!?$|^hover:(?:bg-state-hover|text-text-normal|text-text-heading)$/;

// What a close cross takes from its own look (owner, 2026-12-08): every colour, border and corner.
const CLOSE_REPLACED_CLASS = /^(?:[\w-]+:)*(?:rounded|text-|bg-|border|shadow)/;

/** A caller's classes for `IconButton.svelte`, without what the pebble (or the close cross) replaces. */
export function iconButtonCallerClasses(className: string, isClose = false): string {
  return className
    .split(/\s+/)
    .filter((name) => name !== "" && !PEBBLE_REPLACED_CLASS.test(name) && !(isClose && CLOSE_REPLACED_CLASS.test(name)))
    .join(" ");
}

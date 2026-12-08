<script lang="ts">
  import type { HTMLButtonAttributes } from "svelte/elements";

  import { buttonVariantClasses } from "./button-variants";
  import Icon, { type IconName } from "./Icon.svelte";
  import { playInterfaceSound } from "./interface-sounds.svelte";

  // A round button of the composer's base row (DESIGN.md §5.5, owner's mockup 2026-12-07): a filled
  // button on its lip (`.mw-button[data-lip]` in app.css), its icon centred, centred on the row. In
  // the bubble a message of several lines grows, a quiet pebble (`.mw-icon-button`) instead.
  interface Props extends Omit<HTMLButtonAttributes, "class" | "children"> {
    icon: IconName;
    label: string;
    /** Apricot for attach, send and an open picker; the quiet fill otherwise. */
    variant: "primary" | "secondary";
    /** Shown as unavailable (`aria-disabled`) while still answering clicks, which say why. */
    isDimmed?: boolean;
    /**
     * In the bubble's toolbar (owner's variant A, 2026-12-08): a light icon without a disc, on the
     * accent's pebble wash under the pointer or while `isOpen`.
     */
    isQuiet?: boolean;
    /** Its picker is open: the quiet look keeps the wash. */
    isOpen?: boolean;
    /** The quiet look in the accent's ink (attach). */
    isAccentInk?: boolean;
    class?: string;
    element?: HTMLButtonElement | null;
  }

  let {
    icon,
    label,
    variant,
    isDimmed = false,
    isQuiet = false,
    isOpen = false,
    isAccentInk = false,
    class: className = "",
    element = $bindable(null),
    onclick,
    ...rest
  }: Props = $props();
</script>

<button
  bind:this={element}
  type="button"
  aria-label={label}
  title={label}
  aria-disabled={isDimmed || undefined}
  data-lip={(!isDimmed && !isQuiet) || undefined}
  {...rest}
  class={[
    "grid size-(--mw-component-composer-button-size) shrink-0 place-items-center",
    // Face and lip centred on the row, so the lip never leaves it (`.composer-row` in Composer).
    "mt-(--composer-button-inset) mb-[calc(var(--composer-button-inset)_+_var(--mw-component-button-lip-height))] pointer-coarse:size-(--mw-size-hit-web-min)",
    isQuiet
      ? [
          "mw-icon-button",
          isOpen
            ? "bg-(--mw-component-composer-toolbar-wash) text-(--mw-component-composer-toolbar-icon-active)"
            : isAccentInk
              ? "text-(--mw-component-composer-toolbar-icon-attach)"
              : "text-(--mw-component-composer-toolbar-icon)",
        ]
      : ["mw-button rounded-full", buttonVariantClasses(variant, isDimmed)],
    className,
  ]}
  onclick={(event) => {
    playInterfaceSound("press");
    onclick?.(event);
  }}
>
  <Icon name={icon} class="mw-button-icon size-(--mw-component-composer-icon-size)" />
</button>

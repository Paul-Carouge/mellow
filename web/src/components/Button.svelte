<script lang="ts">
  import type { Snippet } from "svelte";
  import type { HTMLButtonAttributes } from "svelte/elements";
  import { type ButtonVariant, buttonVariantClasses, hasButtonLip } from "./button-variants";
  import Icon, { type IconName } from "./Icon.svelte";
  import { playInterfaceSound } from "./interface-sounds.svelte";

  // DESIGN.md §6.1: 44 px on the web (touch), 40 px or 32 px where the desktop uses them. Disabled
  // and busy buttons stay focusable (`aria-disabled`), so focus is not lost while an action runs.
  interface Props extends Omit<HTMLButtonAttributes, "disabled" | "class"> {
    variant?: ButtonVariant;
    size?: "small" | "default" | "large";
    /** A leading icon, which wakes up under the pointer with the button. */
    icon?: IconName;
    /** The icon in a round disk at the button's start (owner's mockups, 2026-12-08). */
    isIconInDisk?: boolean;
    isDisabled?: boolean;
    isFullWidth?: boolean;
    element?: HTMLButtonElement | null;
    /** Placement only (margins, opacity, flex); the look comes from the variant and size. */
    class?: string;
    children: Snippet;
    onclick?: (event: MouseEvent) => void;
  }

  let {
    variant = "secondary",
    size = "large",
    icon,
    isIconInDisk = false,
    isDisabled = false,
    isFullWidth = false,
    type = "button",
    element = $bindable(null),
    class: className = "",
    children,
    onclick,
    ...rest
  }: Props = $props();

  const HEIGHT_CLASS_BY_SIZE = {
    small: "h-(--mw-component-button-height-small) min-w-(--mw-component-button-height-small) px-(--mw-space-sm)",
    default: "h-(--mw-component-button-height) min-w-(--mw-component-button-height) px-(--mw-component-button-padding-inline)",
    large: "h-(--mw-component-button-height-large) min-w-(--mw-size-hit-web-min) px-(--mw-component-button-padding-inline)",
  } as const;
</script>

<button
  bind:this={element}
  {...rest}
  {type}
  aria-disabled={isDisabled || undefined}
  data-lip={hasButtonLip(variant, isDisabled) || undefined}
  class={[
    "mw-button inline-flex shrink-0 items-center justify-center gap-(--mw-space-2xs) rounded-(--mw-component-button-radius) type-button",
    HEIGHT_CLASS_BY_SIZE[size],
    icon && isIconInDisk && "gap-(--mw-space-xs) ps-(--mw-component-button-disk-inset)",
    isFullWidth && "w-full",
    isDisabled && "pointer-events-none",
    buttonVariantClasses(variant, isDisabled),
    className,
  ]}
  onclick={(event) => {
    if (isDisabled) {
      event.preventDefault();
      return;
    }
    playInterfaceSound("press");
    onclick?.(event);
  }}
>
  {#if icon && isIconInDisk}
    <span aria-hidden="true" class="grid size-(--mw-component-button-disk-size) shrink-0 place-items-center rounded-full bg-(--mw-component-button-disk-background)">
      <Icon name={icon} class="mw-button-icon size-(--mw-component-button-icon-size) shrink-0" />
    </span>
  {:else if icon}
    <Icon
      name={icon}
      class="mw-button-icon shrink-0 {size === 'small' ? 'size-(--mw-component-button-icon-size-small)' : 'size-(--mw-component-button-icon-size)'}"
    />
  {/if}
  {@render children()}
</button>

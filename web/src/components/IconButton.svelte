<script lang="ts">
  import type { HTMLButtonAttributes } from "svelte/elements";

  import Icon, { type IconName } from "./Icon.svelte";
  import { playInterfaceSound } from "./interface-sounds.svelte";

  // DESIGN.md §6.2: an icon, an accessible label and a tooltip; 44 px under a coarse pointer.
  interface Props extends Omit<HTMLButtonAttributes, "class" | "children"> {
    icon: IconName;
    label: string;
    /** Size, colour and hover utilities from the component's tokens. */
    class?: string;
    iconClass?: string;
    element?: HTMLButtonElement | null;
  }

  let { icon, label, class: className = "", iconClass = "", element = $bindable(null), onclick, ...rest }: Props = $props();
</script>

<button
  bind:this={element}
  type="button"
  aria-label={label}
  title={label}
  {...rest}
  onclick={(event) => {
    if (onclick) {
      playInterfaceSound("press");
      onclick(event);
    }
  }}
  class={[
    "inline-flex shrink-0 items-center justify-center rounded-sm transition-[color,background-color,border-color,scale] duration-(--mw-motion-duration-fast) ease-(--mw-motion-easing-settle) motion-safe:active:scale-(--mw-motion-press-scale) pointer-coarse:size-(--mw-size-hit-web-min)",
    className,
  ]}
>
  <Icon name={icon} class={iconClass} />
</button>

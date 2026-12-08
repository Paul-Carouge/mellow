<script lang="ts">
  import type { HTMLButtonAttributes } from "svelte/elements";

  import { iconButtonCallerClasses } from "./button-variants";
  import Icon, { type IconName } from "./Icon.svelte";
  import { playInterfaceSound } from "./interface-sounds.svelte";

  // DESIGN.md §6.2: an icon, an accessible label and a tooltip; 44 px under a coarse pointer. An
  // uneven pebble whose icon wakes up under the pointer (`.mw-icon-button` in app.css).
  interface Props extends Omit<HTMLButtonAttributes, "class" | "children"> {
    icon: IconName;
    label: string;
    /** Size, colour and hover utilities from the component's tokens. */
    class?: string;
    iconClass?: string;
    element?: HTMLButtonElement | null;
    /** The close cross every surface uses: a pebble on its lip (`.mw-close` in app.css). */
    isClose?: boolean;
    /** A round instead of the pebble (the message hover bar's actions). */
    isRound?: boolean;
  }

  let { icon, label, class: className = "", iconClass = "", element = $bindable(null), isClose = false, isRound = false, onclick, ...rest }: Props = $props();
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
    "mw-icon-button inline-flex shrink-0 items-center justify-center pointer-coarse:size-(--mw-size-hit-web-min)",
    isClose && "mw-round mw-close",
    iconButtonCallerClasses(className, isClose),
    isRound && "rounded-full",
  ]}
>
  <!-- Without a size from the caller, an SVG icon grows to 300 px (the Sounds page did). -->
  <Icon name={icon} class={`mw-button-icon ${iconClass || "size-(--mw-component-button-icon-size-small)"}`} />
</button>

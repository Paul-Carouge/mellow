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
    "mw-icon-button inline-flex shrink-0 items-center justify-center pointer-coarse:size-(--mw-size-hit-web-min)",
    iconButtonCallerClasses(className),
  ]}
>
  <!-- Without a size from the caller, an SVG icon grows to 300 px (the Sounds page did). -->
  <Icon name={icon} class={`mw-button-icon ${iconClass || "size-(--mw-component-button-icon-size-small)"}`} />
</button>

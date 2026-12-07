<script lang="ts">
  // DESIGN.md §6.43: a section of the settings navigation, or its danger item (filled red on hover).
  // Wide, the open section's item joins the page beside it like a tab (`.mw-settings-tab` in
  // app.css); narrow, it is an accent-washed pill. Both carry the accent strip of the channel rows.
  import { playInterfaceSound } from "./interface-sounds.svelte";

  interface Props {
    id?: string;
    label: string;
    isSelected?: boolean;
    isDanger?: boolean;
    /** Wide settings, where the page sits beside the navigation. */
    joinsPage?: boolean;
    onclick: () => void;
  }

  let { id, label, isSelected = false, isDanger = false, joinsPage = false, onclick }: Props = $props();
</script>

<button
  {id}
  type="button"
  aria-current={isSelected ? "page" : undefined}
  aria-haspopup={isDanger ? "dialog" : undefined}
  class={[
    "relative flex h-(--mw-component-settings-nav-item-height) w-full items-center rounded-(--mw-component-settings-nav-item-radius) px-(--mw-component-settings-nav-item-padding-inline) text-start type-channel-name transition-colors duration-(--mw-motion-duration-fast) ease-(--mw-motion-easing-standard) pointer-coarse:h-(--mw-size-hit-web-min)",
    isDanger
      ? "text-(--mw-component-settings-nav-danger-text) hover:bg-(--mw-component-settings-nav-danger-background-hover) hover:text-(--mw-component-settings-nav-danger-text-hover)"
      : isSelected
        ? [
            "text-(--mw-component-settings-nav-item-text-selected)",
            joinsPage ? "mw-settings-tab" : "bg-(--mw-component-settings-nav-item-background-selected)",
          ]
        : "text-(--mw-component-settings-nav-item-text) hover:bg-(--mw-component-settings-nav-item-background-hover) hover:text-(--mw-component-settings-nav-item-text-hover)",
  ]}
  onclick={() => {
    // A new page, as a tab would; the danger item opens a dialog, which has its own sound.
    if (!isSelected && !isDanger) playInterfaceSound("navigate");
    onclick();
  }}
>
  {#if isSelected && !isDanger}
    <span
      aria-hidden="true"
      class="absolute top-1/2 left-(--mw-component-settings-nav-tab-strip-inset) h-(--mw-component-settings-nav-tab-strip-height) w-(--mw-component-settings-nav-tab-strip-width) -translate-y-1/2 rounded-full bg-(--mw-component-settings-nav-tab-strip-color)"
    ></span>
  {/if}
  <span
    class={[
      "mw-settings-label truncate",
      isSelected && !isDanger && "translate-x-(--mw-component-settings-nav-tab-label-shift)",
    ]}>{label}</span
  >
</button>

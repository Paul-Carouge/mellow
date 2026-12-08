<script lang="ts">
  // DESIGN.md §6.43: a section of the settings navigation, or its danger item (filled red on hover).
  // Wide, the open section's item joins the page beside it like a tab (`.mw-settings-tab` in
  // app.css); narrow, it is an accent-washed pill. Without an icon both carry the accent strip of
  // the channel rows; with one (every settings menu, owner's mockups of 2026-12-08, 7A) the icon
  // sits in a grey disk that turns apricot on its lip for the open section, and no strip shows; a
  // danger item's icon is red.
  import Icon, { type IconName } from "./Icon.svelte";
  import { playInterfaceSound } from "./interface-sounds.svelte";

  interface Props {
    id?: string;
    label: string;
    icon?: IconName;
    isSelected?: boolean;
    isDanger?: boolean;
    /** A danger item asks first in a dialog ("Delete server"); "Sign out" acts at once. */
    opensDialog?: boolean;
    /** Wide settings, where the page sits beside the navigation. */
    joinsPage?: boolean;
    onclick: () => void;
  }

  let { id, label, icon, isSelected = false, isDanger = false, opensDialog, joinsPage = false, onclick }: Props = $props();

  const hasStrip = $derived(isSelected && !isDanger && !icon);
</script>

<button
  {id}
  type="button"
  aria-current={isSelected ? "page" : undefined}
  aria-haspopup={(opensDialog ?? isDanger) ? "dialog" : undefined}
  class={[
    "relative flex w-full items-center rounded-(--mw-component-settings-nav-item-radius) text-start type-channel-name transition-colors duration-(--mw-motion-duration-fast) ease-(--mw-motion-easing-standard) pointer-coarse:min-h-(--mw-size-hit-web-min)",
    icon
      ? "min-h-(--mw-component-server-settings-nav-row-height) gap-(--mw-component-server-settings-nav-row-gap) py-3xs ps-(--mw-component-server-settings-nav-row-padding-start) pe-(--mw-component-server-settings-nav-row-padding-end)"
      : "min-h-(--mw-component-settings-nav-item-height) py-2xs px-(--mw-component-settings-nav-item-padding-inline)",
    isDanger
      ? "text-(--mw-component-settings-nav-danger-text) hover:bg-(--mw-component-settings-nav-danger-background-hover) hover:text-(--mw-component-settings-nav-danger-text-hover)"
      : isSelected
        ? [
            "text-(--mw-component-settings-nav-item-text-selected)",
            joinsPage ? "mw-settings-tab" : "bg-(--mw-component-settings-nav-item-background-selected)",
          ]
        : [
            "text-(--mw-component-settings-nav-item-text) hover:text-(--mw-component-settings-nav-item-text-hover)",
            icon
              ? "hover:bg-(--mw-component-server-settings-nav-row-background-hover)"
              : "hover:bg-(--mw-component-settings-nav-item-background-hover)",
          ],
  ]}
  onclick={() => {
    // A new page, as a tab would; the danger item opens a dialog, which has its own sound.
    if (!isSelected && !isDanger) playInterfaceSound("navigate");
    onclick();
  }}
>
  {#if hasStrip}
    <span
      aria-hidden="true"
      class="absolute top-1/2 left-(--mw-component-settings-nav-tab-strip-inset) h-(--mw-component-settings-nav-tab-strip-height) w-(--mw-component-settings-nav-tab-strip-width) -translate-y-1/2 rounded-full bg-(--mw-component-settings-nav-tab-strip-color)"
    ></span>
  {/if}
  {#if icon}
    <span
      aria-hidden="true"
      class={[
        "mw-disk size-(--mw-component-server-settings-nav-disk-size)",
        isSelected && !isDanger && "mw-disk-accent",
        isDanger && "text-(--mw-component-server-settings-danger-icon)",
      ]}
    >
      <Icon name={icon} class="size-(--mw-component-server-settings-nav-icon-size)" />
    </span>
  {/if}
  <span
    class={["mw-settings-label min-w-0 break-words", hasStrip && "translate-x-(--mw-component-settings-nav-tab-label-shift)"]}
    >{label}</span
  >
</button>

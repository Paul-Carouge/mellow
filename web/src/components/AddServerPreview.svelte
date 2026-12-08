<script lang="ts">
  import { strings } from "../i18n";
  import type { InitialCategory } from "../lib/protocol";
  import { serverInitials } from "./format";
  import Icon from "./Icon.svelte";

  // The live preview of "Create a server" (DESIGN.md §5.2): the server's card and its channels as
  // the channel list draws them, rows as pills with their sign in a disc, the first one open. A
  // long name wraps; nothing is cut. It repeats the form for the eye, so screen readers skip it.
  interface Props {
    name: string;
    /** A still picture and where to draw it so the chosen square fills the icon. */
    icon: { url: string; placement: { left: number; top: number; width: number } } | null;
    categories: readonly InitialCategory[];
  }

  let { name, icon, categories }: Props = $props();

  const shownName = $derived(name.trim() || strings.addServer.previewPlaceholder);
</script>

<div
  aria-hidden="true"
  class="flex flex-col rounded-(--mw-component-add-server-preview-radius) bg-(--mw-component-add-server-preview-background) p-(--mw-component-add-server-preview-padding)"
>
  <p class="mb-xs flex items-center gap-2xs px-2xs type-heading-md text-(--mw-component-add-server-preview-caption)">
    {strings.addServer.preview}<span class="add-server-rule min-w-0 flex-1"></span>
  </p>
  <div
    class="add-server-card flex items-center gap-xs rounded-(--mw-component-add-server-card-radius) bg-(--mw-component-add-server-card-background) p-(--mw-space-xs)"
  >
    <span
      class="mw-pebble-shape relative grid size-(--mw-component-add-server-card-icon-size) shrink-0 place-items-center overflow-hidden bg-(--mw-component-add-server-card-icon) type-heading-md text-(--mw-component-add-server-card-icon-text)"
    >
      {#if icon}
        <img
          src={icon.url}
          alt=""
          class="absolute max-w-none"
          style:left="{icon.placement.left}%"
          style:top="{icon.placement.top}%"
          style:width="{icon.placement.width}%"
        />
      {:else}
        {serverInitials(shownName)}
      {/if}
    </span>
    <span class="min-w-0 flex-1 type-heading-md [overflow-wrap:anywhere] text-text-heading">{shownName}</span>
  </div>
  {#each categories as category, categoryIndex (categoryIndex)}
    <p class="mt-sm mb-3xs flex items-center gap-2xs px-2xs type-category text-(--mw-component-add-server-preview-caption)">
      <span class="[overflow-wrap:anywhere]">{category.name}</span><span class="add-server-rule min-w-[var(--mw-space-md)] flex-1"></span>
    </p>
    {#each category.channels as channel, channelIndex (channelIndex)}
      {@const isOpen = categoryIndex === 0 && channelIndex === 0}
      <p
        class={[
          "my-3xs flex min-h-(--mw-component-add-server-row-height) items-center gap-xs rounded-full py-3xs ps-3xs pe-sm type-channel-name",
          isOpen
            ? "add-server-row-open bg-(--mw-component-add-server-row-background-selected) font-bold text-(--mw-component-add-server-row-text-selected)"
            : "text-(--mw-component-add-server-row-text)",
        ]}
      >
        <span
          class={[
            "grid size-(--mw-component-add-server-row-disc-size) shrink-0 place-items-center rounded-full",
            isOpen ? "bg-(--mw-component-add-server-row-disc-selected)" : "bg-(--mw-component-add-server-row-disc)",
          ]}
        >
          <Icon name="hash" class="size-(--mw-component-channel-row-icon-size)" />
        </span>
        <span class="min-w-0 [overflow-wrap:anywhere]">{channel.name}</span>
      </p>
    {/each}
  {/each}
</div>

<style>
  .add-server-rule {
    border-bottom: var(--mw-component-add-server-rule-width) dotted var(--mw-component-add-server-rule);
  }
  .add-server-card {
    box-shadow: 0 var(--mw-component-add-server-card-lip-height) 0 0 var(--mw-component-add-server-card-lip);
  }
  .add-server-row-open {
    box-shadow: 0 var(--mw-component-add-server-card-lip-height) 0 0 var(--mw-component-add-server-row-lip-selected);
  }
</style>

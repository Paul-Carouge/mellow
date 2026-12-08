<script lang="ts">
  import type { Snippet } from "svelte";

  import Icon, { type IconName } from "./Icon.svelte";

  // A message card's heading (owner's validated Soft Anime mockup 6A): its icon in an apricot-inked
  // round, its title (a list's name, a question), and what the card says at its end (75 %, 2 / 4).
  interface Props {
    id: string;
    icon: IconName;
    title: string;
    trailing?: Snippet;
  }

  let { id, icon, title, trailing }: Props = $props();
</script>

<div class="flex items-start gap-(--mw-component-checklist-header-gap)">
  <span
    aria-hidden="true"
    class="grid size-(--mw-component-message-card-disc-size) shrink-0 place-items-center rounded-full bg-(--mw-component-message-card-disc-background) text-(--mw-component-message-card-disc-icon)"
  >
    <Icon name={icon} class="size-(--mw-component-message-card-disc-icon-size)" />
  </span>
  <h4 {id} class="flex min-h-(--mw-component-message-card-disc-size) min-w-0 flex-1 items-center type-heading-md break-words text-(--mw-component-message-card-title-text)">
    <span class="min-w-0">{title}</span>
  </h4>
  {#if trailing}
    <div class="flex min-h-(--mw-component-message-card-disc-size) shrink-0 items-center">{@render trailing()}</div>
  {/if}
</div>

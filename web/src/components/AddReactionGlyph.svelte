<script lang="ts">
  import Icon from "./Icon.svelte";

  // Add reaction's glyph (owner's mockup A, 2026-12-08): the smiley with a small apricot round
  // holding a "+" on its top trailing edge, in the hover bar and after the reaction pills.
</script>

<span aria-hidden="true" class="relative inline-grid size-(--mw-component-reaction-add-icon-size) place-items-center">
  <Icon name="smiley" class="size-(--mw-component-reaction-add-icon-size)" />
  <span
    class="absolute -top-(--mw-space-3xs) -right-(--mw-space-3xs) grid size-(--mw-component-reaction-add-badge-size) place-items-center rounded-full bg-(--mw-component-reaction-add-badge-background) text-(--mw-component-reaction-add-badge-icon)"
  >
    <Icon name="plus" class="size-(--mw-component-reaction-add-badge-icon-size)" />
  </span>
</span>

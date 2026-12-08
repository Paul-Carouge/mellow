<script module lang="ts">
  // What the navigator's channel and conversation rows share (DESIGN.md §5.3).
  import Icon from "./Icon.svelte";

  export { mutedMark };

  /**
   * A navigator row as a full pill (owner's validated mockup A, 2026-12-08), for channels and
   * conversations alike: the card under the pointer, apricot on its lip when open, bold while
   * unread. No notch or dot outside the pill. A muted row is greyed and never shows unread.
   */
  export function pillRowClasses(isSelected: boolean, hasUnread: boolean, isMuted: boolean) {
    return [
      "flex min-h-(--mw-component-channel-row-pill-height) w-full items-center gap-(--mw-component-channel-row-pill-icon-gap) rounded-full ps-(--mw-component-channel-row-pill-padding-start) pe-(--mw-component-channel-row-pill-padding-end) text-start type-channel-name transition-[color,background-color,box-shadow] duration-(--mw-motion-duration-fast) ease-(--mw-motion-easing-standard) focus-visible:focus-ring-inset",
      isSelected
        ? "bg-(--mw-component-channel-row-pill-background-selected) font-bold text-(--mw-component-channel-row-pill-text-selected) shadow-[0_var(--mw-component-channel-row-pill-lip-height)_0_0_var(--mw-component-channel-row-pill-lip-selected)]"
        : [
            isMuted
              ? "text-(--mw-component-channel-row-text-muted-channel)"
              : hasUnread
                ? "font-bold text-(--mw-component-channel-row-text-unread)"
                : "text-(--mw-component-channel-row-text-read)",
            "hover:bg-(--mw-component-channel-row-pill-background-hover) hover:text-(--mw-component-channel-row-text-hover)",
          ],
    ];
  }
</script>

{#snippet mutedMark()}
  <Icon name="bell-slash" class="size-(--mw-component-channel-row-muted-icon-size) shrink-0 text-(--mw-component-channel-row-muted-icon)" />
{/snippet}

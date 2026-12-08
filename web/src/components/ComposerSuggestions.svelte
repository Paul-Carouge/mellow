<script lang="ts" generics="Suggestion">
  import type { Snippet } from "svelte";

  // The ":na", "@na" and "/" suggestions above the composer (DESIGN.md §5.5, §6.58), Discord's
  // autocomplete. Focus stays in the composer, which points at the active option
  // (`aria-activedescendant`); a click chooses without taking focus from it. A bubble whose title
  // is an apricot tab on its top edge, with pill rows; the active one takes the accent's wash and
  // the navigator's notch (owner's mockup, 2026-12-07). Words wrap rather than truncate.
  interface Props {
    id: string;
    title: string;
    /** The "/" menu: its rows also show a description and the Markdown they write. */
    isWide?: boolean;
    suggestions: readonly Suggestion[];
    keyOf: (suggestion: Suggestion) => string;
    activeIndex: number;
    /** A dotted rule goes before a row that starts a new group (the "/" menu's commands). */
    startsGroup?: (suggestion: Suggestion, index: number) => boolean;
    row: Snippet<[Suggestion, boolean]>;
    onchoose: (suggestion: Suggestion) => void;
    onhover: (index: number) => void;
  }

  let {
    id,
    title,
    isWide = false,
    suggestions,
    keyOf,
    activeIndex,
    startsGroup = () => false,
    row,
    onchoose,
    onhover,
  }: Props = $props();

  /** Keeps the active option in view as the arrows move it. */
  function scrollIntoViewWhenActive(isActive: boolean) {
    return (element: HTMLElement) => {
      if (isActive) {
        element.scrollIntoView({ block: "nearest" });
      }
    };
  }
</script>

<div
  class={[
    "absolute inset-x-0 bottom-full z-20 mx-auto w-full pt-[calc(var(--mw-component-composer-suggestions-tab-height)/2)] sm:mx-0",
    isWide ? "max-w-(--mw-component-composer-suggestions-command-list-width)" : "max-w-(--mw-component-custom-emoji-suggestion-width)",
  ]}
>
  <p
    aria-hidden="true"
    class="tab absolute start-(--mw-component-composer-suggestions-tab-offset) top-0 z-1 flex max-w-[calc(100%_-_2*var(--mw-component-composer-suggestions-tab-offset))] min-h-(--mw-component-composer-suggestions-tab-height) items-center gap-(--mw-component-composer-suggestions-tab-gap) rounded-full bg-(--mw-component-composer-suggestions-tab-background) ps-(--mw-component-composer-suggestions-tab-padding-start) pe-(--mw-component-composer-suggestions-tab-padding-end) type-badge break-words text-(--mw-component-composer-suggestions-tab-text) shadow-[0_var(--mw-component-composer-suggestions-tab-lip-height)_0_var(--mw-component-composer-suggestions-tab-lip)]"
  >
    {title}
  </p>
  <div
    class="flex max-h-(--mw-component-custom-emoji-suggestion-max-height) flex-col overflow-hidden rounded-(--mw-component-composer-suggestions-bubble-radius) border-(length:--mw-component-composer-suggestions-bubble-border-width) border-(--mw-component-composer-suggestions-bubble-border) bg-(--mw-component-composer-suggestions-bubble-background) pt-[calc(var(--mw-component-composer-suggestions-tab-height)/2_+_var(--mw-component-composer-suggestions-bubble-padding-top))] shadow-(--mw-component-context-menu-shadow)"
  >
    <ul
      id="{id}-listbox"
      role="listbox"
      aria-label={title}
      class="flex min-h-0 flex-col overflow-y-auto p-(--mw-component-composer-suggestions-bubble-padding) pt-0 [scrollbar-width:thin]"
    >
      {#each suggestions as suggestion, index (keyOf(suggestion))}
        {@const isActive = index === activeIndex}
        <!-- svelte-ignore a11y_click_events_have_key_events -->
        <li
          id="{id}-option-{index}"
          role="option"
          aria-selected={isActive}
          class={[
            "relative flex min-h-(--mw-component-composer-suggestions-row-min-height) shrink-0 cursor-pointer items-center gap-(--mw-component-composer-suggestions-row-gap) rounded-(--mw-component-composer-suggestions-row-radius) py-(--mw-component-composer-suggestions-row-padding-block) ps-(--mw-component-composer-suggestions-row-padding-start) pe-(--mw-component-composer-suggestions-row-padding-end) type-body transition-colors duration-(--mw-motion-duration-fast) ease-(--mw-motion-easing-standard)",
            isActive
              ? "bg-(--mw-component-composer-suggestions-row-background-active) text-(--mw-component-context-menu-item-text-focus)"
              : "text-(--mw-component-context-menu-item-text)",
            startsGroup(suggestion, index) && "group-start",
          ]}
          {@attach scrollIntoViewWhenActive(isActive)}
          onpointerdown={(event) => event.preventDefault()}
          onpointermove={() => onhover(index)}
          onclick={() => onchoose(suggestion)}
        >
          <!-- The navigator's notch, in the bubble's padding before the row; it springs (app.css). -->
          <span
            aria-hidden="true"
            class={[
              "mw-row-notch pointer-events-none absolute top-1/2 -start-[calc((var(--mw-component-composer-suggestions-bubble-padding)_+_var(--mw-component-channel-row-unread-pill-width))/2)] w-(--mw-component-channel-row-unread-pill-width) -translate-y-1/2 rounded-full bg-(--mw-component-channel-row-selected-notch-color)",
              isActive ? "h-(--mw-component-channel-row-selected-notch-height)" : "h-0",
            ]}
          ></span>
          {@render row(suggestion, isActive)}
        </li>
      {/each}
    </ul>
  </div>
</div>

<style>
  /* The dotted rule between the "/" menu's formatting and its commands. */
  .group-start {
    margin-top: calc(var(--mw-component-composer-suggestions-separator-height) + 2 * var(--mw-space-2xs));
  }
  .group-start::before {
    content: "";
    position: absolute;
    inset-inline: var(--mw-component-composer-suggestions-separator-margin-inline);
    bottom: calc(100% + var(--mw-space-2xs));
    height: var(--mw-component-composer-suggestions-separator-height);
    background: radial-gradient(
        circle,
        var(--mw-component-composer-suggestions-separator-dot) calc(var(--mw-component-composer-suggestions-separator-dot-size) / 2),
        transparent calc(var(--mw-component-composer-suggestions-separator-dot-size) / 2 + 0.5px)
      )
      0 50% / var(--mw-component-composer-suggestions-separator-spacing) 100% repeat-x;
  }
  /* The tab's bullet, in its own ink. */
  .tab::before {
    content: "";
    flex: none;
    width: var(--mw-component-composer-suggestions-tab-dot-size);
    height: var(--mw-component-composer-suggestions-tab-dot-size);
    border-radius: 9999px;
    background: currentColor;
  }
</style>

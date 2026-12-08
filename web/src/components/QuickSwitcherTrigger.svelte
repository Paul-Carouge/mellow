<script lang="ts">
  import { strings } from "../i18n";
  import Icon from "./Icon.svelte";
  import IconButton from "./IconButton.svelte";
  import { lengthTokenInPixels } from "./tokens";

  // "Go to… Ctrl K" in the chat header (DESIGN.md 5.10), beside message search (5.12). It reads
  // as a field but is a button: the field itself lives in the switcher, so typing starts there.
  // Its own header decides its form: below `COLLAPSE_BESIDE_SEARCH_FIELD` beside the search field (a
  // chat next to a docked sheet, before the topic is cut), or below the chat's minimum width beside
  // search's magnifier, it becomes a compass button, so the channel name and topic keep their room
  // and two magnifier buttons never sit side by side. Phones offer it in the chat header's menu.
  interface Props {
    /** Beside the search field it takes its content's width; alone it keeps item 12's 208 px. */
    isBesideSearchField: boolean;
    onopen: () => void;
  }

  let { isBesideSearchField, onopen }: Props = $props();

  // The chat's minimum width plus this trigger and the search field at rest: below it the topic
  // would be cut. Focusing the field takes its extra 80 px from the topic, which truncates.
  const COLLAPSE_BESIDE_SEARCH_FIELD = [
    "size-chat-min-width",
    "component-quick-switcher-trigger-width",
    "component-search-field-width",
  ] as const;

  let isCollapsed = $state(false);

  function followHeaderWidth(element: HTMLElement) {
    const header = element.closest("header");
    if (!header) {
      return;
    }
    const observer = new ResizeObserver(() => {
      const collapseWidthTokens = isBesideSearchField ? COLLAPSE_BESIDE_SEARCH_FIELD : ["size-chat-min-width"];
      isCollapsed = header.clientWidth < collapseWidthTokens.reduce((total, name) => total + lengthTokenInPixels(name), 0);
    });
    observer.observe(header);
    return () => observer.disconnect();
  }
</script>

<span class="contents" {@attach followHeaderWidth}>
  {#if isCollapsed}
    <IconButton
      icon="compass"
      label={strings.chat.goToLabel}
      aria-haspopup="dialog"
      aria-keyshortcuts="Control+K"
      class="mw-round size-(--mw-component-chat-header-round-size)"
      iconClass="size-(--mw-component-chat-header-round-icon-size)"
      onclick={onopen}
    />
  {:else}
    <button
      type="button"
      aria-label={strings.chat.goToLabel}
      aria-keyshortcuts="Control+K"
      class={[
        "mw-sunken-pill group flex h-(--mw-component-search-field-height) min-w-max items-center gap-xs ps-(--mw-component-search-field-padding-start) pe-(--mw-component-search-field-padding-end) type-body text-text-secondary transition-colors duration-(--mw-motion-duration-fast) ease-(--mw-motion-easing-standard) hover:text-text-heading focus-visible:focus-ring pointer-coarse:h-(--mw-size-hit-web-min)",
        isBesideSearchField ? "shrink-0" : "flex-[0_1_var(--mw-component-quick-switcher-trigger-width)]",
      ]}
      onclick={onopen}
    >
      <Icon
        name="magnifying-glass"
        class="size-(--mw-component-quick-switcher-trigger-icon-size) text-(--mw-component-quick-switcher-trigger-icon) transition-colors duration-(--mw-motion-duration-fast) ease-(--mw-motion-easing-standard) group-hover:text-(--mw-component-quick-switcher-trigger-icon-hover)"
      />
      <span class="me-auto">{strings.chat.goTo}</span>
      <span class="flex gap-(--mw-component-search-key-gap)">
        <kbd class="mw-keycap font-sans type-badge">Ctrl</kbd><kbd class="mw-keycap font-sans type-badge">K</kbd>
      </span>
    </button>
  {/if}
</span>

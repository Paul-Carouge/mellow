<script lang="ts">
  import { flushSync, onMount, tick } from "svelte";

  import { strings } from "../i18n";
  import { EMOJI_CATALOGUE, EMOJI_CATEGORY_IDS, type EmojiCategoryId, searchEmoji } from "../lib/emoji-catalogue";
  import { prefersReducedMotion } from "../lib/motion.svelte";
  import type { CustomEmoji } from "../lib/protocol";
  import { displayEmoji, reactionKey } from "../lib/reactions";
  import { foldForSearch } from "../lib/search-text";
  import CustomEmojiImage from "./CustomEmojiImage.svelte";
  import { emojiPreviewOf, nextEmojiCell, sectionAtScrollTop } from "./emoji-grid";
  import Icon, { type IconName } from "./Icon.svelte";
  import { anchorEdgesOf, popoverPositionBesideAnchor } from "./popover-placement";
  import { recentEmoji } from "./recent-emoji.svelte";
  import { lengthTokenInPixels } from "./tokens";

  // The emoji picker (DESIGN.md §6.52): search first, then a bar of categories, then the recently
  // used, the open server's own emoji (§6.58) and the built-in set by category. One Tab stop each for the bar and the emoji; arrows move
  // within them, Page Up and Page Down jump between categories, Enter picks, Esc closes.
  // A light-dismiss popover beside its button, or a sheet at the bottom of a phone's screen. At its
  // foot, a strip shows the emoji pointed at (or the keyboard's) large, with its name and :code:.
  interface Props {
    anchor: HTMLElement;
    isCompact: boolean;
    /**
     * The open server's own emoji, after the recent ones, titled with its name (DESIGN.md §6.58);
     * null in a conversation, where custom emoji are not offered (ADR-0028).
     */
    server: { name: string; emojis: readonly CustomEmoji[] } | null;
    onpick: (emoji: string | CustomEmoji) => void;
    /**
     * Closed by Esc or a click outside; the caller puts focus back only if it was in the picker
     * (or nowhere): a click elsewhere keeps the focus it gave.
     */
    onclose: (shouldReturnFocus: boolean) => void;
  }

  let { anchor, isCompact, server, onpick, onclose }: Props = $props();

  interface Section {
    id: "results" | "recent" | "server" | EmojiCategoryId;
    title: string;
    emoji: readonly (string | CustomEmoji)[];
  }

  const CATEGORY_ICONS: Record<"recent" | EmojiCategoryId, IconName> = {
    recent: "clock",
    people: "smiley",
    nature: "paw-print",
    food: "bowl-food",
    activities: "soccer-ball",
    travel: "airplane-tilt",
    objects: "lightbulb",
    symbols: "heart",
    flags: "flag",
  };

  // Built once: the catalogue never changes while the picker is open.
  const CATEGORY_SECTIONS: readonly Section[] = EMOJI_CATEGORY_IDS.map((category) => ({
    id: category,
    title: strings.emojiPicker.categories[category],
    emoji: EMOJI_CATALOGUE.filter((entry) => entry.category === category).map((entry) => entry.emoji),
  }));

  const id = $props.id();
  let panel: HTMLElement;
  let list: HTMLElement;
  let search = $state<HTMLInputElement | null>(null);
  let query = $state("");
  let position = $state({ top: 0, left: 0 });
  let activeIndex = $state(0);
  let currentSectionIndex = $state(0);
  /** The emoji under the pointer, over all sections; the preview strip shows it first. */
  let hoveredIndex = $state<number | null>(null);

  const isBrowsing = $derived(query.trim() === "");
  // Never an empty section: the keys and the bar count on it.
  const sections = $derived.by((): Section[] => {
    const serverEmojis = server?.emojis ?? [];
    if (!isBrowsing) {
      const folded = foldForSearch(query.trim()).replaceAll(" ", "_");
      const results = [
        ...serverEmojis.filter((emoji) => emoji.name.toLowerCase().includes(folded)),
        ...searchEmoji(query).map((entry) => entry.emoji),
      ];
      return results.length > 0 ? [{ id: "results", title: strings.emojiPicker.results, emoji: results }] : [];
    }
    const recent = recentEmoji().map((emoji) => displayEmoji(reactionKey(emoji)));
    return [
      ...(recent.length > 0 ? [{ id: "recent" as const, title: strings.emojiPicker.recent, emoji: recent }] : []),
      ...(server && serverEmojis.length > 0 ? [{ id: "server" as const, title: server.name, emoji: serverEmojis }] : []),
      ...CATEGORY_SECTIONS,
    ];
  });
  const sectionLengths = $derived(sections.map((section) => section.emoji.length));
  const sectionStarts = $derived(sectionLengths.map((_, index) => sectionLengths.slice(0, index).reduce((total, length) => total + length, 0)));
  const emojiCount = $derived(sectionLengths.reduce((total, length) => total + length, 0));
  // Pointed at, else the keyboard's place (the first of the grid until it moves).
  const previewEmoji = $derived(sections.flatMap((section) => section.emoji)[hoveredIndex ?? activeIndex]);
  const preview = $derived(previewEmoji === undefined ? null : emojiPreviewOf(previewEmoji));

  /**
   * The catalogue is laid out a section per frame: all of it at once made opening take a 150 ms
   * frame. A section not built yet holds its exact future height (the grid's columns times a row,
   * under its heading), so the scrollbar, the offsets and the category bar stay where they were.
   */
  let builtSectionCount = $state(1);
  let sectionLayout = $state<{ columns: number; headingHeight: number; rowHeight: number } | null>(null);

  $effect(() => {
    if (builtSectionCount < sections.length) {
      const frame = requestAnimationFrame(() => (builtSectionCount += 1));
      return () => cancelAnimationFrame(frame);
    }
  });

  /** Before the keys or the bar reach a section: every cell must be there to move to. */
  function buildEverySection() {
    if (builtSectionCount < sections.length) {
      flushSync(() => (builtSectionCount = sections.length));
    }
  }

  function measureSectionLayout() {
    const heading = list.querySelector("section h3");
    const cell = list.querySelector("[data-emoji-cell]");
    if (heading instanceof HTMLElement && cell instanceof HTMLElement) {
      sectionLayout = { columns: columnCount(), headingHeight: heading.offsetHeight, rowHeight: cell.offsetHeight };
    }
  }

  function unbuiltSectionHeight(emojiCount: number): string | undefined {
    if (sectionLayout === null) {
      return undefined;
    }
    return `${sectionLayout.headingHeight + Math.ceil(emojiCount / sectionLayout.columns) * sectionLayout.rowHeight}px`;
  }

  onMount(() => {
    panel.showPopover();
    place();
    search?.focus();
    measureSectionLayout();
    // A phone turned sideways or a wider window changes the columns.
    const observer = new ResizeObserver(measureSectionLayout);
    observer.observe(list);
    return () => observer.disconnect();
  });

  /** Beside the button, a gap away, inside the window: below it when there is room, else above. */
  function place() {
    if (isCompact) {
      return;
    }
    const viewport = { width: window.innerWidth, height: window.innerHeight };
    position = popoverPositionBesideAnchor(anchorEdgesOf(anchor), panel.getBoundingClientRect(), viewport, lengthTokenInPixels("component-emoji-picker-gap"));
  }

  function cells(): HTMLButtonElement[] {
    return [...list.querySelectorAll<HTMLButtonElement>("[data-emoji-cell]")];
  }

  /** How many cells a row of the grid holds, from its laid-out columns (every section has the same). */
  function columnCount(): number {
    const grid = list.querySelector("[data-emoji-grid]");
    if (!grid) {
      return 1;
    }
    return Math.max(getComputedStyle(grid).gridTemplateColumns.split(" ").filter(Boolean).length, 1);
  }

  async function focusCell(index: number) {
    activeIndex = index;
    await tick();
    const cell = cells()[index];
    if (!cell) {
      return;
    }
    cell.focus({ preventScroll: true });
    cell.scrollIntoView({ block: "nearest" });
    // The section's heading sticks to the top of the list: keep the cell out from under it.
    const heading = cell.closest("section")?.querySelector("h3");
    const hiddenBy = heading ? heading.getBoundingClientRect().bottom - cell.getBoundingClientRect().top : 0;
    if (hiddenBy > 0) {
      list.scrollTop -= hiddenBy;
    }
  }

  function handleGridKeydown(event: KeyboardEvent) {
    buildEverySection();
    const current = cells().indexOf(document.activeElement as HTMLButtonElement);
    if (current === -1) {
      return;
    }
    const move = nextEmojiCell(sectionLengths, columnCount(), current, {
      key: event.key,
      isControlHeld: event.ctrlKey || event.metaKey,
    });
    if (move === null) {
      return;
    }
    event.preventDefault();
    if (move === "search") {
      search?.focus();
    } else if (event.key === "PageDown" || event.key === "PageUp") {
      // A new category: its heading goes to the top, as a click in the bar does.
      void focusCell(move).then(() => {
        const section = cells()[move]?.closest("section");
        if (section) {
          list.scrollTop = section.offsetTop;
        }
      });
    } else {
      void focusCell(move);
    }
  }

  function handleSearchKeydown(event: KeyboardEvent) {
    if (event.key === "ArrowDown" && emojiCount > 0) {
      event.preventDefault();
      void focusCell(0);
    } else if (event.key === "Enter" && emojiCount > 0) {
      event.preventDefault();
      cells()[0]?.click();
    }
  }

  /** The bar follows the list: the section whose heading has reached the top is the current one. */
  function followScroll() {
    const tops = [...list.querySelectorAll<HTMLElement>("section")].map((section) => section.offsetTop);
    const isAtEnd = list.scrollTop + list.clientHeight >= list.scrollHeight - 1;
    showAsCurrent(sectionAtScrollTop(tops, list.scrollTop, isAtEnd));
  }

  function showAsCurrent(sectionIndex: number) {
    if (sectionIndex === currentSectionIndex) {
      return;
    }
    currentSectionIndex = sectionIndex;
    // On a phone the bar scrolls sideways: keep the current category in it.
    panel.querySelectorAll("[data-category]")[sectionIndex]?.scrollIntoView({ block: "nearest", inline: "nearest" });
  }

  /** A category from the bar: the list scrolls to it, and the emoji's Tab stop moves to its first. */
  function showSection(index: number) {
    buildEverySection();
    const section = list.querySelectorAll<HTMLElement>("section")[index];
    if (!section) {
      return;
    }
    list.scrollTo({ top: section.offsetTop, behavior: prefersReducedMotion.current ? "instant" : "smooth" });
    currentSectionIndex = index;
    activeIndex = sectionStarts[index] ?? 0;
  }

  function handleCategoryKeydown(event: KeyboardEvent) {
    const buttons = [...panel.querySelectorAll<HTMLButtonElement>("[data-category]")];
    const current = buttons.indexOf(document.activeElement as HTMLButtonElement);
    const last = buttons.length - 1;
    const next =
      event.key === "ArrowRight"
        ? current === last ? 0 : current + 1
        : event.key === "ArrowLeft"
          ? current <= 0 ? last : current - 1
          : event.key === "Home"
            ? 0
            : event.key === "End"
              ? last
              : null;
    if (next === null || current === -1) {
      return;
    }
    event.preventDefault();
    buttons[next]?.focus();
  }
</script>

<div
  bind:this={panel}
  popover="auto"
  role="dialog"
  aria-label={strings.emojiPicker.label}
  class={[
    "fixed m-0 flex-col gap-(--mw-component-emoji-picker-gap) border-(length:--mw-component-emoji-picker-border-width) border-(--mw-component-emoji-picker-border) bg-(--mw-component-emoji-picker-background) p-(--mw-component-emoji-picker-padding) shadow-(--mw-component-emoji-picker-shadow) [&:popover-open]:flex",
    isCompact
      ? "inset-x-0 top-auto bottom-0 h-[calc(var(--mw-component-emoji-picker-height)+env(safe-area-inset-bottom))] max-h-[70dvh] pb-[calc(var(--mw-component-emoji-picker-padding)+env(safe-area-inset-bottom))] w-full max-w-none rounded-t-(--mw-component-emoji-picker-radius) [&:popover-open]:animate-[mw-rise_var(--mw-motion-duration-base)_var(--mw-motion-easing-enter)_both]"
      : "inset-auto h-(--mw-component-emoji-picker-height) max-h-[calc(100dvh-2*var(--mw-space-xs))] w-(--mw-component-emoji-picker-width) max-w-[calc(100vw-2*var(--mw-space-xs))] rounded-(--mw-component-emoji-picker-radius) [&:popover-open]:animate-[mw-drop-in_var(--mw-motion-duration-fast)_var(--mw-motion-easing-enter)_both]",
  ]}
  style:top={isCompact ? undefined : `${position.top}px`}
  style:left={isCompact ? undefined : `${position.left}px`}
  ontoggle={(event) => {
    if (event.newState === "closed") {
      onclose(panel.contains(document.activeElement) || document.activeElement === document.body);
    }
  }}
>
  <!-- A sunken pill, its text written on a quiet dotted rule. -->
  <label
    class="mw-emoji-search flex h-(--mw-component-emoji-picker-search-pill-height) shrink-0 items-center gap-xs rounded-(--mw-component-emoji-picker-search-radius) bg-(--mw-component-emoji-picker-search-background) px-(--mw-component-emoji-picker-search-padding-inline) has-[input:focus-visible]:focus-ring pointer-coarse:h-(--mw-size-hit-web-min)"
  >
    <Icon name="magnifying-glass" class="size-(--mw-component-context-menu-item-icon-size) text-(--mw-component-emoji-picker-search-placeholder)" />
    <span class="sr-only">{strings.emojiPicker.search}</span>
    <span class="mw-emoji-search-rule relative flex min-w-0 flex-1 items-center self-stretch">
    <input
      bind:this={search}
      bind:value={query}
      type="search"
      autocomplete="off"
      spellcheck="false"
      placeholder={strings.emojiPicker.placeholder}
      aria-describedby="{id}-help"
      aria-controls="{id}-emoji"
      class="min-w-0 flex-1 bg-transparent type-body text-(--mw-component-emoji-picker-search-text) outline-none placeholder:text-(--mw-component-emoji-picker-search-placeholder) [&::-webkit-search-cancel-button]:appearance-none"
      oninput={() => {
        activeIndex = 0;
        currentSectionIndex = 0;
        hoveredIndex = null;
        list.scrollTop = 0;
      }}
      onkeydown={handleSearchKeydown}
    />
    </span>
  </label>
  <p id="{id}-help" class="sr-only">{strings.emojiPicker.help}</p>

  {#if isBrowsing}
    <!-- Shortcuts into the list; the list itself stays the one way to reach every emoji. Focus
         lives on the bar's buttons (one Tab stop, arrows between them), never on the bar. -->
    <!-- svelte-ignore a11y_interactive_supports_focus -->
    <div
      role="toolbar"
      aria-label={strings.emojiPicker.categoryBar}
      aria-controls="{id}-emoji"
      class="shrink-0 overflow-x-auto rounded-(--mw-component-emoji-picker-rail-radius) bg-(--mw-component-emoji-picker-rail-background) p-(--mw-component-emoji-picker-rail-padding) [scrollbar-width:none]"
      onkeydown={handleCategoryKeydown}
    >
      <!-- A pill rail of equal tabs; the open one is an apricot button on its lip that springs from
           tab to tab (it moves by its own width, so it lines up however wide the rail grows). -->
      <div class="relative flex w-max min-w-full">
        <span
          aria-hidden="true"
          class="mw-emoji-category-thumb pointer-events-none absolute inset-y-0 left-0 px-(--mw-component-emoji-picker-category-inset)"
          style:width="{100 / sections.length}%"
          style:translate="{currentSectionIndex * 100}% 0"
        >
          <span class="block size-full rounded-(--mw-component-emoji-picker-category-radius) bg-(--mw-component-emoji-picker-category-background-current)"></span>
        </span>
        {#each sections as section, sectionIndex (section.id)}
          {@const isCurrent = sectionIndex === currentSectionIndex}
          {@const firstEmoji = section.emoji[0]}
          <button
            type="button"
            data-category
            aria-label={section.title}
            title={section.title}
            aria-current={isCurrent ? "true" : undefined}
            tabindex={isCurrent ? 0 : -1}
            class={[
              "relative flex h-(--mw-component-emoji-picker-category-size) flex-[1_0_var(--mw-component-emoji-picker-category-size)] items-center justify-center rounded-(--mw-component-emoji-picker-category-radius) transition-colors duration-(--mw-motion-duration-fast) ease-(--mw-motion-easing-standard) focus-visible:focus-ring-inset pointer-coarse:h-(--mw-size-hit-web-min) pointer-coarse:basis-(--mw-size-hit-web-min)",
              isCurrent
                ? "text-(--mw-component-emoji-picker-category-icon-current)"
                : "text-(--mw-component-emoji-picker-category-icon) hover:text-(--mw-component-emoji-picker-category-icon-hover)",
            ]}
            onclick={() => showSection(sectionIndex)}
          >
            {#if section.id === "server" && firstEmoji !== undefined && typeof firstEmoji !== "string"}
              <!-- The server's own emoji: its first one stands for them, as its picture is all they share. -->
              <CustomEmojiImage emoji={firstEmoji} class="size-(--mw-component-emoji-picker-category-icon-size)" isDecorative />
            {:else}
              <Icon
                name={section.id === "results" || section.id === "server" ? "magnifying-glass" : CATEGORY_ICONS[section.id]}
                class="size-(--mw-component-emoji-picker-category-icon-size)"
              />
            {/if}
          </button>
        {/each}
      </div>
    </div>
  {/if}

  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div
    bind:this={list}
    id="{id}-emoji"
    class="relative min-h-0 flex-1 overflow-y-auto [scrollbar-width:thin]"
    onkeydown={handleGridKeydown}
    onscroll={followScroll}
    onpointerleave={() => (hoveredIndex = null)}
  >
    {#if emojiCount === 0}
      <p role="status" class="p-xs type-body text-(--mw-component-emoji-picker-empty-text)">
        {strings.emojiPicker.noResults(query.trim())}
      </p>
    {/if}
    {#each sections as section, sectionIndex (section.id)}
      {@const offset = sectionStarts[sectionIndex] ?? 0}
      {#if sectionIndex >= builtSectionCount}
        <div aria-hidden="true" style:height={unbuiltSectionHeight(section.emoji.length)}></div>
      {:else}
      <section aria-labelledby="{id}-{section.id}">
        <h3
          id="{id}-{section.id}"
          class="mw-bullet-heading sticky top-0 z-1 bg-(--mw-component-emoji-picker-background) px-2xs py-2xs type-category text-(--mw-component-emoji-picker-heading-text)"
        >
          {section.title}
        </h3>
        <div
          data-emoji-grid
          class="grid grid-cols-[repeat(auto-fill,minmax(var(--mw-component-emoji-picker-cell-size),1fr))] justify-items-center px-3xs pointer-coarse:grid-cols-[repeat(auto-fill,minmax(var(--mw-size-hit-web-min),1fr))]"
        >
          {#each section.emoji as emoji, index (typeof emoji === "string" ? emoji : emoji.id)}
            <button
              type="button"
              data-emoji-cell
              tabindex={offset + index === activeIndex ? 0 : -1}
              aria-label={typeof emoji === "string" ? undefined : `:${emoji.name}:`}
              title={typeof emoji === "string" ? undefined : `:${emoji.name}:`}
              class="mw-emoji-cell grid size-(--mw-component-emoji-picker-cell-size) place-items-center rounded-(--mw-component-emoji-picker-cell-hover-radius) text-(length:--mw-component-emoji-picker-emoji-size) leading-none focus-visible:focus-ring-inset pointer-coarse:size-(--mw-size-hit-web-min) pointer-coarse:text-(length:--mw-component-emoji-picker-emoji-size-coarse)"
              onfocus={() => (activeIndex = offset + index)}
              onpointerenter={() => (hoveredIndex = offset + index)}
              onclick={() => onpick(emoji)}
              >{#if typeof emoji === "string"}{emoji}{:else}<CustomEmojiImage
                  {emoji}
                  class="size-(--mw-component-emoji-picker-emoji-size) pointer-coarse:size-(--mw-component-emoji-picker-emoji-size-coarse)"
                  isDecorative
                />{/if}</button
            >
          {/each}
        </div>
      </section>
      {/if}
    {/each}
  </div>

  {#if previewEmoji !== undefined}
    <!-- What the pointer or the keyboard is on, large, with its whole name: the cells already
         name themselves to screen readers. -->
    <div
      aria-hidden="true"
      class="flex min-h-(--mw-component-emoji-picker-preview-min-height) shrink-0 items-center gap-(--mw-component-emoji-picker-preview-gap) rounded-(--mw-component-emoji-picker-preview-radius) bg-(--mw-component-emoji-picker-preview-background) px-(--mw-component-emoji-picker-preview-padding-inline) py-(--mw-component-emoji-picker-preview-padding-block)"
    >
      <span class="grid size-(--mw-component-emoji-picker-preview-emoji-size) shrink-0 place-items-center text-(length:--mw-component-emoji-picker-preview-emoji-size) leading-none"
        >{#if typeof previewEmoji === "string"}{previewEmoji}{:else}<CustomEmojiImage
            emoji={previewEmoji}
            class="size-(--mw-component-emoji-picker-preview-emoji-size)"
            isDecorative
          />{/if}</span
      >
      {#if preview}
        <span class="min-w-0 flex-1 [overflow-wrap:anywhere]">
          <span class="block type-body font-semibold text-(--mw-component-emoji-picker-preview-name-text)">{preview.name}</span>
          <span class="block type-body-sm text-(--mw-component-emoji-picker-preview-code-text)">:{preview.shortcode}:</span>
        </span>
      {/if}
    </div>
  {/if}
</div>

<style>
  .mw-emoji-search {
    box-shadow: inset 0 var(--mw-component-emoji-picker-search-shade-depth) 0 var(--mw-component-emoji-picker-search-shade);
  }
  .mw-emoji-search-rule::after {
    content: "";
    position: absolute;
    inset-inline: 0;
    bottom: var(--mw-component-emoji-picker-search-rule-offset);
    height: var(--mw-component-emoji-picker-search-rule-dot-size);
    background: radial-gradient(
        circle,
        var(--mw-component-emoji-picker-search-rule-color) calc(var(--mw-component-emoji-picker-search-rule-dot-size) / 2),
        transparent calc(var(--mw-component-emoji-picker-search-rule-dot-size) / 2 + 0.5px)
      )
      0 50% / var(--mw-component-emoji-picker-search-rule-spacing) 100% repeat-x;
    pointer-events: none;
  }
  .mw-emoji-category-thumb {
    transition: translate calc(2 * var(--mw-motion-duration-spring)) var(--mw-settle-spring);
  }
  .mw-emoji-category-thumb > span {
    box-shadow: 0 var(--mw-component-emoji-picker-lip-height) 0 var(--mw-component-emoji-picker-category-lip);
  }
  /* The emoji pointed at or focused sits on a round with its lip and grows a little on the icon spring. */
  .mw-emoji-cell {
    transition:
      scale calc(2 * var(--mw-motion-duration-spring)) var(--mw-icon-spring),
      background-color var(--mw-motion-duration-fast) var(--mw-motion-easing-standard);
  }
  .mw-emoji-cell:is(:hover, :focus-visible) {
    background-color: var(--mw-component-emoji-picker-cell-background-hover);
    box-shadow: 0 var(--mw-component-emoji-picker-lip-height) 0 var(--mw-component-emoji-picker-cell-hover-lip);
    scale: var(--mw-component-emoji-picker-cell-hover-scale);
  }
</style>

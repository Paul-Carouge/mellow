<script lang="ts" generics="TabId extends string">
  import { playInterfaceSound } from "./interface-sounds.svelte";

  // Tabs on a dotted track (owner's validated mockup server_da3, 2026-12-08): a thick apricot bar
  // under exactly the chosen word and a bead under its middle, both springing to the next word. A
  // count is a superscript after the word, so it never moves the bar. Left and Right (Home, End)
  // move and choose; one Tab stop for the list.
  interface Tab {
    id: TabId;
    label: string;
    count?: number;
    /** Read instead of the label when the count says more ("Permissions, 5 granted"). */
    accessibleLabel?: string;
  }

  interface Props {
    /** Names the tab list. */
    label: string;
    tabs: readonly Tab[];
    selected: TabId;
    /** Prefix of the tab ids: `${idPrefix}-tab-${id}`. */
    idPrefix: string;
    panelId: string;
    onselect: (id: TabId) => void;
  }

  let { label, tabs, selected, idPrefix, panelId, onselect }: Props = $props();

  let list = $state<HTMLElement | null>(null);
  let indicator = $state<{ left: number; width: number } | null>(null);

  function tabId(id: TabId): string {
    return `${idPrefix}-tab-${id}`;
  }

  function measure() {
    const word = list?.querySelector<HTMLElement>(`#${CSS.escape(tabId(selected))} [data-track-word]`);
    if (!list || !word) {
      indicator = null;
      return;
    }
    const listBox = list.getBoundingClientRect();
    const wordBox = word.getBoundingClientRect();
    indicator = { left: wordBox.left - listBox.left, width: wordBox.width };
  }

  $effect(() => {
    void selected;
    void tabs.map((tab) => tab.label).join();
    measure();
  });

  $effect(() => {
    if (!list) {
      return;
    }
    // Fonts arriving and the page resizing move the words.
    const observer = new ResizeObserver(measure);
    observer.observe(list);
    void document.fonts?.ready.then(measure);
    return () => observer.disconnect();
  });

  function choose(id: TabId) {
    if (id !== selected) {
      playInterfaceSound("navigate");
      onselect(id);
    }
  }

  function chooseWithKeys(event: KeyboardEvent) {
    const index = tabs.findIndex((tab) => tab.id === selected);
    const last = tabs.length - 1;
    const next =
      event.key === "ArrowRight"
        ? (index + 1) % tabs.length
        : event.key === "ArrowLeft"
          ? (index + last) % tabs.length
          : event.key === "Home"
            ? 0
            : event.key === "End"
              ? last
              : null;
    const target = next === null ? undefined : tabs[next];
    if (!target) {
      return;
    }
    event.preventDefault();
    choose(target.id);
    document.getElementById(tabId(target.id))?.focus();
  }
</script>

<div
  bind:this={list}
  role="tablist"
  aria-label={label}
  class="relative flex flex-wrap gap-x-(--mw-component-server-settings-track-gap) pb-(--mw-component-server-settings-track-padding-bottom)"
>
  {#each tabs as tab (tab.id)}
    {@const isSelected = tab.id === selected}
    <button
      id={tabId(tab.id)}
      type="button"
      role="tab"
      aria-selected={isSelected}
      aria-controls={panelId}
      aria-label={tab.accessibleLabel}
      tabindex={isSelected ? 0 : -1}
      class={[
        "relative flex h-(--mw-component-server-settings-track-height) shrink-0 items-center rounded-(--mw-radius-xs) whitespace-nowrap type-heading-md transition-colors duration-(--mw-motion-duration-fast) ease-(--mw-motion-easing-standard) pointer-coarse:h-(--mw-size-hit-web-min)",
        isSelected
          ? "text-(--mw-component-server-settings-track-text-selected)"
          : "text-(--mw-component-server-settings-track-text) hover:text-(--mw-component-server-settings-track-text-hover)",
      ]}
      onclick={() => choose(tab.id)}
      onkeydown={chooseWithKeys}
    >
      <span data-track-word class="relative">
        {tab.label}
        {#if tab.count !== undefined}
          <span
            aria-hidden="true"
            class="absolute end-(--mw-component-server-settings-track-count-offset-x) top-(--mw-component-server-settings-track-count-offset-y) grid h-(--mw-component-server-settings-track-count-size) min-w-(--mw-component-server-settings-track-count-size) place-items-center rounded-full bg-(--mw-component-server-settings-track-count-background) px-(--mw-component-server-settings-track-count-padding-inline) type-badge text-(--mw-component-server-settings-track-count-text)"
          >
            {tab.count}
          </span>
        {/if}
      </span>
    </button>
  {/each}
  <span aria-hidden="true" class="mw-settings-rule pointer-events-none absolute inset-x-0 bottom-(--mw-component-server-settings-track-rule-bottom)"></span>
  {#if indicator}
    <span
      aria-hidden="true"
      class="mw-track-indicator pointer-events-none absolute bottom-(--mw-component-server-settings-track-bar-bottom) h-(--mw-component-server-settings-track-bar-height) rounded-full bg-(--mw-component-server-settings-track-bar)"
      style:left="{indicator.left}px"
      style:width="{indicator.width}px"
    ></span>
    <span
      aria-hidden="true"
      class="mw-track-indicator pointer-events-none absolute bottom-(--mw-component-server-settings-track-knob-bottom) size-(--mw-component-server-settings-track-knob-size) -translate-x-1/2 rounded-full bg-(--mw-component-server-settings-track-bar) shadow-[0_0_0_var(--mw-component-server-settings-track-knob-ring)_var(--mw-component-settings-content-background)]"
      style:left="{indicator.left + indicator.width / 2}px"
    ></span>
  {/if}
</div>

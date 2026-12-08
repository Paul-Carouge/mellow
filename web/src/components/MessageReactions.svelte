<script lang="ts">
  import { onDestroy, onMount } from "svelte";

  import { strings } from "../i18n";
  import type { CustomEmoji, PublicUser, ReactionSummary, Snowflake } from "../lib/protocol";
  import { reactionAppearance } from "./custom-emoji";
  import { displayName } from "./format";
  import ReactionEmoji from "./ReactionEmoji.svelte";
  import AddReactionGlyph from "./AddReactionGlyph.svelte";
  import { playInterfaceSound } from "./interface-sounds.svelte";
  import { createPopoverToggle } from "./popover-toggle";
  import { durationTokenInMilliseconds, lengthTokenInPixels } from "./tokens";

  // Reaction pills under a message (DESIGN.md §5.4, owner's mockup A, 2026-12-08): the emoji in a
  // disc and the count, each pill on its lip, yours in apricot; a click adds or takes back their
  // reaction, and the count pops. Hovering or focusing a chip names who
  // reacted, asked from the instance only then.
  interface Props {
    reactions: readonly ReactionSummary[];
    /** Server emoji by id, for their pictures; a custom key missing here is a deleted emoji. */
    customEmojis: ReadonlyMap<Snowflake, CustomEmoji>;
    currentUserId: Snowflake;
    /** Joining an existing reaction: the user sees the message's history. */
    canJoin: boolean;
    /** A new emoji also needs `ADD_REACTIONS`. */
    canAddNew: boolean;
    /** The picker it opened is open: the add button stays, for focus to come back to. */
    isHeld: boolean;
    ontoggle: (emoji: string) => void;
    onopenpicker: (anchor: HTMLElement) => void;
    loadUsers: (emoji: string) => Promise<PublicUser[]>;
  }

  let { reactions, customEmojis, currentUserId, canJoin, canAddNew, isHeld, ontoggle, onopenpicker, loadUsers }: Props = $props();

  /** Others named before "and 3 others", as on Discord. */
  const NAMED_PEOPLE = 3;
  const id = $props.id();
  let tooltip: HTMLElement;
  let tooltipText = $state("");
  let tooltipEmoji = $state<string | null>(null);
  let tooltipPosition = $state({ top: 0, left: 0 });
  let showTimer: ReturnType<typeof setTimeout> | undefined;
  /** Who reacted, per emoji, for the count it had: a new count asks again. */
  const reactorSentenceByEmoji = new Map<string, { count: number; text: string }>();
  let list = $state<HTMLElement | null>(null);
  const pickerToggle = createPopoverToggle(() => isHeld);

  // A chip that went (its last reaction removed, here or elsewhere) takes its tooltip with it.
  $effect(() => {
    if (tooltipEmoji !== null && !reactions.some((reaction) => reaction.emoji === tooltipEmoji)) {
      hideTooltip();
    }
  });

  onDestroy(hideTooltip);

  // The counts last drawn, per emoji: a count that changes, or a pill that comes after the list
  // first drew, pops; pills drawn with the list (a message scrolled into view) stay still.
  const drawnCountByEmoji = new Map<string, number>();
  let hasDrawn = false;
  onMount(() => {
    // After this flush's attachments, which draw the first pills.
    queueMicrotask(() => {
      hasDrawn = true;
    });
  });
  // A pill that went forgets its count, so coming back it pops.
  $effect(() => {
    for (const emoji of drawnCountByEmoji.keys()) {
      if (!reactions.some((reaction) => reaction.emoji === emoji)) {
        drawnCountByEmoji.delete(emoji);
      }
    }
  });

  function popWhenCountChanges(emoji: string, count: number) {
    return (element: HTMLElement) => {
      const drawn = drawnCountByEmoji.get(emoji);
      drawnCountByEmoji.set(emoji, count);
      if (drawn === count || (drawn === undefined && !hasDrawn)) {
        return;
      }
      // Restarts the animation when the count changes again before it ends.
      element.classList.remove("is-popping");
      void element.offsetWidth;
      element.classList.add("is-popping");
    };
  }

  /**
   * Taking back the last reaction of an emoji removes its chip, focus with it: focus moves first
   * to the add button, or to the message.
   */
  function toggle(chip: HTMLElement, reaction: ReactionSummary) {
    if (reaction.me && reaction.count === 1 && chip.matches(":focus")) {
      const addButton = list?.querySelector<HTMLElement>("[data-add-reaction]");
      (addButton ?? chip.closest<HTMLElement>("[data-row-key]"))?.focus();
      hideTooltip();
    }
    ontoggle(reaction.emoji);
  }

  function sentenceFor(reaction: ReactionSummary, users: readonly PublicUser[]): string {
    const others = users.filter((user) => user.id !== currentUserId);
    const named = others.slice(0, NAMED_PEOPLE).map(displayName);
    const unnamed = Math.max(reaction.count - (reaction.me ? 1 : 0) - named.length, 0);
    return strings.reactions.reactedWith(reaction.me, named, unnamed, reactionAppearance(reaction.emoji, customEmojis).label);
  }

  function showTooltip(chip: HTMLElement, reaction: ReactionSummary) {
    clearTimeout(showTimer);
    showTimer = setTimeout(() => void openTooltip(chip, reaction), durationTokenInMilliseconds("motion-delay-tooltip"));
  }

  async function openTooltip(chip: HTMLElement, reaction: ReactionSummary) {
    tooltipEmoji = reaction.emoji;
    const cached = reactorSentenceByEmoji.get(reaction.emoji);
    tooltipText = cached?.count === reaction.count ? cached.text : strings.reactions.loadingWho;
    if (!tooltip.matches(":popover-open")) {
      tooltip.showPopover();
    }
    const chipBounds = chip.getBoundingClientRect();
    const tooltipBounds = tooltip.getBoundingClientRect();
    tooltipPosition = {
      top: Math.max(chipBounds.top - tooltipBounds.height - lengthTokenInPixels("space-2xs"), 0),
      left: Math.min(
        Math.max(chipBounds.left + chipBounds.width / 2 - tooltipBounds.width / 2, 0),
        window.innerWidth - tooltipBounds.width,
      ),
    };
    if (cached?.count === reaction.count) {
      return;
    }
    try {
      const text = sentenceFor(reaction, await loadUsers(reaction.emoji));
      reactorSentenceByEmoji.set(reaction.emoji, { count: reaction.count, text });
      if (tooltipEmoji === reaction.emoji) {
        tooltipText = text;
      }
    } catch (error) {
      console.warn("loading who reacted failed", error);
      if (tooltipEmoji === reaction.emoji) {
        tooltipText = strings.reactions.whoFailed;
      }
    }
  }

  function hideTooltip() {
    clearTimeout(showTimer);
    tooltipEmoji = null;
    if (tooltip?.matches(":popover-open")) {
      tooltip.hidePopover();
    }
  }
</script>

{#if reactions.length > 0}
  <ul
    bind:this={list}
    aria-label={strings.reactions.reactions}
    class="mt-(--mw-component-reaction-margin-top) flex flex-wrap items-center gap-(--mw-component-reaction-list-gap)"
  >
    {#each reactions as reaction (reaction.emoji)}
      {@const appearance = reactionAppearance(reaction.emoji, customEmojis)}
      <!-- A deleted emoji's reaction can still be joined and taken back (ADR-0028). -->
      {@const isUsable = reaction.me || canJoin}
      <li>
        <button
          type="button"
          aria-pressed={reaction.me}
          aria-disabled={!isUsable}
          aria-label={strings.reactions.chip(appearance.label, reaction.count)}
          aria-describedby={tooltipEmoji === reaction.emoji ? `${id}-tooltip` : undefined}
          class="reaction-pill type-button font-extrabold tabular-nums focus-visible:focus-ring pointer-coarse:h-(--mw-size-hit-web-min)"
          onclick={(event) => isUsable && toggle(event.currentTarget, reaction)}
          onpointerenter={(event) => showTooltip(event.currentTarget, reaction)}
          onpointerleave={hideTooltip}
          onfocus={(event) => showTooltip(event.currentTarget, reaction)}
          onblur={hideTooltip}
        >
          <span class="reaction-disc"><ReactionEmoji {appearance} /></span>
          <span aria-hidden="true" class="reaction-count" {@attach popWhenCountChanges(reaction.emoji, reaction.count)}>{reaction.count}</span>
        </button>
      </li>
    {/each}
    {#if canAddNew}
      <li class={["invisible group-focus-within:visible group-hover:visible pointer-coarse:visible", isHeld && "visible"]}>
        <button
          type="button"
          data-add-reaction
          aria-label={strings.reactions.addReaction}
          title={strings.reactions.addReaction}
          class="add-pill focus-visible:focus-ring pointer-coarse:h-(--mw-size-hit-web-min) pointer-coarse:min-w-(--mw-size-hit-web-min)"
          onpointerdown={pickerToggle.notePress}
          onclick={(event) => {
            if (pickerToggle.shouldOpenOnClick()) {
              playInterfaceSound("press");
              onopenpicker(event.currentTarget);
            }
          }}
        >
          <AddReactionGlyph />
        </button>
      </li>
    {/if}
  </ul>
{/if}

<div
  bind:this={tooltip}
  id="{id}-tooltip"
  popover="manual"
  role="tooltip"
  class="fixed inset-auto m-0 max-w-(--mw-component-tooltip-max-width) rounded-(--mw-component-tooltip-radius) bg-(--mw-component-tooltip-background) px-(--mw-component-tooltip-padding-inline) py-(--mw-component-tooltip-padding-block) type-tooltip text-(--mw-component-tooltip-text) shadow-(--mw-component-tooltip-shadow)"
  style:top="{tooltipPosition.top}px"
  style:left="{tooltipPosition.left}px"
>
  {tooltipText}
</div>

<style>
  /* A pill on its lip that rises under the pointer and sinks when pressed, its lower edge staying
     put (the filled buttons' spring, app.css). */
  .reaction-pill {
    --pill-lip: var(--mw-component-reaction-pill-lip);
    position: relative;
    display: flex;
    align-items: center;
    gap: var(--mw-component-reaction-gap);
    height: var(--mw-component-reaction-height);
    padding-inline: var(--mw-component-reaction-padding-start) var(--mw-component-reaction-padding-end);
    border-radius: var(--mw-component-reaction-pill-radius);
    background-color: var(--mw-component-reaction-pill-background);
    color: var(--mw-component-reaction-pill-text);
    box-shadow: 0 var(--mw-component-reaction-lip-height) 0 0 var(--pill-lip);
    white-space: nowrap;
    transition-property: color, background-color, transform, box-shadow;
    transition-duration: var(--mw-motion-duration-fast), var(--mw-motion-duration-fast),
      calc(2 * var(--mw-component-button-lift-spring-response)), calc(2 * var(--mw-component-button-lift-spring-response));
    transition-timing-function: var(--mw-motion-easing-standard), var(--mw-motion-easing-standard), var(--mw-button-spring),
      var(--mw-button-spring);
  }
  .reaction-pill[aria-pressed="true"] {
    --pill-lip: var(--mw-component-reaction-pill-lip-me);
    background-color: var(--mw-component-reaction-pill-background-me);
    color: var(--mw-component-reaction-pill-text-me);
  }
  .reaction-pill:not([aria-disabled="true"]) {
    cursor: pointer;
  }
  .reaction-pill:not([aria-disabled="true"]):hover {
    transform: translateY(calc(var(--mw-component-reaction-lip-height) - var(--mw-component-reaction-lip-height-hover)));
    box-shadow: 0 var(--mw-component-reaction-lip-height-hover) 0 0 var(--pill-lip);
  }
  .reaction-pill:not([aria-disabled="true"]):active {
    transform: translateY(calc(var(--mw-component-reaction-lip-height) - var(--mw-component-reaction-lip-height-pressed)));
    box-shadow: 0 var(--mw-component-reaction-lip-height-pressed) 0 0 var(--pill-lip);
  }
  .reaction-disc {
    display: grid;
    flex: none;
    place-items: center;
    width: var(--mw-component-reaction-disc-size);
    height: var(--mw-component-reaction-disc-size);
    border-radius: 9999px;
    background-color: var(--mw-component-reaction-disc-background);
  }
  .reaction-pill[aria-pressed="true"] .reaction-disc {
    background-color: var(--mw-component-reaction-disc-background-me);
  }
  .reaction-count {
    display: inline-block;
  }
  .reaction-count:global(.is-popping) {
    animation: reaction-count-pop var(--mw-component-reaction-count-pop-duration) var(--mw-motion-easing-standard);
  }
  @keyframes reaction-count-pop {
    40% {
      transform: translateY(calc(-1 * var(--mw-component-reaction-count-pop-rise))) scale(var(--mw-component-reaction-count-pop-scale));
    }
    70% {
      transform: translateY(0) scale(0.94);
    }
  }
  .add-pill {
    display: grid;
    place-items: center;
    width: var(--mw-component-reaction-add-width);
    height: var(--mw-component-reaction-height);
    border: var(--mw-component-reaction-add-border-width) dashed var(--mw-component-reaction-add-border);
    border-radius: var(--mw-component-reaction-pill-radius);
    color: var(--mw-component-reaction-add-icon);
    cursor: pointer;
    transition-property: color, border-color, transform;
    transition-duration: var(--mw-motion-duration-fast), var(--mw-motion-duration-fast),
      calc(2 * var(--mw-component-button-lift-spring-response));
    transition-timing-function: var(--mw-motion-easing-standard), var(--mw-motion-easing-standard), var(--mw-button-spring);
  }
  .add-pill:hover {
    border-color: var(--mw-component-reaction-add-border-hover);
    color: var(--mw-component-reaction-add-icon-hover);
    transform: translateY(calc(var(--mw-component-reaction-lip-height) - var(--mw-component-reaction-lip-height-hover)));
  }
  .add-pill:active {
    transform: translateY(var(--mw-motion-press-offset));
  }
  @media (prefers-reduced-motion: reduce) {
    .reaction-pill:not([aria-disabled="true"]):hover,
    .add-pill:hover {
      transform: none;
    }
    .reaction-pill:not([aria-disabled="true"]):hover {
      box-shadow: 0 var(--mw-component-reaction-lip-height) 0 0 var(--pill-lip);
    }
    .reaction-count:global(.is-popping) {
      animation: none;
    }
  }
</style>

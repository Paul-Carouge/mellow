<script lang="ts">
  import { untrack } from "svelte";

  import { liveAnnouncer } from "../lib/checklists";
  import Icon from "./Icon.svelte";
  import { knobPressPoint, movedKnobPress, trackPointOfValue, valueAtTrackPoint, valueAfterKey, type KnobPress } from "./progress-drag";
  import { lengthTokenInPixels } from "./tokens";

  // A progress bar's level (docs/design/web-checklists-and-progress.md, ADR-0047, owner's validated
  // Soft Anime mockup 6A): a thick hollow track, an apricot fill striped on the diagonal standing on
  // its lip, and a round white knob with a star at the fill's end. Read only, it is a
  // `progressbar` named by its card's heading; whoever may update the bar drags the knob instead
  // (owner, 2026-12-08), a `slider` that follows the pointer by whole steps once it moved past the
  // drag start distance (a click changes nothing), answers the arrow, Page Up, Page Down, Home and
  // End keys, and sends one change when let go. A read-only bar's change is said in a polite live
  // region, since screen readers do not announce a progress bar's new value on their own (the
  // slider says its own); the first value is not, so a page of history stays quiet.
  interface Props {
    labelledBy: string;
    value: number;
    maximum: number;
    /** 0 to 100. */
    percent: number;
    /** "3 of 5 done": the value a screen reader says. */
    spoken: string;
    /** Whoever may update the bar: the knob is a slider. */
    canDrag?: boolean;
    /** The value under the pointer or the keys while it moves, `null` once let go. */
    ondraft?: (value: number | null) => void;
    /** The value let go on, when it differs from the bar's. */
    oncommit?: (value: number) => void;
  }

  let { labelledBy, value, maximum, percent, spoken, canDrag = false, ondraft, oncommit }: Props = $props();

  const announce = liveAnnouncer(untrack(() => spoken));
  const announcement = $derived(announce(spoken));
  let track = $state<HTMLDivElement | null>(null);
  let isDragging = $state(false);
  // The bar's value when the drag or the keys began, to know whether anything changed.
  let startValue: number | null = null;
  let press: KnobPress | null = null;

  function isRightToLeft(): boolean {
    return track !== null && getComputedStyle(track).direction === "rtl";
  }

  /** The value at the track point `point`, or the bar's while the track is not laid out. */
  function valueAt(point: number): number {
    const box = track?.getBoundingClientRect();
    return box ? valueAtTrackPoint(point, box.left, box.width, maximum, isRightToLeft()) : value;
  }

  function begin() {
    startValue ??= value;
  }

  function finish(finalValue: number) {
    const started = startValue;
    startValue = null;
    ondraft?.(null);
    if (started !== null && finalValue !== started) {
      oncommit?.(finalValue);
    }
  }

  function grab(event: PointerEvent & { currentTarget: HTMLElement }) {
    if (!canDrag || event.button !== 0) {
      return;
    }
    event.preventDefault();
    event.currentTarget.setPointerCapture(event.pointerId);
    event.currentTarget.focus();
    const box = track?.getBoundingClientRect();
    if (!box) {
      return;
    }
    isDragging = true;
    begin();
    press = {
      startX: event.clientX,
      startPoint: trackPointOfValue(value, box.left, box.width, maximum, isRightToLeft()),
      hasMoved: false,
    };
  }

  /** The value under the dragged knob, `null` until the press moved past the start distance. */
  function draggedValue(event: PointerEvent): number | null {
    if (press === null) {
      return null;
    }
    press = movedKnobPress(press, event.clientX, lengthTokenInPixels("component-channel-drag-start-distance"));
    const point = knobPressPoint(press, event.clientX);
    return point === null ? null : valueAt(point);
  }

  function follow(event: PointerEvent) {
    const dragged = isDragging ? draggedValue(event) : null;
    if (dragged !== null) {
      ondraft?.(dragged);
    }
  }

  function release(event: PointerEvent) {
    if (!isDragging) {
      return;
    }
    const dragged = draggedValue(event);
    isDragging = false;
    press = null;
    finish(dragged ?? startValue ?? value);
  }

  // The browser took the pointer over (a scroll, a system gesture): the drag is dropped unsent.
  function cancel() {
    if (!isDragging) {
      return;
    }
    isDragging = false;
    press = null;
    startValue = null;
    ondraft?.(null);
  }

  function step(event: KeyboardEvent) {
    const next = valueAfterKey(event.key, value, maximum, getComputedStyle(event.currentTarget as Element).direction === "rtl");
    if (next === null) {
      return;
    }
    event.preventDefault();
    begin();
    ondraft?.(next);
  }

  // One change per run of keys: sent when the key is let go.
  function stepDone(event: KeyboardEvent) {
    if (startValue !== null && valueAfterKey(event.key, value, maximum, false) !== null) {
      finish(value);
    }
  }
</script>

<div
  bind:this={track}
  role={canDrag ? undefined : "progressbar"}
  aria-labelledby={canDrag ? undefined : labelledBy}
  aria-valuemin={canDrag ? undefined : 0}
  aria-valuemax={canDrag ? undefined : maximum}
  aria-valuenow={canDrag ? undefined : value}
  aria-valuetext={canDrag ? undefined : spoken}
  style:--meter-share="{percent}%"
  class="track relative my-[calc((var(--mw-component-progress-bar-knob-size)-var(--mw-component-progress-bar-track-height))/2)] h-(--mw-component-progress-bar-track-height) w-full rounded-full bg-(--mw-component-message-card-well-background)"
>
  <span aria-hidden="true" class={["fill absolute inset-y-0 start-0 rounded-full", isDragging && "is-dragging"]}></span>
  {#if canDrag}
    <span
      role="slider"
      tabindex="0"
      aria-labelledby={labelledBy}
      aria-valuemin={0}
      aria-valuemax={maximum}
      aria-valuenow={value}
      aria-valuetext={spoken}
      class={[
        "knob absolute top-1/2 grid size-(--mw-component-progress-bar-knob-size) -translate-y-1/2 cursor-grab touch-none place-items-center rounded-full bg-(--mw-component-message-card-knob) text-(--mw-component-progress-bar-knob-icon) outline-none focus-visible:focus-ring",
        isDragging && "is-dragging cursor-grabbing",
      ]}
      onpointerdown={grab}
      onpointermove={follow}
      onpointerup={release}
      onpointercancel={cancel}
      onkeydown={step}
      onkeyup={stepDone}
      onblur={() => startValue !== null && finish(value)}
    >
      <Icon name="star" class="star size-(--mw-component-progress-bar-knob-icon-size)" />
    </span>
  {:else}
    <span
      aria-hidden="true"
      class="knob absolute top-1/2 grid size-(--mw-component-progress-bar-knob-size) -translate-y-1/2 place-items-center rounded-full bg-(--mw-component-message-card-knob) text-(--mw-component-progress-bar-knob-icon)"
    >
      <Icon name="star" class="star size-(--mw-component-progress-bar-knob-icon-size)" />
    </span>
  {/if}
</div>
<span class="sr-only" aria-live="polite">{canDrag ? "" : announcement}</span>

<style>
  .track {
    box-shadow: inset 0 var(--mw-component-message-card-well-inset-height) 0 0 var(--mw-component-message-card-well-inset);
  }
  /* Animated only when motion is allowed: the duration tokens are 0 under reduced motion. */
  .fill {
    inline-size: var(--meter-share);
    background: repeating-linear-gradient(
      120deg,
      var(--mw-component-progress-bar-fill) 0 var(--mw-component-progress-bar-fill-stripe-width),
      var(--mw-component-progress-bar-fill-stripe) var(--mw-component-progress-bar-fill-stripe-width)
        calc(2 * var(--mw-component-progress-bar-fill-stripe-width))
    );
    /* One tile is one stripe pair across: the stripes slide by a tile, so the loop has no seam
       (at 120deg a pair spans its width over sin 60deg along the fill). */
    --stripe-tile: calc(2 * var(--mw-component-progress-bar-fill-stripe-width) / 0.8660254);
    background-size: var(--stripe-tile) 100%;
    box-shadow: 0 var(--mw-component-progress-bar-fill-lip-height) 0 0 var(--mw-component-progress-bar-fill-lip);
    transition: inline-size var(--mw-motion-duration-slow) var(--mw-motion-easing-standard);
    animation: stripes-slide var(--mw-component-progress-bar-stripe-duration) linear infinite;
  }
  @keyframes stripes-slide {
    from {
      background-position-x: 0;
    }
    to {
      background-position-x: var(--stripe-tile);
    }
  }
  /* The star sways gently in its knob. */
  .knob :global(.star) {
    animation: star-sway var(--mw-component-progress-bar-knob-wiggle-duration) ease-in-out infinite;
  }
  @keyframes star-sway {
    0%,
    100% {
      rotate: calc(var(--mw-component-progress-bar-knob-wiggle-angle) * -1deg);
    }
    50% {
      rotate: calc(var(--mw-component-progress-bar-knob-wiggle-angle) * 1deg);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .fill,
    .knob :global(.star) {
      animation: none;
    }
  }
  .knob {
    /* Centred on the fill's end, never past the track's ends. */
    inset-inline-start: clamp(
      0px,
      calc(var(--meter-share) - var(--mw-component-progress-bar-knob-size) / 2),
      calc(100% - var(--mw-component-progress-bar-knob-size))
    );
    box-shadow: 0 var(--mw-component-progress-bar-knob-lip-height) 0 0 var(--mw-component-message-card-knob-lip);
    transition:
      inset-inline-start var(--mw-motion-duration-slow) var(--mw-motion-easing-standard),
      scale var(--mw-motion-duration-fast) var(--mw-motion-easing-standard);
  }
  /* While dragged, the knob and the fill follow the pointer at once, and the star grows a little. */
  .fill.is-dragging {
    transition: none;
  }
  .knob.is-dragging {
    transition: scale var(--mw-motion-duration-fast) var(--mw-motion-easing-standard);
  }
  .knob.is-dragging {
    scale: var(--mw-component-progress-bar-knob-drag-scale);
  }
</style>

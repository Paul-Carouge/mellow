<script lang="ts">
  import { strings } from "../i18n";
  import { prefersReducedMotion } from "../lib/motion.svelte";
  import Button from "./Button.svelte";
  import Icon from "./Icon.svelte";
  import { playInterfaceSound } from "./interface-sounds.svelte";
  import { durationTokenInMilliseconds, lengthTokenInPixels } from "./tokens";

  // DESIGN.md §5.8: slides up at the bottom of the settings page while a form differs from what is
  // stored. Leaving then is refused: the bar shakes (not under reduced motion), turns red-bordered
  // and asks to save or reset first, as Discord does.
  interface Props {
    /** Raised by each refused attempt to leave; 0 until the first. */
    attention: number;
    isSaving: boolean;
    errorMessage?: string;
    isSaveEnabled?: boolean;
    onreset: () => void;
    onsave: () => void;
  }

  let { attention, isSaving, errorMessage = "", isSaveEnabled = true, onreset, onsave }: Props = $props();

  let bar = $state<HTMLElement | null>(null);

  $effect(() => {
    if (attention === 0 || !bar || prefersReducedMotion.current) {
      return;
    }
    const distance = lengthTokenInPixels("component-unsaved-bar-shake-distance");
    const swings = Number(
      getComputedStyle(document.documentElement).getPropertyValue("--mw-component-unsaved-bar-shake-swing-count"),
    );
    // Each swing smaller than the last, alternating sides.
    const keyframes = Array.from({ length: swings }, (_, index) => ({
      transform: `translateX(${(index % 2 === 0 ? 1 : -1) * distance * (1 - index / swings)}px)`,
    }));
    const animation = bar.animate([{ transform: "none" }, ...keyframes, { transform: "none" }], {
      duration: durationTokenInMilliseconds("component-unsaved-bar-shake-step-duration") * swings,
    });
    return () => animation.cancel();
  });
</script>

<!-- A dark floating pill on its lip (owner's validated mockup, 2026-12-08). Narrow, the buttons take
     a line of their own and share its whole width (`.mw-unsaved-bar` in app.css). -->
<div class="mw-unsaved-bar sticky bottom-0 pb-(--mw-component-unsaved-bar-margin-bottom)">
  <div
    bind:this={bar}
    class={[
      "flex min-h-(--mw-component-unsaved-bar-min-height) flex-wrap items-center gap-x-(--mw-component-unsaved-bar-column-gap) gap-y-(--mw-component-unsaved-bar-row-gap) rounded-(--mw-component-unsaved-bar-radius) bg-(--mw-component-unsaved-bar-background) py-(--mw-component-unsaved-bar-padding-block) ps-(--mw-component-unsaved-bar-padding-leading) pe-(--mw-component-unsaved-bar-padding-trailing) shadow-[0_var(--mw-component-unsaved-bar-lip-height)_0_0_var(--mw-component-unsaved-bar-lip)] motion-safe:animate-[mw-rise_var(--mw-component-unsaved-bar-slide-duration)_var(--mw-motion-easing-enter)_both]",
      attention > 0 &&
        "outline-(length:--mw-component-unsaved-bar-border-attention-width) outline-(--mw-component-unsaved-bar-border-attention) outline-solid",
    ]}
  >
    <p
      role="alert"
      class="flex min-w-0 flex-[1_1_var(--mw-component-roles-list-width)] items-center gap-(--mw-component-unsaved-bar-icon-gap) type-body font-bold text-(--mw-component-unsaved-bar-text)"
    >
      {#if errorMessage}
        <Icon name="warning-circle" class="size-(--mw-component-unsaved-bar-icon-size) shrink-0 text-(--mw-component-unsaved-bar-error-text)" />
        <span class="text-(--mw-component-unsaved-bar-error-text)">{errorMessage}</span>
      {:else}
        <Icon name="warning-circle" class="size-(--mw-component-unsaved-bar-icon-size) shrink-0 text-(--mw-component-unsaved-bar-icon)" />
        <span>{attention > 0 ? strings.serverSettings.unsaved.saveOrReset : strings.serverSettings.unsaved.careful}</span>
      {/if}
    </p>
    <div class="mw-unsaved-actions ms-auto flex items-center gap-(--mw-component-unsaved-bar-button-gap)">
      <button
        type="button"
        disabled={isSaving}
        class="mw-unsaved-reset grid h-(--mw-component-unsaved-bar-button-height) place-items-center rounded-full px-(--mw-component-unsaved-bar-ghost-padding-inline) type-button whitespace-nowrap text-(--mw-component-unsaved-bar-ghost-text) transition-colors duration-(--mw-motion-duration-fast) hover:bg-(--mw-component-unsaved-bar-ghost-background-hover) hover:text-(--mw-component-unsaved-bar-ghost-text-hover) disabled:cursor-not-allowed"
        onclick={() => {
          playInterfaceSound("press");
          onreset();
        }}
      >
        {strings.serverSettings.unsaved.reset}
      </button>
      <Button variant="primary" icon="check" isIconInDisk class="mw-unsaved-save" isDisabled={isSaving || !isSaveEnabled} onclick={onsave}>
        {isSaving ? strings.serverSettings.unsaved.saving : strings.serverSettings.unsaved.saveChanges}
      </Button>
    </div>
  </div>
</div>

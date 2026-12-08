<script lang="ts">
  import { strings } from "../i18n";
  import { progressPercent } from "../lib/checklists";
  import type { ProgressBar } from "../lib/protocol";
  import Button from "./Button.svelte";
  import { MESSAGE_CARD_ACCENT_CHIP_CLASS, MESSAGE_CARD_CLASS } from "./message-card";
  import MessageCardHeading from "./MessageCardHeading.svelte";
  import { createValueSender } from "./progress-drag";
  import ProgressMeter from "./ProgressMeter.svelte";

  // A progress bar in a message (docs/design/web-checklists-and-progress.md, ADR-0047, owner's
  // validated Soft Anime mockup 6A): the raised card, its gauge and label with the level in an
  // apricot chip, the striped track; its author and moderators drag its knob (owner, 2026-12-08)
  // or type the exact value behind "Update".
  interface Props {
    bar: ProgressBar;
    isPending?: boolean;
    canEdit: boolean;
    onupdate?: () => void;
    /** Resolves `true` once the instance took the dragged value. */
    onsetvalue?: (value: number) => Promise<boolean>;
  }

  let { bar, isPending = false, canEdit, onupdate, onsetvalue }: Props = $props();

  const id = $props.id();
  // The value under the knob while it moves, then the one sent until the instance answers; a
  // refusal puts the bar back where it was.
  let draftValue = $state<number | null>(null);
  let sentValue = $state<number | null>(null);
  const shownValue = $derived(draftValue ?? sentValue ?? bar.value);
  const percent = $derived(progressPercent(shownValue, bar.maximum));

  const sendValue = createValueSender((value) => (sentValue = value));

  function commit(value: number) {
    if (onsetvalue) {
      void sendValue(value, onsetvalue);
    }
  }
</script>

<section aria-labelledby="{id}-label" class="mt-3xs mb-(--mw-component-message-card-lip-height) max-w-(--mw-component-checklist-max-width) {MESSAGE_CARD_CLASS}">
  <MessageCardHeading id="{id}-label" icon="gauge" title={bar.label}>
    {#snippet trailing()}
      <span aria-hidden="true" class={MESSAGE_CARD_ACCENT_CHIP_CLASS}>{strings.progressBars.figure(shownValue, bar.maximum, percent)}</span>
    {/snippet}
  </MessageCardHeading>
  <ProgressMeter
    labelledBy="{id}-label"
    value={shownValue}
    maximum={bar.maximum}
    {percent}
    spoken={strings.progressBars.spoken(shownValue, bar.maximum, percent)}
    canDrag={canEdit && !isPending && onsetvalue !== undefined}
    ondraft={(value) => (draftValue = value)}
    oncommit={commit}
  />
  {#if canEdit && !isPending}
    <div class="flex justify-end">
      <Button variant="dark" size="small" icon="pencil-simple" onclick={() => onupdate?.()}>
        {strings.progressBars.update}
      </Button>
    </div>
  {/if}
</section>

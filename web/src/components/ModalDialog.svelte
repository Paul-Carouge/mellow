<script lang="ts">
  import { onMount, tick, type Snippet } from "svelte";

  import { strings } from "../i18n";
  import Button from "./Button.svelte";
  import { type DialogSubmission, trackDialogSubmission } from "./dialog-submission";
  import Icon, { type IconName } from "./Icon.svelte";
  import IconButton from "./IconButton.svelte";
  import { playInterfaceSound } from "./interface-sounds.svelte";

  // DESIGN.md §6.35: title, optional sentence, the dialog's own controls, an inline error, and a
  // footer with Cancel and one action. A native modal <dialog> keeps the page behind it inert.
  // Esc, Cancel and the scrim close it except while busy; focus goes back where it came from.
  // An action that returns a promise makes the dialog busy until it settles and shows its failure.
  // With `frameIcon`, the framed look of the owner's mockups (2026-12-08, "New message"): a dark
  // band with the title on an apricot disc and the pebble close cross, a starry panel holding the
  // sentence and the controls, and a footer with a dark Cancel pill and the action on its disc.
  // "Add a server" draws the same frame with its tabs in the band.
  interface Props {
    title: string;
    subtitle?: string;
    /** Two columns side by side ("Create a server"), stacked when the window is narrower. */
    isWide?: boolean;
    /** For a dialog that runs its action itself; an `onsubmit` promise's failure is shown on its own. */
    errorMessage?: string;
    /** For a dialog that runs its action itself; an `onsubmit` promise makes the dialog busy on its own. */
    isBusy?: boolean;
    cancelLabel?: string;
    /** Empty leaves Cancel alone in the footer. */
    submitLabel?: string;
    isSubmitDanger?: boolean;
    isSubmitEnabled?: boolean;
    /** The submit button's label while the dialog is busy ("Renaming…"). */
    busySubmitLabel?: string;
    /** What could not be done, shown with the reason when an `onsubmit` promise rejects. */
    failureSummary?: string;
    onclose: () => void;
    onsubmit?: () => void | Promise<void>;
    /** Where focus goes when the element that opened the dialog is gone. */
    fallbackFocus?: () => void;
    /** False once the dialog did its job (a server created, a channel opened): focus then goes to
     * `fallbackFocus`, since the opener (the rail's +, a menu item) would only reopen it. A function,
     * read when the dialog closes: a prop changed right before closing is not seen by then. */
    shouldReturnFocusToOpener?: () => boolean;
    /** The framed look, its title on a disc with this icon. */
    frameIcon?: IconName;
    /** In the framed look, the action's icon on its disc. */
    submitIcon?: IconName;
    /** Receives whether the dialog is busy, for fields that turn read-only meanwhile. */
    children?: Snippet<[isBusy: boolean]>;
  }

  let {
    title,
    subtitle = "",
    isWide = false,
    errorMessage = "",
    isBusy = false,
    cancelLabel = strings.common.cancel,
    submitLabel = "",
    isSubmitDanger = false,
    isSubmitEnabled = true,
    busySubmitLabel = "",
    failureSummary = "",
    onclose,
    onsubmit,
    fallbackFocus,
    shouldReturnFocusToOpener = () => true,
    frameIcon,
    submitIcon,
    children,
  }: Props = $props();

  /** A four-point sparkle in a 20 × 20 box, for the framed panel's faint stars. */
  const SPARKLE_PATH = "M10 0C11 6 14 9 20 10C14 11 11 14 10 20C9 14 6 11 0 10C6 9 9 6 10 0Z";

  const id = $props.id();
  let dialog: HTMLDialogElement;
  const submission = $state<DialogSubmission>({ isBusy: false, errorMessage: "" });
  const isDialogBusy = $derived(isBusy || submission.isBusy);
  const shownErrorMessage = $derived(submission.errorMessage || errorMessage);
  $effect(() => {
    if (shownErrorMessage) {
      playInterfaceSound("error");
    }
  });

  function requestClose() {
    if (!isDialogBusy) {
      onclose();
    }
  }

  function submit() {
    const action = onsubmit?.();
    if (action instanceof Promise) {
      void trackDialogSubmission(submission, action, failureSummary);
    }
  }

  /** An element gone, or hidden like a message's action bar outside its row, cannot take focus. */
  function focusIfPossible(element: HTMLElement): boolean {
    element.focus();
    return element.isConnected && document.activeElement === element;
  }

  onMount(() => {
    const opener =
      document.activeElement instanceof HTMLElement && document.activeElement !== document.body
        ? document.activeElement
        : null;
    dialog.showModal();
    playInterfaceSound("open");
    // Each dialog marks the control that takes focus first; destructive ones mark Cancel (§8).
    dialog.querySelector<HTMLElement>("[data-initial-focus]")?.focus();
    return () => {
      playInterfaceSound("close");
      dialog.close();
      const isFocusBackOnOpener = shouldReturnFocusToOpener() && opener !== null && focusIfPossible(opener);
      if (!isFocusBackOnOpener && fallbackFocus) {
        // After the view the dialog changed (a new server, a new channel) has rendered, and after
        // the native dialog put focus back on its opener.
        const focusFallback = fallbackFocus;
        void tick().then(() => requestAnimationFrame(focusFallback));
      }
    };
  });
</script>

{#snippet errorAlert()}
  <!-- Kept in the page, so the error is announced as soon as it appears. -->
  <div role="alert" class="contents">
    {#if shownErrorMessage}
      <p class="flex gap-(--mw-component-dialog-error-gap) type-body text-(--mw-component-dialog-error-text)">
        <Icon name="warning-circle" class="size-(--mw-component-dialog-error-icon-size) shrink-0" />
        <span>{shownErrorMessage}</span>
      </p>
    {/if}
  </div>
{/snippet}

<dialog
  bind:this={dialog}
  aria-labelledby="{id}-title"
  aria-describedby={subtitle ? `${id}-subtitle` : undefined}
  class:dialog-wide={isWide}
  class={frameIcon
    ? "modal-dialog mx-auto mt-[max(var(--mw-component-dialog-margin),8dvh)] mb-auto w-[min(var(--mw-component-dialog-frame-width),calc(100vw_-_2*var(--mw-component-dialog-margin)))] max-w-none overflow-visible bg-transparent p-0 text-(--mw-component-dialog-body-text) backdrop:bg-(--mw-component-dialog-scrim)"
    : "modal-dialog m-auto w-[min(var(--mw-component-dialog-width),calc(100vw_-_2*var(--mw-component-dialog-margin)))] max-w-none overflow-hidden rounded-(--mw-component-dialog-radius) bg-(--mw-component-dialog-background) p-0 text-(--mw-component-dialog-body-text) shadow-high backdrop:bg-(--mw-component-dialog-scrim) dark:[outline:1px_solid_var(--mw-color-border-divider)]"}
  oncancel={(event) => {
    event.preventDefault();
    requestClose();
  }}
  onclick={(event) => {
    // A click on the ::backdrop targets the dialog itself; the card's padding sits inside it.
    if (event.target === dialog) {
      requestClose();
    }
  }}
>
  <form
    method="dialog"
    class={frameIcon
      ? "dialog-frame flex max-h-[calc(100dvh_-_max(var(--mw-component-dialog-margin),8dvh)_-_var(--mw-component-dialog-margin))] flex-col rounded-(--mw-component-dialog-frame-frame-radius) bg-(--mw-component-dialog-frame-frame-background) px-(--mw-component-dialog-frame-frame-padding) pb-(--mw-component-dialog-frame-frame-padding)"
      : "flex max-h-[calc(100dvh_-_2*var(--mw-component-dialog-margin))] flex-col"}
    onsubmit={(event) => {
      event.preventDefault();
      if (!isDialogBusy && isSubmitEnabled && submitLabel) {
        submit();
      }
    }}
  >
    {#if frameIcon}
      <div class="relative flex min-h-(--mw-component-dialog-frame-band-height) shrink-0 items-center ps-(--mw-component-dialog-frame-band-padding-start) pe-[calc(var(--mw-size-hit-web-min)+2*var(--mw-component-dialog-frame-close-inset))]">
        <h2 id="{id}-title" class="flex items-center gap-(--mw-component-dialog-frame-title-gap) type-heading-lg text-(--mw-component-dialog-frame-title-text)">
          <span
            aria-hidden="true"
            class="dialog-frame-disc grid size-(--mw-component-dialog-frame-title-disc-size) shrink-0 place-items-center rounded-full bg-(--mw-component-dialog-frame-title-disc-background) text-(--mw-component-dialog-frame-title-disc-icon)"
          >
            <Icon name={frameIcon} class="size-(--mw-component-dialog-frame-title-disc-icon-size)" />
          </span>
          <span class="min-w-0">{title}</span>
        </h2>
        <IconButton
          icon="x"
          label={strings.common.close}
          isClose
          class="absolute end-(--mw-component-dialog-frame-close-inset) top-1/2 size-(--mw-size-hit-web-min) -translate-y-1/2"
          aria-disabled={isDialogBusy || undefined}
          onclick={requestClose}
        />
      </div>
      <div class="relative flex min-h-0 flex-1 flex-col rounded-(--mw-component-dialog-frame-panel-radius) bg-(--mw-component-dialog-frame-panel-background)">
        <!-- Two faint stars in the panel's lower corners, as on "Add a server". -->
        <svg aria-hidden="true" class="pointer-events-none absolute bottom-[12%] left-[3%] size-(--mw-component-dialog-frame-sparkle-size)" viewBox="0 0 20 20">
          <path d={SPARKLE_PATH} fill="var(--mw-component-dialog-frame-panel-star)" />
        </svg>
        <svg aria-hidden="true" class="pointer-events-none absolute right-[2%] bottom-[28%] size-(--mw-component-dialog-frame-sparkle-small-size)" viewBox="0 0 20 20">
          <path d={SPARKLE_PATH} fill="var(--mw-component-dialog-frame-panel-star)" />
        </svg>
        <div class="relative flex flex-col gap-(--mw-component-dialog-frame-panel-gap) overflow-y-auto rounded-[inherit] px-(--mw-component-dialog-frame-panel-padding-inline) py-(--mw-component-dialog-frame-panel-padding-block)">
          {#if subtitle}
            <p id="{id}-subtitle" class="type-body text-(--mw-component-dialog-frame-lead-text)">{subtitle}</p>
          {/if}
          {@render children?.(isDialogBusy)}
          {@render errorAlert()}
        </div>
      </div>
      <!-- Narrow, Cancel and the action share the whole width, never leaving a gap beside one. -->
      <div class="@container flex flex-wrap items-center justify-end gap-(--mw-component-dialog-frame-footer-gap) px-(--mw-component-dialog-frame-footer-padding-inline) pt-(--mw-component-dialog-frame-footer-padding-top) pb-(--mw-component-dialog-frame-footer-padding-bottom)">
        <Button variant="dark" class="@max-[22rem]:flex-1" isDisabled={isDialogBusy} data-initial-focus={isSubmitDanger ? "" : undefined} onclick={requestClose}>{cancelLabel}</Button>
        {#if submitLabel}
          <!-- After the panel: a control the panel marks for focus comes first and wins. -->
          <Button
            type="submit"
            variant={isSubmitDanger ? "danger" : "primary"}
            icon={submitIcon}
            isIconInDisk
            class="min-w-(--mw-component-dialog-frame-button-min-width)! @max-[22rem]:flex-1"
            isDisabled={!isSubmitEnabled || isDialogBusy}
            aria-busy={isDialogBusy || undefined}
            data-initial-focus={isSubmitDanger ? undefined : ""}
            ><span class="flex-1 text-center">{isDialogBusy && busySubmitLabel ? busySubmitLabel : submitLabel}</span></Button
          >
        {/if}
      </div>
    {:else}
      <div class="flex flex-col gap-(--mw-component-dialog-section-gap) overflow-y-auto p-(--mw-component-dialog-padding)">
        <div class="flex flex-col gap-(--mw-component-dialog-subtitle-gap)">
          <h2 id="{id}-title" class="type-heading-lg text-(--mw-component-dialog-title-text)">{title}</h2>
          {#if subtitle}
            <p id="{id}-subtitle" class="type-body text-(--mw-component-dialog-subtitle-text)">{subtitle}</p>
          {/if}
        </div>

        {@render children?.(isDialogBusy)}
        {@render errorAlert()}
      </div>
      <div
        class="flex flex-wrap justify-end gap-(--mw-component-dialog-button-gap) bg-(--mw-component-dialog-footer-background) px-(--mw-component-dialog-padding) pb-(--mw-component-dialog-padding)"
      >
        <!-- Beside an action, Cancel stays quiet; alone, it is the dialog's button. -->
        <Button
          variant={submitLabel ? "ghost" : "secondary"}
          isDisabled={isDialogBusy}
          data-initial-focus={isSubmitDanger || !submitLabel ? "" : undefined}
          onclick={requestClose}>{cancelLabel}</Button
        >
        {#if submitLabel}
          <Button type="submit" variant={isSubmitDanger ? "danger" : "primary"} isDisabled={!isSubmitEnabled || isDialogBusy}
            >{isDialogBusy && busySubmitLabel ? busySubmitLabel : submitLabel}</Button
          >
        {/if}
      </div>
    {/if}
  </form>
</dialog>

<style>
  /* Dialogs land with the settle curve (ADR-0022 §3); the scrim fades. Reduced motion: at once. */
  .modal-dialog.dialog-wide {
    width: min(var(--mw-component-dialog-width-wide), calc(100vw - 2 * var(--mw-component-dialog-margin)));
  }
  .modal-dialog[open] {
    animation: modal-dialog-in var(--mw-motion-duration-settle) var(--mw-motion-easing-settle) both;
  }
  .dialog-frame {
    box-shadow:
      0 var(--mw-component-dialog-frame-frame-lip-height) 0 0 var(--mw-component-dialog-frame-frame-lip),
      var(--mw-elevation-high);
  }
  .dialog-frame-disc {
    box-shadow: 0 var(--mw-component-dialog-frame-title-disc-lip-height) 0 0 var(--mw-component-dialog-frame-title-disc-lip);
  }
  .modal-dialog[open]::backdrop {
    animation: mw-fade-in var(--mw-motion-duration-base) var(--mw-motion-easing-standard) both;
  }
  @keyframes modal-dialog-in {
    from {
      opacity: 0;
      transform: scale(var(--mw-component-dialog-enter-scale));
    }
  }
</style>

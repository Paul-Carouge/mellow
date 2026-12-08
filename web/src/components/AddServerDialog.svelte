<script lang="ts">
  import { onMount, tick } from "svelte";

  import { strings } from "../i18n";
  import type { PictureCrop } from "../lib/api";
  import { type MellowClient, describeError } from "../lib/client.svelte";
  import {
    MAXIMUM_PROFILE_IMAGE_BYTES,
    MAXIMUM_SERVER_NAME_LENGTH,
    PICTURE_UPLOAD_TYPES,
    type InvitePreview,
    inviteIconUrl,
    profileImageFileProblem,
  } from "../lib/protocol";
  import {
    INVITE_CODE_PARTS,
    INVITE_CODE_PART_LENGTH,
    LEGACY_INVITE_CODE_LENGTH,
    editedInviteCode,
    inviteCodeCaret,
    inviteCodeParts,
    inviteCodeSymbols,
    isCompleteInviteCode,
    notchCentre,
  } from "./add-server";
  import AddServerPreview from "./AddServerPreview.svelte";
  import { humanFileSize, serverInitials } from "./format";
  import { spokenInviteCode } from "./invites";
  import { isPictureAnimationWanted } from "../lib/motion.svelte";
  import { SvelteSet } from "svelte/reactivity";
  import Icon, { type IconName } from "./Icon.svelte";
  import IconButton from "./IconButton.svelte";
  import { playInterfaceSound } from "./interface-sounds.svelte";
  import { SQUARE_ASPECT, largestCentredCrop, placementInPercent, stillPictureOf } from "./picture-crop";
  import PictureCropDialog from "./PictureCropDialog.svelte";
  import { SERVER_TEMPLATE_IDS, type ServerTemplateId, serverTemplates, templateChannelNames } from "./server-templates";

  // "Add a server" (DESIGN.md §5.2, owner's validated mockup of 2026-12-08): one frame whose dark
  // band holds the Create and Join tabs and the close cross; the starry panel raises a notch with
  // its star under the open tab, springing across when the tab changes. Create gives a new server a
  // picture (the crop dialog of §6.54), a name and a starter template beside a live preview of its
  // channel list; Join reads an invite code in three pills and shows the server it opens before
  // joining. A native modal <dialog> keeps the page behind it inert; Esc and the scrim close it
  // except while busy, and focus goes back where it came from (ModalDialog.svelte's contract).
  interface Props {
    client: MellowClient;
    onclose: () => void;
    fallbackFocus: () => void;
  }

  let { client, onclose, fallbackFocus }: Props = $props();

  type Tab = "create" | "join";

  /** The notch: fillets at its feet whose tangents meet the dome's, so no corner shows. */
  const NOTCH_PATH = "M0 18Q11.1 18 14 12A20 20 0 0 1 50 12Q52.9 18 64 18Z";
  /** A five-point star in a 20 × 20 box, rounded at its points by the stroke-less curve. */
  const STAR_PATH = "M10 1.5l2.6 5.3 5.9.9-4.3 4.1 1 5.8-5.2-2.8-5.2 2.8 1-5.8-4.3-4.1 5.9-.9z";
  /** A four-point sparkle in a 20 × 20 box. */
  const SPARKLE_PATH = "M10 0C11 6 14 9 20 10C14 11 11 14 10 20C9 14 6 11 0 10C6 9 9 6 10 0Z";
  /** Long enough to type a code's last symbol and short enough to feel immediate. */
  const PREVIEW_DELAY_MILLISECONDS = 250;
  const TEMPLATE_GEMS: Record<ServerTemplateId, { icon: IconName; colour: string; ink: string }> = {
    friends: {
      icon: "users",
      colour: "var(--mw-component-add-server-gem-friends)",
      ink: "var(--mw-component-add-server-gem-icon)",
    },
    community: {
      icon: "megaphone",
      colour: "var(--mw-component-add-server-gem-community)",
      ink: "var(--mw-component-add-server-gem-icon)",
    },
    studyGroup: {
      icon: "book-open",
      colour: "var(--mw-component-add-server-gem-study-group)",
      ink: "var(--mw-component-add-server-gem-icon)",
    },
    gaming: {
      icon: "game-controller",
      colour: "var(--mw-component-add-server-gem-gaming)",
      ink: "var(--mw-component-add-server-gem-icon)",
    },
    blank: {
      icon: "square",
      colour: "var(--mw-component-add-server-gem-blank)",
      ink: "var(--mw-component-add-server-gem-blank-icon)",
    },
  };

  const id = $props.id();
  const TOO_LARGE_REASON = strings.profile.tooLarge(humanFileSize(MAXIMUM_PROFILE_IMAGE_BYTES));
  const templates = serverTemplates();
  const codePlaceholders = strings.addServer.inviteCodePlaceholder.split("-");
  const words = strings.addServer;

  let dialog: HTMLDialogElement;
  let chosenTab = $state<Tab>("create");
  // Join only when the instance keeps server creation to its administrators, even if that
  // changed while the dialog was open (a restart and a new `Ready`).
  const tab = $derived<Tab>(client.mayCreateGuilds ? chosenTab : "join");
  let serverName = $state("");
  let inviteSymbols = $state("");
  let templateId = $state<ServerTemplateId>(SERVER_TEMPLATE_IDS[0] ?? "blank");
  let isBusy = $state(false);
  // Plain: read by the dialog when it closes, after this component stopped updating.
  let hasSucceeded = false;
  // An error belongs to the tab it was raised on: switching tabs hides it.
  let error = $state<{ tab: Tab; text: string } | null>(null);
  /** The server exists but its icon was refused: only Close is left. */
  let isCreatedWithoutIcon = $state(false);
  let fileInput = $state<HTMLInputElement | null>(null);
  let pickerButton = $state<HTMLButtonElement | null>(null);
  const tabButtons: Partial<Record<Tab, HTMLButtonElement>> = $state({});
  const codeFields: HTMLInputElement[] = $state([]);
  let panel = $state<HTMLElement | null>(null);
  let band = $state<HTMLElement | null>(null);
  let nameField = $state<HTMLInputElement | null>(null);
  /** The picture being cropped, before it becomes the icon. */
  let fileToCrop = $state<File | null>(null);
  let icon = $state.raw<{
    file: File;
    crop: PictureCrop | null;
    preview: { url: string; placement: { left: number; top: number; width: number } };
  } | null>(null);
  /** The server the typed code opens, or why it opens none, for the code it was asked for. */
  let invitePreview = $state.raw<{ symbols: string; preview: InvitePreview } | null>(null);
  let invitePreviewError = $state<{ symbols: string; text: string } | null>(null);
  /** Where the notch's centre sits, from the panel's leading edge. */
  let notchLeft = $state<number | null>(null);

  const template = $derived(templates.find((candidate) => candidate.id === templateId) ?? templates[0]);
  const codeParts = $derived(inviteCodeParts(inviteSymbols));
  /** Icons that failed to load fall back to the server's initials. */
  const failedTicketIconIds = new SvelteSet<string>();
  const shownPreview = $derived(invitePreview?.symbols === inviteSymbols ? invitePreview.preview : null);
  const shownPreviewError = $derived(invitePreviewError?.symbols === inviteSymbols ? invitePreviewError.text : "");
  const shownError = $derived(error?.tab === tab ? error.text : "");
  const canSubmit = $derived(
    !isBusy &&
      !isCreatedWithoutIcon &&
      (tab === "join"
        ? isCompleteInviteCode(inviteSymbols) || inviteSymbols.length === LEGACY_INVITE_CODE_LENGTH
        : serverName.trim() !== ""),
  );
  const isDialogBusy = $derived(isBusy);
  const submitLabel = $derived(
    tab === "join"
      ? isBusy
        ? words.joining
        : shownPreview?.is_member
          ? words.openServer
          : words.join
      : isBusy
        ? words.creating
        : words.createServer,
  );

  $effect(() => {
    if (shownError || shownPreviewError) {
      playInterfaceSound("error");
    }
  });

  // The preview's object URL goes with the icon it shows.
  $effect(() => {
    const shown = icon;
    return () => {
      if (shown) {
        URL.revokeObjectURL(shown.preview.url);
      }
    };
  });

  // Once a code is whole (or as long as an older code), the server it opens shows under it. A
  // generation guards against an answer for a code typed over meanwhile.
  let previewGeneration = 0;
  $effect(() => {
    const symbols = inviteSymbols;
    const isComplete = isCompleteInviteCode(symbols);
    if (!isComplete && symbols.length !== LEGACY_INVITE_CODE_LENGTH) {
      return;
    }
    const generation = ++previewGeneration;
    const timer = setTimeout(() => {
      client.previewInvite(symbols).then(
        (preview) => {
          if (generation === previewGeneration) {
            invitePreview = { symbols, preview };
            playInterfaceSound("switchOn");
          }
        },
        (failure: unknown) => {
          // An older code's length is also a new code half typed: only a whole one is called wrong.
          if (generation === previewGeneration && isComplete) {
            invitePreviewError = { symbols, text: describeError(failure, words.previewFailed) };
          }
        },
      );
    }, PREVIEW_DELAY_MILLISECONDS);
    return () => clearTimeout(timer);
  });

  // The notch sits under the middle of the open tab, disc and word together. Measured in layout
  // offsets, which the dialog's entrance scale does not distort (client rectangles do), again
  // whenever the tab or the panel resizes: a font arriving, another language, a narrower window.
  $effect(() => {
    const button = tabButtons[tab];
    const bandElement = band;
    const panelElement = panel;
    if (!button || !bandElement || !panelElement) {
      return;
    }
    const place = () => {
      notchLeft = notchCentre(
        { left: bandElement.offsetLeft + button.offsetLeft, width: button.offsetWidth },
        panelElement.offsetLeft,
      );
    };
    place();
    const observer = new ResizeObserver(place);
    observer.observe(panelElement);
    observer.observe(button);
    return () => observer.disconnect();
  });

  function requestClose() {
    if (!isDialogBusy) {
      onclose();
    }
  }

  /** An element gone, or hidden, cannot take focus. */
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
    (tab === "join" ? codeFields[0] : nameField)?.focus();
    return () => {
      playInterfaceSound("close");
      dialog.close();
      const isFocusBackOnOpener = !hasSucceeded && opener !== null && focusIfPossible(opener);
      if (!isFocusBackOnOpener) {
        // After the view the dialog changed (a new server) has rendered, and after the native
        // dialog put focus back on its opener.
        void tick().then(() => requestAnimationFrame(fallbackFocus));
      }
    };
  });

  async function chooseTab(next: Tab, shouldFocusTab: boolean) {
    if (isBusy || next === tab || (next === "create" && !client.mayCreateGuilds)) {
      return;
    }
    chosenTab = next;
    playInterfaceSound("navigate");
    await tick();
    if (shouldFocusTab) {
      tabButtons[next]?.focus();
    }
  }

  function onTabKeyDown(event: KeyboardEvent) {
    const order: Tab[] = client.mayCreateGuilds ? ["create", "join"] : ["join"];
    const index = order.indexOf(tab);
    const nextIndex =
      event.key === "ArrowRight" || event.key === "ArrowDown"
        ? (index + 1) % order.length
        : event.key === "ArrowLeft" || event.key === "ArrowUp"
          ? (index - 1 + order.length) % order.length
          : event.key === "Home"
            ? 0
            : event.key === "End"
              ? order.length - 1
              : null;
    if (nextIndex === null) {
      return;
    }
    event.preventDefault();
    const next = order[nextIndex];
    if (next) {
      void chooseTab(next, true);
    }
  }

  function chooseFile(input: HTMLInputElement) {
    const file = input.files?.[0];
    // Cleared, so choosing the same file again (after an error) still fires `change`.
    input.value = "";
    if (!file) {
      return;
    }
    const problem = profileImageFileProblem(file);
    if (problem !== null) {
      const reason = problem === "too-large" ? TOO_LARGE_REASON : strings.profile.notAPicture;
      error = { tab: "create", text: strings.errors.withReason(strings.iconEditor.changeFailed, reason) };
      return;
    }
    error = null;
    fileToCrop = file;
  }

  async function keepCroppedIcon(file: File, crop: PictureCrop | null) {
    fileToCrop = null;
    try {
      const still = await stillPictureOf(file);
      const kept = crop ?? largestCentredCrop(still.picture, SQUARE_ASPECT);
      icon = { file, crop, preview: { url: still.url, placement: placementInPercent(kept, still.picture, SQUARE_ASPECT) } };
    } catch {
      error = { tab: "create", text: strings.errors.withReason(strings.iconEditor.changeFailed, strings.profile.unreadable) };
    }
  }

  /** Puts the code's symbols back in the pills and the caret `offset` symbols in. */
  async function placeCodeCaret(offset: number) {
    await tick();
    const parts = inviteCodeParts(inviteSymbols);
    codeFields.forEach((field, index) => {
      if (field.value !== parts[index]) {
        field.value = parts[index] ?? "";
      }
    });
    const { part, position } = inviteCodeCaret(offset, inviteSymbols.length);
    const field = codeFields[part];
    field?.focus();
    field?.setSelectionRange(position, position);
  }

  function onCodeInput(part: number, field: HTMLInputElement) {
    const edited = editedInviteCode(inviteSymbols, part, field.value, field.selectionStart ?? field.value.length);
    inviteSymbols = edited.symbols;
    void placeCodeCaret(edited.caret);
  }

  function onCodePaste(event: ClipboardEvent) {
    const pasted = inviteCodeSymbols(event.clipboardData?.getData("text") ?? "");
    // A whole code (or a link to one) replaces what was there; a few symbols go in at the caret.
    if (pasted.length >= LEGACY_INVITE_CODE_LENGTH) {
      event.preventDefault();
      inviteSymbols = pasted;
      void placeCodeCaret(pasted.length);
    }
  }

  function onCodeKeyDown(part: number, event: KeyboardEvent) {
    const field = event.currentTarget as HTMLInputElement;
    const start = field.selectionStart ?? 0;
    const end = field.selectionEnd ?? 0;
    const partStart = part * INVITE_CODE_PART_LENGTH;
    const isCollapsed = start === end;
    if (event.key === "Backspace" && isCollapsed && start === 0 && part > 0) {
      // Over the dash: the previous pill's last symbol goes.
      event.preventDefault();
      inviteSymbols = inviteSymbols.slice(0, partStart - 1) + inviteSymbols.slice(partStart);
      void placeCodeCaret(partStart - 1);
    } else if (event.key === "Delete" && isCollapsed && start === field.value.length && part < INVITE_CODE_PARTS - 1) {
      event.preventDefault();
      const offset = partStart + start;
      inviteSymbols = inviteSymbols.slice(0, offset) + inviteSymbols.slice(offset + 1);
      void placeCodeCaret(offset);
    } else if (event.key === "ArrowLeft" && isCollapsed && start === 0 && part > 0) {
      event.preventDefault();
      const previous = codeFields[part - 1];
      previous?.focus();
      previous?.setSelectionRange(previous.value.length, previous.value.length);
    } else if (event.key === "ArrowRight" && isCollapsed && start === field.value.length && part < INVITE_CODE_PARTS - 1) {
      const next = codeFields[part + 1];
      if (next && next.value !== "") {
        event.preventDefault();
        next.focus();
        next.setSelectionRange(0, 0);
      }
    }
  }

  async function submit() {
    if (!canSubmit) {
      return;
    }
    const submittedTab = tab;
    const name = serverName.trim();
    const chosenIcon = icon;
    isBusy = true;
    error = null;
    try {
      if (submittedTab === "join") {
        await client.joinServer(inviteSymbols);
      } else {
        const guild = await client.createServer(name, template?.categories);
        if (chosenIcon) {
          try {
            await client.setServerIcon(guild.id, chosenIcon.file, chosenIcon.crop);
          } catch (iconError) {
            hasSucceeded = true;
            isCreatedWithoutIcon = true;
            error = { tab: "create", text: `${describeError(iconError, words.iconFailed(name))} ${words.iconLater}` };
            return;
          }
        }
      }
      hasSucceeded = true;
      onclose();
    } catch (failure) {
      error = { tab: submittedTab, text: describeError(failure, submittedTab === "join" ? words.joinFailed : words.createFailed) };
    } finally {
      isBusy = false;
    }
  }
</script>

{#snippet tabButton(which: Tab, label: string, iconName: IconName)}
  {@const isSelected = tab === which}
  <button
    bind:this={tabButtons[which]}
    type="button"
    role="tab"
    id="{id}-tab-{which}"
    aria-selected={isSelected}
    aria-controls="{id}-panel"
    tabindex={isSelected ? 0 : -1}
    class={[
      "add-server-tab flex min-h-(--mw-size-hit-web-min) items-center gap-(--mw-component-add-server-tab-gap) rounded-full px-2xs type-heading-lg",
      isSelected
        ? "text-(--mw-component-add-server-tab-text-selected)"
        : "text-(--mw-component-add-server-tab-text) hover:text-(--mw-component-add-server-tab-text-hover)",
    ]}
    onclick={() => {
      playInterfaceSound("press");
      void chooseTab(which, false);
    }}
    onkeydown={onTabKeyDown}
  >
    <span
      class={[
        "grid size-(--mw-component-add-server-tab-disc-size) shrink-0 place-items-center rounded-full",
        isSelected
          ? "add-server-tab-disc-on bg-(--mw-component-add-server-tab-disc-background-selected) text-(--mw-component-add-server-tab-disc-icon-selected)"
          : "bg-(--mw-component-add-server-tab-disc-background) text-(--mw-component-add-server-tab-disc-icon)",
      ]}
    >
      <Icon name={iconName} class="size-(--mw-component-add-server-tab-disc-icon-size)" />
    </span>
    {label}
  </button>
{/snippet}

<dialog
  bind:this={dialog}
  aria-labelledby="{id}-heading"
  aria-describedby="{id}-lead"
  class="add-server-dialog mx-auto mt-[max(var(--mw-component-dialog-margin),8dvh)] mb-auto w-[min(var(--mw-component-add-server-width),calc(100vw_-_2*var(--mw-component-dialog-margin)))] max-w-none overflow-visible bg-transparent p-0 text-(--mw-component-dialog-body-text) backdrop:bg-(--mw-component-dialog-scrim)"
  oncancel={(event) => {
    event.preventDefault();
    requestClose();
  }}
  onclick={(event) => {
    // A click on the ::backdrop targets the dialog itself.
    if (event.target === dialog) {
      requestClose();
    }
  }}
>
  <form
    method="dialog"
    class="add-server-frame relative flex max-h-[calc(100dvh_-_max(var(--mw-component-dialog-margin),8dvh)_-_var(--mw-component-dialog-margin))] flex-col rounded-(--mw-component-add-server-frame-radius) bg-(--mw-component-add-server-frame-background) px-(--mw-component-add-server-frame-padding) pb-(--mw-component-add-server-frame-padding)"
    onsubmit={(event) => {
      event.preventDefault();
      void submit();
    }}
  >
    <div bind:this={band} class="relative flex min-h-(--mw-component-add-server-band-height) shrink-0 items-center justify-center gap-(--mw-component-add-server-band-gap) ps-xs pe-[calc(var(--mw-size-hit-web-min)+var(--mw-component-add-server-close-inset))] sm:ps-[calc(var(--mw-size-hit-web-min)+var(--mw-component-add-server-close-inset))]">
      <div role="tablist" aria-label={strings.rail.addServer} class="flex flex-wrap items-center justify-center gap-x-(--mw-component-add-server-band-gap)">
        {#if client.mayCreateGuilds}
          {@render tabButton("create", words.create, "plus")}
          <span
            aria-hidden="true"
            class="h-(--mw-component-add-server-separator-height) w-(--mw-component-add-server-separator-width) rounded-full bg-(--mw-component-add-server-rule)"
          ></span>
        {/if}
        {@render tabButton("join", words.join, "sign-in")}
      </div>
      <IconButton
        icon="x"
        label={strings.common.close}
        isClose
        class="absolute end-(--mw-component-add-server-close-inset) top-1/2 size-(--mw-size-hit-web-min) -translate-y-1/2"
        aria-disabled={isBusy || undefined}
        onclick={requestClose}
      />
    </div>

    <div
      bind:this={panel}
      id="{id}-panel"
      role="tabpanel"
      aria-labelledby="{id}-tab-{tab}"
      class="add-server-panel relative flex min-h-0 flex-1 flex-col rounded-(--mw-component-add-server-panel-radius) bg-(--mw-component-add-server-panel-background)"
    >
      {#if notchLeft !== null}
        <svg
          aria-hidden="true"
          class="add-server-notch pointer-events-none absolute top-[calc(1px-var(--mw-component-add-server-notch-height))] left-0 h-(--mw-component-add-server-notch-height) w-(--mw-component-add-server-notch-width)"
          style:translate="calc({notchLeft}px - 50%) 0"
          viewBox="0 0 64 18"
        >
          <!-- A dome on two fillets tangent to the panel's edge: one piece with the panel. -->
          <path d={NOTCH_PATH} fill="var(--mw-component-add-server-panel-background)" />
          <path d={STAR_PATH} transform="translate(26.5 3) scale(0.55)" fill="var(--mw-component-add-server-notch-star)" />
        </svg>
      {/if}
      <!-- Two faint stars in the panel's lower corners, well away from the band and its notch. -->
      <svg
        aria-hidden="true"
        class="pointer-events-none absolute bottom-[12%] left-[3%] size-(--mw-component-add-server-sparkle-size)"
        viewBox="0 0 20 20"
      >
        <path d={SPARKLE_PATH} fill="var(--mw-component-add-server-panel-star)" />
      </svg>
      <svg
        aria-hidden="true"
        class="pointer-events-none absolute right-[2%] bottom-[28%] size-(--mw-component-add-server-sparkle-small-size)"
        viewBox="0 0 20 20"
      >
        <path d={SPARKLE_PATH} fill="var(--mw-component-add-server-panel-star)" />
      </svg>
      <div class="relative flex flex-wrap gap-(--mw-component-add-server-panel-gap) overflow-y-auto rounded-[inherit] p-(--mw-component-add-server-panel-padding)">
        <div class="flex min-w-0 flex-[999_1_calc(var(--mw-component-add-server-preview-width)*1.6)] flex-col">
          <h2
            id="{id}-heading"
            class="add-server-rule mb-xs pb-(--mw-component-add-server-title-rule-gap) type-heading-xl text-(--mw-component-dialog-title-text)"
          >
            {tab === "join" ? words.joinHeading : words.createHeading}
          </h2>
          <p id="{id}-lead" class="mb-(--mw-component-add-server-section-gap) type-body text-text-muted">
            {tab === "join" ? words.joinSubtitle : words.createSubtitle}
          </p>

          {#if tab === "create"}
            <fieldset class="flex flex-col" disabled={isBusy || isCreatedWithoutIcon}>
              <div class="flex items-end gap-sm">
                <input
                  bind:this={fileInput}
                  type="file"
                  accept={PICTURE_UPLOAD_TYPES.join(",")}
                  tabindex="-1"
                  aria-hidden="true"
                  class="sr-only"
                  onchange={(event) => chooseFile(event.currentTarget)}
                />
                <div class="relative shrink-0">
                  <button
                    bind:this={pickerButton}
                    type="button"
                    aria-label={strings.iconEditor.upload}
                    title={strings.iconEditor.upload}
                    class="add-server-picker mw-pebble-shape relative grid size-(--mw-component-add-server-picker-size) place-items-center overflow-hidden bg-(--mw-component-add-server-picker-background) text-(--mw-component-add-server-picker-icon)"
                    class:has-icon={icon !== null}
                    onclick={() => {
                      playInterfaceSound("press");
                      fileInput?.click();
                    }}
                  >
                    {#if icon}
                      <img
                        src={icon.preview.url}
                        alt=""
                        class="absolute max-w-none"
                        style:left="{icon.preview.placement.left}%"
                        style:top="{icon.preview.placement.top}%"
                        style:width="{icon.preview.placement.width}%"
                      />
                    {:else}
                      <Icon name="camera" class="mw-button-icon size-(--mw-component-add-server-picker-icon-size)" />
                    {/if}
                  </button>
                  {#if icon}
                    <button
                      type="button"
                      aria-label={strings.iconEditor.remove}
                      title={strings.iconEditor.remove}
                      class="add-server-plus absolute grid size-(--mw-component-add-server-picker-plus-size) place-items-center rounded-full bg-(--mw-component-add-server-cancel-background) text-(--mw-component-add-server-cancel-text)"
                      onclick={() => {
                        playInterfaceSound("press");
                        icon = null;
                        pickerButton?.focus();
                      }}
                    >
                      <Icon name="x" class="size-(--mw-component-add-server-picker-plus-icon-size)" />
                    </button>
                  {:else}
                    <span
                      aria-hidden="true"
                      class="add-server-plus pointer-events-none absolute grid size-(--mw-component-add-server-picker-plus-size) place-items-center rounded-full bg-(--mw-color-accent-fill) text-(--mw-color-text-on-accent)"
                    >
                      <Icon name="plus" class="size-(--mw-component-add-server-picker-plus-icon-size)" />
                    </span>
                  {/if}
                </div>
                <div class="flex min-w-0 flex-1 flex-col gap-3xs">
                  <div class="mx-(--mw-component-add-server-label-inset) flex flex-wrap items-baseline justify-between gap-x-xs">
                    <label for="{id}-name" class="type-button text-(--mw-component-add-server-label-text)">{words.serverName}</label>
                    <span aria-hidden="true" class="type-body-sm text-(--mw-component-add-server-counter-text)"
                      >{words.nameLength(serverName.length, MAXIMUM_SERVER_NAME_LENGTH)}</span
                    >
                  </div>
                  <input
                    bind:this={nameField}
                    bind:value={serverName}
                    id="{id}-name"
                    maxlength={MAXIMUM_SERVER_NAME_LENGTH}
                    autocomplete="off"
                    placeholder={words.previewPlaceholder}
                    readonly={isBusy}
                    class="add-server-field h-(--mw-component-add-server-field-height) w-full min-w-0 rounded-full bg-(--mw-component-add-server-field-background) px-(--mw-component-add-server-field-padding-inline) type-body-lg text-(--mw-component-add-server-field-text) placeholder:text-text-muted"
                  />
                </div>
              </div>

              <fieldset class="mt-(--mw-component-add-server-section-gap)">
                <legend class="mb-xs ms-(--mw-component-add-server-label-inset) type-button text-(--mw-component-add-server-label-text)">
                  {words.startWith}
                </legend>
                <div class="grid grid-cols-[repeat(auto-fit,minmax(min(100%,calc(var(--mw-component-add-server-preview-width)*0.8)),1fr))] gap-(--mw-component-add-server-template-gap)">
                  {#each templates as candidate, index (candidate.id)}
                    {@const gem = TEMPLATE_GEMS[candidate.id]}
                    {@const isChosen = templateId === candidate.id}
                    <!-- The last of an odd count takes the whole row, so no row has a hole. -->
                    <label
                      class={[
                        "add-server-template relative flex min-h-(--mw-component-add-server-template-min-height) cursor-pointer items-center gap-xs rounded-full py-xs ps-(--mw-component-add-server-template-padding-start) pe-(--mw-component-add-server-template-padding-end)",
                        isChosen
                          ? "is-chosen bg-(--mw-component-add-server-template-background-selected)"
                          : "bg-(--mw-component-add-server-template-background) hover:bg-(--mw-component-add-server-template-background-hover)",
                        index === templates.length - 1 && templates.length % 2 === 1 && "col-span-full",
                      ]}
                    >
                      <input
                        type="radio"
                        name="{id}-template"
                        value={candidate.id}
                        bind:group={templateId}
                        class="sr-only"
                        onchange={() => playInterfaceSound("press")}
                      />
                      <span
                        aria-hidden="true"
                        class="add-server-gem grid size-(--mw-component-add-server-gem-size) shrink-0 place-items-center rounded-full"
                        style:background-color={gem.colour}
                        style:color={gem.ink}
                      >
                        <Icon name={gem.icon} class="size-(--mw-component-add-server-gem-icon-size)" />
                      </span>
                      <span class="flex min-w-0 flex-col">
                        <span
                          class={[
                            "type-heading-md [overflow-wrap:anywhere]",
                            isChosen ? "text-(--mw-component-add-server-template-name-selected)" : "text-(--mw-component-add-server-template-name)",
                          ]}>{candidate.name}</span
                        >
                        <span
                          class={[
                            "type-body-sm [overflow-wrap:anywhere]",
                            isChosen
                              ? "text-(--mw-component-add-server-template-description-selected)"
                              : "text-(--mw-component-add-server-template-description)",
                          ]}>{templateChannelNames(candidate)}</span
                        >
                      </span>
                    </label>
                  {/each}
                </div>
              </fieldset>
            </fieldset>
          {:else}
            <div class="flex items-center justify-center gap-(--mw-component-add-server-code-gap) max-sm:gap-xs" role="group" aria-label={words.inviteCode}>
              {#each codeParts as part, index (index)}
                {#if index > 0}
                  <span
                    aria-hidden="true"
                    class="h-(--mw-component-add-server-code-dash-height) w-(--mw-component-add-server-code-dash-width) rounded-full bg-(--mw-component-add-server-rule)"
                  ></span>
                {/if}
                <input
                  bind:this={codeFields[index]}
                  value={part}
                  aria-label={words.codePart(index + 1, INVITE_CODE_PARTS)}
                  placeholder={codePlaceholders[index] ?? ""}
                  autocomplete="off"
                  autocapitalize="off"
                  spellcheck="false"
                  inputmode="text"
                  readonly={isBusy}
                  class="add-server-field add-server-code h-(--mw-component-add-server-code-height) w-(--mw-component-add-server-code-min-width) min-w-0 flex-[0_1_var(--mw-component-add-server-code-min-width)] rounded-full bg-(--mw-component-add-server-field-background) text-center type-invite-code text-(--mw-component-add-server-field-text) uppercase max-sm:type-heading-lg placeholder:text-text-disabled"
                  oninput={(event) => onCodeInput(index, event.currentTarget)}
                  onpaste={onCodePaste}
                  onkeydown={(event) => onCodeKeyDown(index, event)}
                />
              {/each}
            </div>
            {#if shownPreview}
              {@const isOnline = shownPreview.online_count > 0}
              {@const ticketNumber = codeParts.filter((part) => part !== "").join("-")}
              <!-- An admission ticket (owner's mockup C1): the apricot stub holding the server's
                   icon, a perforation with two notches cut through the card, the code as its number. -->
              <div class="add-server-ticket mt-lg">
                <div class="add-server-ticket-card flex min-h-(--mw-component-add-server-ticket-stub-width) bg-(--mw-component-add-server-card-background)">
                <span class="grid w-(--mw-component-add-server-ticket-stub-width) shrink-0 place-items-center bg-(--mw-component-add-server-ticket-stub-background)">
                  {#if shownPreview.icon && !failedTicketIconIds.has(shownPreview.icon.id)}
                    {@const icon = shownPreview.icon}
                    <img
                      src={inviteIconUrl(ticketNumber, icon, isPictureAnimationWanted(true))}
                      alt=""
                      draggable="false"
                      class="add-server-ticket-icon object-cover"
                      onerror={() => failedTicketIconIds.add(icon.id)}
                    />
                  {:else}
                    <span
                      aria-hidden="true"
                      class="add-server-ticket-icon grid place-items-center bg-(--mw-component-add-server-card-icon) type-heading-lg text-(--mw-component-add-server-card-icon-text)"
                      >{serverInitials(shownPreview.guild_name)}</span
                    >
                  {/if}
                </span>
                <span aria-hidden="true" class="add-server-ticket-perforation"></span>
                <div class="flex min-w-0 flex-1 flex-col gap-3xs p-(--mw-component-add-server-ticket-padding)">
                  <p class="type-category text-(--mw-component-add-server-ticket-kicker-text) uppercase">{words.ticketKicker}</p>
                  <p class="type-heading-md [overflow-wrap:anywhere] text-text-heading">{shownPreview.guild_name}</p>
                  <p class="flex flex-wrap items-center gap-x-sm type-body text-text-muted">
                    <span class="flex items-center gap-2xs">
                      <span
                        aria-hidden="true"
                        class={["size-(--mw-component-status-size-small) rounded-full", isOnline ? "bg-(--mw-color-status-online)" : "bg-(--mw-color-status-offline)"]}
                      ></span>
                      {words.onlineCount(shownPreview.online_count)}
                    </span>
                    <span>{words.memberCount(shownPreview.member_count)}</span>
                  </p>
                  {#if shownPreview.is_member}
                    <p class="type-body-sm text-text-secondary">{words.alreadyMember}</p>
                  {/if}
                  <!-- Spelled one symbol at a time for screen readers, as the Invite people dialog does. -->
                  <p class="sr-only">{words.ticketNumberSpoken(spokenInviteCode(ticketNumber))}</p>
                  <p aria-hidden="true" class="mt-3xs type-body-sm text-(--mw-component-add-server-ticket-serial-text)">
                    {words.ticketNumber(ticketNumber)}
                  </p>
                </div>
                </div>
              </div>
            {/if}
          {/if}

          <!-- Kept in the page, so a message is announced as soon as it appears. -->
          <div role="alert" class="contents">
            {#if shownError || (tab === "join" && shownPreviewError)}
              <p class="mt-md flex gap-(--mw-component-dialog-error-gap) type-body text-(--mw-component-dialog-error-text)">
                <Icon name="warning-circle" class="size-(--mw-component-dialog-error-icon-size) shrink-0" />
                <span>{shownError || shownPreviewError}</span>
              </p>
            {/if}
          </div>
        </div>

        {#if tab === "create"}
          <div class="min-w-0 flex-[1_1_var(--mw-component-add-server-preview-width)] self-start">
            <AddServerPreview name={serverName} icon={icon?.preview ?? null} categories={template?.categories ?? []} />
          </div>
        {/if}
      </div>
    </div>

    <div class="flex flex-wrap items-center justify-end gap-xs ps-sm pe-2xs pt-(--mw-component-add-server-footer-padding-block) pb-2xs">
      <p class="flex min-w-0 flex-[999_1_12rem] items-center gap-xs type-body text-text-muted">
        {#if !client.mayCreateGuilds}
          <Icon name="info" class="size-(--mw-component-button-icon-size-small) shrink-0" />
          <span>{words.creationReservedToAdministrators}</span>
        {:else if tab === "create" && !isCreatedWithoutIcon}
          <Icon name="info" class="size-(--mw-component-button-icon-size-small) shrink-0" />
          <span>{words.ownerNote}</span>
        {/if}
      </p>
      <!-- Together: once they wrap under the note, they share the whole row. -->
      <div class="flex flex-[1_1_auto] gap-xs">
      <button
        type="button"
        aria-disabled={isBusy || undefined}
        class="add-server-cancel mw-button flex flex-1 justify-center h-(--mw-component-add-server-button-height) shrink-0 items-center rounded-full bg-(--mw-component-add-server-cancel-background) px-lg type-heading-md text-(--mw-component-add-server-cancel-text) hover:bg-(--mw-component-add-server-cancel-background-hover)"
        data-lip=""
        onclick={() => {
          if (!isBusy) {
            playInterfaceSound("press");
            requestClose();
          }
        }}>{isCreatedWithoutIcon ? strings.common.close : strings.common.cancel}</button
      >
      {#if !isCreatedWithoutIcon}
        <button
          type="submit"
          aria-disabled={!canSubmit || undefined}
          aria-busy={isBusy || undefined}
          data-lip={canSubmit || undefined}
          class={[
            "mw-button flex h-(--mw-component-add-server-button-height) min-w-(--mw-component-add-server-button-min-width) flex-[1.4_1_auto] items-center gap-xs rounded-full ps-2xs pe-lg type-heading-md",
            canSubmit
              ? "add-server-primary bg-(--mw-component-button-primary-background) text-(--mw-component-button-primary-text) hover:bg-(--mw-component-button-primary-background-hover)"
              : "cursor-not-allowed bg-(--mw-component-button-disabled-background) text-(--mw-component-button-disabled-text)",
          ]}
          onclick={(event) => {
            if (!canSubmit) {
              event.preventDefault();
              return;
            }
            playInterfaceSound("press");
          }}
        >
          <span
            aria-hidden="true"
            class="grid size-(--mw-component-add-server-button-disc-size) shrink-0 place-items-center rounded-full bg-(--mw-component-add-server-button-disc)"
          >
            <Icon name={tab === "join" ? "sign-in" : "plus"} class="mw-button-icon size-(--mw-component-button-icon-size)" />
          </span>
          <span class="flex-1 text-center">{submitLabel}</span>
        </button>
      {/if}
      </div>
    </div>
  </form>
</dialog>

{#if fileToCrop}
  {@const file = fileToCrop}
  <PictureCropDialog
    {file}
    kind="server"
    name={serverName.trim() || words.previewPlaceholder}
    isBusy={false}
    errorMessage=""
    onclose={() => (fileToCrop = null)}
    onsave={(crop) => void keepCroppedIcon(file, crop)}
  />
{/if}

<style>
  .add-server-dialog[open] {
    animation: add-server-in var(--mw-motion-duration-settle) var(--mw-motion-easing-settle) both;
  }
  .add-server-dialog[open]::backdrop {
    animation: mw-fade-in var(--mw-motion-duration-base) var(--mw-motion-easing-standard) both;
  }
  @keyframes add-server-in {
    from {
      opacity: 0;
      transform: scale(var(--mw-component-dialog-enter-scale));
    }
  }
  .add-server-frame {
    box-shadow:
      0 var(--mw-component-add-server-frame-lip-height) 0 0 var(--mw-component-add-server-frame-lip),
      var(--mw-elevation-high);
  }
  .add-server-tab-disc-on {
    box-shadow: 0 var(--mw-component-add-server-tab-disc-lip-height) 0 0 var(--mw-component-add-server-tab-disc-lip);
  }
  /* The notch springs from tab to tab (`motion.duration.spring` is 0 ms with reduced motion). */
  .add-server-notch {
    transition: translate calc(2 * var(--mw-motion-duration-spring)) var(--mw-settle-spring);
  }
  .add-server-rule {
    border-bottom: var(--mw-component-add-server-rule-width) dotted var(--mw-component-add-server-rule);
  }
  .add-server-picker {
    border: var(--mw-component-add-server-picker-border-width) dashed var(--mw-component-add-server-picker-border);
  }
  .add-server-picker.has-icon {
    border-style: solid;
  }
  .add-server-picker:hover :global(.mw-button-icon) {
    transform: rotate(calc(var(--mw-component-icon-button-icon-hover-rotation) * 1deg))
      scale(var(--mw-component-icon-button-icon-hover-scale));
  }
  .add-server-plus {
    inset-inline-end: calc(-1 * var(--mw-component-add-server-picker-plus-offset));
    bottom: calc(-1 * var(--mw-component-add-server-picker-plus-offset) / 1.5);
    box-shadow:
      0 var(--mw-component-add-server-tab-disc-lip-height) 0 0 var(--mw-component-add-server-tab-disc-lip),
      0 0 0 var(--mw-component-add-server-focus-ring-width) var(--mw-component-add-server-panel-background);
  }
  /* A field's focus ring goes all the way round, bottom included, over its sunken top edge. */
  .add-server-field {
    box-shadow: inset 0 var(--mw-component-add-server-field-inset-height) 0 0 var(--mw-component-add-server-field-inset);
    outline: none;
  }
  .add-server-field:focus {
    box-shadow:
      inset 0 var(--mw-component-add-server-field-inset-height) 0 0 var(--mw-component-add-server-field-inset),
      0 0 0 var(--mw-component-add-server-focus-ring-width) var(--mw-component-add-server-focus-ring);
  }
  .add-server-template {
    box-shadow: 0 var(--mw-component-add-server-template-lip-height) 0 0 var(--mw-component-add-server-template-lip);
    transition:
      background-color var(--mw-motion-duration-fast) var(--mw-motion-easing-standard),
      translate calc(2 * var(--mw-motion-duration-spring)) var(--mw-button-spring);
  }
  .add-server-template.is-chosen {
    box-shadow: 0 var(--mw-component-add-server-template-lip-height) 0 0 var(--mw-component-add-server-template-lip-selected);
  }
  .add-server-template:active {
    translate: 0 calc(var(--mw-component-add-server-template-lip-height) - 1px);
  }
  .add-server-template:has(:focus-visible) {
    outline: var(--mw-size-focus-ring-width) solid var(--mw-color-focus);
    outline-offset: var(--mw-size-focus-ring-offset);
  }
  .add-server-gem {
    box-shadow: inset 0 calc(-1 * var(--mw-component-add-server-gem-shade-height)) 0 0 var(--mw-component-add-server-gem-shade);
  }
  /* A recognised code's ticket pops in on the icon spring and stands on its lip. The lip is a
     drop shadow on the wrapper: the card's mask would cut a box shadow along with the notches. */
  .add-server-ticket {
    filter: drop-shadow(0 var(--mw-component-add-server-card-lip-height) 0 var(--mw-component-add-server-card-lip));
    animation: add-server-found-in calc(2 * var(--mw-component-icon-button-icon-spring-response)) var(--mw-icon-spring) both;
  }
  .add-server-ticket-card {
    overflow: hidden;
    border-radius: var(--mw-component-add-server-ticket-radius);
    mask:
      radial-gradient(
          circle at var(--mw-component-add-server-ticket-stub-width) 0,
          transparent var(--mw-component-add-server-ticket-notch-radius),
          #000 calc(var(--mw-component-add-server-ticket-notch-radius) + 0.5px)
        )
        top / 100% 51% no-repeat,
      radial-gradient(
          circle at var(--mw-component-add-server-ticket-stub-width) 100%,
          transparent var(--mw-component-add-server-ticket-notch-radius),
          #000 calc(var(--mw-component-add-server-ticket-notch-radius) + 0.5px)
        )
        bottom / 100% 51% no-repeat;
  }
  .add-server-ticket-icon {
    width: var(--mw-component-add-server-ticket-icon-size);
    height: var(--mw-component-add-server-ticket-icon-size);
    border-radius: var(--mw-component-add-server-ticket-icon-radius);
    box-shadow: 0 var(--mw-component-add-server-ticket-icon-lip-height) 0 0 var(--mw-component-add-server-ticket-icon-lip);
  }
  .add-server-ticket-perforation {
    flex: none;
    margin-block: var(--mw-component-add-server-ticket-perforation-inset);
    border-inline-start: var(--mw-component-add-server-ticket-perforation-width) dotted var(--mw-component-add-server-ticket-perforation);
  }
  @media (prefers-reduced-motion: reduce) {
    .add-server-ticket {
      animation: none;
    }
    .add-server-template:active {
      translate: none;
    }
  }
  @keyframes add-server-found-in {
    from {
      opacity: 0;
      scale: var(--mw-component-add-server-found-enter-scale);
    }
    30% {
      opacity: 1;
    }
  }
  .add-server-cancel {
    --mw-button-lip: var(--mw-component-add-server-cancel-lip);
  }
  .add-server-primary {
    --mw-button-lip: var(--mw-component-button-primary-lip);
  }
</style>

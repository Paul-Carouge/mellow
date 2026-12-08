<script lang="ts">
  import { onMount } from "svelte";

  import { strings } from "../i18n";
  import { type MellowClient, describeError } from "../lib/client.svelte";
  import type { ChosenStatus, CurrentUser } from "../lib/protocol";
  import Avatar from "./Avatar.svelte";
  import CustomStatusDialog from "./CustomStatusDialog.svelte";
  import { displayName } from "./format";
  import Icon from "./Icon.svelte";
  import IconButton from "./IconButton.svelte";
  import ContextMenu from "./ContextMenu.svelte";
  import { createPopoverToggle } from "./popover-toggle";
  import StatusIndicator from "./StatusIndicator.svelte";
  import { durationTokenInMilliseconds } from "./tokens";
  import { prepareChimeSound } from "./chime-sound";

  // The user card across the navigator's foot (ADR-0022 §4): as tall as the composer's base row
  // and as far from the bottom of its card, so both line up across the window (size.dock.*).
  // The avatar and name open the status menu (DESIGN.md §5.3); the gear opens the settings.
  interface Props {
    client: MellowClient;
    user: CurrentUser;
    onopenusersettings: () => void;
  }

  let { client, user, onopenusersettings }: Props = $props();

  const CHOSEN_STATUSES: readonly ChosenStatus[] = ["online", "idle", "do_not_disturb", "invisible"];
  const HINT_BY_STATUS: Partial<Record<ChosenStatus, string>> = {
    do_not_disturb: strings.userCard.doNotDisturbHint,
    invisible: strings.userCard.invisibleHint,
  };

  // The microphone and headset toggles drive the voice connection (ADR-0030), and hold before
  // joining too, stored in this browser, as on Discord.
  const voice = $derived(client.voice);
  const isMicrophoneMuted = $derived(voice.isMicrophoneMuted);
  const microphoneProblem = $derived(
    voice.phase !== "idle" && voice.microphoneProblem ? strings.voice.microphoneProblems[voice.microphoneProblem] : null,
  );

  /** A click is the gesture that lets the toggle sounds play. */
  function toggleMicrophoneFromClick() {
    void prepareChimeSound();
    void voice.toggleMicrophone();
  }

  function toggleDeafenedFromClick() {
    void prepareChimeSound();
    voice.toggleDeafened();
  }

  const chosenStatus = $derived(user.status ?? "online");
  // Your own card shows your sentence even while invisible; others see none then.
  const customStatus = $derived(user.custom_status ?? null);

  let card = $state<HTMLElement | null>(null);
  let statusButton = $state<HTMLButtonElement | null>(null);
  let menu = $state<ContextMenu | null>(null);
  let isMenuOpen = $state(false);
  let isSavingStatus = $state(false);
  let menuError = $state("");
  let isCustomStatusDialogOpen = $state(false);
  let isUserIdCopied = $state(false);
  let copiedTimer: ReturnType<typeof setTimeout> | undefined;
  const menuToggle = createPopoverToggle(() => isMenuOpen);

  onMount(() => () => clearTimeout(copiedTimer));

  function openMenu() {
    if (!card) {
      return;
    }
    // Across the card's width, above it: the card sits at the bottom of the window. Focus goes
    // to the current status.
    menuError = "";
    menu?.open({ kind: "anchor", bounds: card.getBoundingClientRect(), align: "stretch" }, statusButton);
  }

  async function chooseStatus(status: ChosenStatus) {
    if (isSavingStatus) {
      return;
    }
    if (status === chosenStatus) {
      menu?.close();
      return;
    }
    isSavingStatus = true;
    menuError = "";
    try {
      await client.updatePresence(status, customStatus);
      menu?.close();
    } catch (error) {
      menuError = describeError(error, strings.userCard.statusFailed);
    } finally {
      isSavingStatus = false;
    }
  }

  function openCustomStatusDialog() {
    menu?.close();
    isCustomStatusDialogOpen = true;
  }

  async function copyUserId() {
    menuError = "";
    try {
      await navigator.clipboard.writeText(user.id);
    } catch (error) {
      console.warn("copying the user ID failed", error);
      menuError = strings.userCard.copyUserIdFailed;
      return;
    }
    menu?.close();
    // The card's second line says so where focus lands, and the live region tells screen readers.
    isUserIdCopied = true;
    clearTimeout(copiedTimer);
    copiedTimer = setTimeout(
      () => (isUserIdCopied = false),
      durationTokenInMilliseconds("component-dialog-copied-label-duration"),
    );
  }

  const buttonClass = "voice-toggle mw-round relative size-(--mw-component-user-panel-button-size)";
  const iconClass = "size-(--mw-component-user-panel-button-icon-size)";
  // The status menu as a bubble (owner's mockup, 2026-12-07): pill rows, each lead in a round.
  const menuRowClass = (isChecked: boolean) => [
    "relative flex min-h-(--mw-component-user-panel-menu-row-min-height) w-full items-center gap-(--mw-component-user-panel-menu-row-gap) rounded-full py-2xs ps-(--mw-component-user-panel-menu-row-padding-start) pe-(--mw-component-user-panel-menu-row-padding-end) text-start focus-visible:focus-ring-inset aria-disabled:opacity-(--mw-component-button-disabled-opacity) pointer-coarse:min-h-(--mw-size-hit-web-min)",
    isChecked
      ? "bg-(--mw-component-user-panel-menu-row-background-selected) text-(--mw-component-context-menu-item-text-focus)"
      : "text-(--mw-component-context-menu-item-text) hover:bg-(--mw-component-user-panel-menu-row-background-hover) hover:text-(--mw-component-context-menu-item-text-focus) focus-visible:bg-(--mw-component-user-panel-menu-row-background-hover)",
  ];
  const menuLeadClass =
    "grid size-(--mw-component-user-panel-menu-lead-size) shrink-0 place-items-center rounded-full bg-(--mw-component-user-panel-menu-lead-background)";
  const menuHintClass = "type-body-sm text-(--mw-component-context-menu-item-hint-text)";
</script>

<div
  bind:this={card}
  class="col-span-full flex min-h-(--mw-size-dock-height) min-w-0 items-center gap-2xs rounded-(--mw-component-user-panel-radius) bg-(--mw-component-user-panel-background) ps-2xs pe-2xs mx-(--mw-size-dock-margin) mb-(--mw-size-dock-margin)"
>
  <button
    bind:this={statusButton}
    type="button"
    aria-haspopup="menu"
    aria-expanded={isMenuOpen}
    aria-controls="status-menu"
    aria-label={strings.userCard.statusButtonLabel(displayName(user), strings.presence[chosenStatus], customStatus)}
    class="status-button my-2xs flex min-w-0 flex-1 items-center gap-xs rounded-(--mw-component-user-panel-identity-radius) py-3xs ps-3xs pe-(--mw-component-user-panel-identity-padding-end) text-start transition-colors duration-(--mw-motion-duration-fast) ease-(--mw-motion-easing-standard)"
    onpointerdown={menuToggle.notePress}
    onclick={() => (menuToggle.shouldOpenOnClick() ? openMenu() : menu?.close())}
  >
    <Avatar {user} sizeToken="--mw-component-user-panel-avatar-size" presence={chosenStatus} ringColorToken="--status-cut" />
    <span class="flex min-w-0 flex-1 flex-col">
      <span class="type-user-panel-name text-(--mw-component-user-panel-name-text) [overflow-wrap:anywhere]">{displayName(user)}</span>
      {#if isUserIdCopied}
        <span class="status-line flex min-w-0 items-center gap-2xs type-body-sm">
          <Icon name="check" class="size-(--mw-component-status-size-menu)" />
          <span class="min-w-0">{strings.userCard.userIdCopied}</span>
        </span>
      {:else if customStatus}
        <span class="status-line type-body-sm [overflow-wrap:anywhere]">{customStatus}</span>
      {/if}
    </span>
  </button>
  <!-- The accessible name stays; the state is aria-pressed, the strike and the colour (never colour alone).
       Connected with no microphone, the tooltip says why it shows muted. -->
  <IconButton
    icon="microphone"
    label={strings.userCard.muteMicrophone}
    title={microphoneProblem ?? (isMicrophoneMuted ? strings.userCard.unmuteMicrophone : strings.userCard.muteMicrophone)}
    aria-pressed={isMicrophoneMuted}
    aria-keyshortcuts="Control+Shift+M"
    class={buttonClass}
    {iconClass}
    onclick={toggleMicrophoneFromClick}
  />
  <IconButton
    icon="headphones"
    label={strings.userCard.deafen}
    title={voice.toggles.isDeafened ? strings.userCard.undeafen : strings.userCard.deafen}
    aria-pressed={voice.toggles.isDeafened}
    aria-keyshortcuts="Control+Shift+D"
    class={buttonClass}
    {iconClass}
    onclick={toggleDeafenedFromClick}
  />
  <!-- Sign out lives in the settings navigation, as on desktop (DESIGN.md §5.9). -->
  <IconButton
    icon="gear-six"
    label={strings.userCard.userSettings}
    class="mw-round size-(--mw-component-user-panel-button-size)"
    {iconClass}
    onclick={onopenusersettings}
  />
</div>

<ContextMenu
  bind:this={menu}
  bind:isOpen={isMenuOpen}
  id="status-menu"
  label={strings.userCard.statusMenu}
  errorMessage={menuError}
  gapToken="space-2xs"
>
  <!-- The bubble's tab names it on its top edge; the menu's own name says it to screen readers. -->
  <span
    aria-hidden="true"
    class="absolute start-(--mw-component-user-panel-menu-tab-inset) top-[calc(-1*var(--mw-component-user-panel-menu-tab-height)/2)] flex h-(--mw-component-user-panel-menu-tab-height) items-center gap-xs rounded-full bg-(--mw-component-user-panel-menu-tab-background) ps-(--mw-component-user-panel-menu-tab-padding-start) pe-(--mw-component-user-panel-menu-tab-padding-end) type-badge whitespace-nowrap text-(--mw-component-user-panel-menu-tab-text) shadow-[0_var(--mw-component-chat-header-round-lip-height)_0_0_var(--mw-component-user-panel-menu-tab-lip)]"
  >
    <span class="size-(--mw-component-user-panel-menu-tab-dot-size) rounded-full bg-current"></span>
    {strings.userCard.statusMenu}
  </span>
  {#each CHOSEN_STATUSES as status (status)}
    {@const isChecked = status === chosenStatus}
    {@const hint = HINT_BY_STATUS[status]}
    <button
      type="button"
      role="menuitemradio"
      aria-checked={isChecked}
      aria-disabled={isSavingStatus || undefined}
      class={menuRowClass(isChecked)}
      onclick={() => void chooseStatus(status)}
    >
      {#if isChecked}
        <span
          aria-hidden="true"
          class="absolute top-1/2 start-[calc(-1*var(--mw-component-channel-row-unread-pill-width))] h-(--mw-component-channel-row-selected-notch-height) w-(--mw-component-channel-row-unread-pill-width) -translate-y-1/2 rounded-full bg-(--mw-component-channel-row-selected-notch-color)"
        ></span>
      {/if}
      <span class={menuLeadClass}><StatusIndicator {status} sizeToken="--mw-component-status-size-menu" /></span>
      <span class="flex min-w-0 flex-1 flex-col">
        <span class="type-menu-item">{strings.presence[status]}</span>
        {#if hint}<span class={menuHintClass}>{hint}</span>{/if}
      </span>
      <!-- The check says which one is yours without relying on colour. -->
      {#if isChecked}
        <span
          class="grid size-(--mw-component-user-panel-menu-check-size) shrink-0 place-items-center rounded-full bg-(--mw-component-user-panel-menu-check-background) text-(--mw-component-user-panel-menu-check-icon) shadow-[0_var(--mw-component-user-panel-menu-check-lip-height)_0_0_var(--mw-component-user-panel-menu-check-lip)]"
        >
          <Icon name="check" class="size-(--mw-component-user-panel-menu-check-icon-size)" />
        </span>
      {/if}
    </button>
  {/each}
  <hr class="mw-dot-rule mx-sm my-2xs shrink-0 border-0" />
  <button type="button" role="menuitem" class={menuRowClass(false)} onclick={openCustomStatusDialog}>
    <span class={menuLeadClass}><Icon name="smiley" class="size-(--mw-component-user-panel-menu-lead-icon-size)" /></span>
    <span class="min-w-0 flex-1 type-menu-item">{customStatus ? strings.userCard.editCustomStatus : strings.userCard.setCustomStatus}</span>
  </button>
  <button type="button" role="menuitem" class={menuRowClass(false)} onclick={() => void copyUserId()}>
    <span class={menuLeadClass}><Icon name="copy" class="size-(--mw-component-user-panel-menu-lead-icon-size)" /></span>
    <span class="min-w-0 flex-1 type-menu-item">{strings.userCard.copyUserId}</span>
  </button>
</ContextMenu>

<!-- Exists from the start, so its first change is announced. -->
<p class="sr-only" aria-live="polite">{isUserIdCopied ? strings.userCard.userIdCopied : ""}</p>

{#if isCustomStatusDialogOpen}
  <CustomStatusDialog
    {client}
    onclose={() => (isCustomStatusDialogOpen = false)}
    fallbackFocus={() => statusButton?.focus()}
  />
{/if}

<style>
  /* The status shape is cut out of whatever the button shows behind it, hovered or open too. */
  /* The status menu's bubble: rounder, with room under its tab (`#status-menu` is this card's). */
  :global(#status-menu) {
    border-radius: var(--mw-component-user-panel-menu-radius);
    /* A popover scrolls its overflow by default, which would clip the tab on its top edge. */
    overflow: visible;
    padding: var(--mw-component-user-panel-menu-padding-top) var(--mw-component-user-panel-menu-padding)
      var(--mw-component-user-panel-menu-padding);
  }
  .status-button {
    --status-cut: var(--mw-component-user-panel-identity-background);
    background-color: var(--status-cut);
  }
  .status-button:hover,
  .status-button[aria-expanded="true"] {
    --status-cut: var(--mw-component-user-panel-identity-background-hover);
  }
  .status-line {
    color: var(--mw-component-user-panel-status-text);
  }
  .status-button:hover .status-line,
  .status-button[aria-expanded="true"] .status-line {
    color: var(--mw-component-user-panel-status-text-hover);
  }
  /* The strike is cut out of the surface behind it, so it reads across the glyph. */
  :global(.voice-toggle) {
    --strike-cut: var(--mw-component-chat-header-round-background);
  }
  :global(.voice-toggle:hover) {
    --strike-cut: var(--mw-component-chat-header-round-background-hover);
  }
  :global(.voice-toggle[aria-pressed="true"]) {
    color: var(--mw-component-user-panel-toggle-muted-icon);
  }
  :global(.voice-toggle)::after {
    content: "";
    position: absolute;
    left: 50%;
    top: 50%;
    width: var(--mw-component-user-panel-toggle-strike-width);
    height: var(--mw-component-user-panel-toggle-strike-length);
    border-radius: var(--mw-radius-full);
    background: var(--mw-component-user-panel-toggle-muted-icon);
    box-shadow: 0 0 0 var(--mw-component-user-panel-toggle-strike-cut-width) var(--strike-cut);
    translate: -50% -50%;
    rotate: -45deg;
    scale: 1 0;
    transition: scale var(--mw-motion-duration-fast) var(--mw-motion-easing-enter);
  }
  :global(.voice-toggle[aria-pressed="true"])::after {
    scale: 1 1;
  }
</style>

<script lang="ts">
  import { MediaQuery } from "svelte/reactivity";

  import { strings } from "../i18n";
  import type { MellowClient } from "../lib/client.svelte";
  import { Permission, type Snowflake } from "../lib/protocol";
  import {
    SCREEN_SHARE_QUALITIES,
    type ScreenShareQuality,
    shownScreenSoundDeviceId,
    soundlessShareAdvice,
  } from "../lib/screen-share";
  import { screenSoundPlatform } from "../lib/voice-browser";
  import Button from "./Button.svelte";
  import { callProblemLook, ringingNames } from "./calls-view";
  import { conversationDisplayName } from "./group-conversations";
  import ContextMenu from "./ContextMenu.svelte";
  import { contextMenuTrigger } from "./context-menu-trigger";
  import Icon from "./Icon.svelte";
  import IconButton from "./IconButton.svelte";
  import { playInterfaceSound } from "./interface-sounds.svelte";
  import LazyComponent from "./LazyComponent.svelte";
  import type { MenuOrigin } from "./menu-placement";
  import { createPopoverToggle } from "./popover-toggle";
  import { holds } from "./server-access";
  import SoundboardPopover from "./SoundboardPopover.svelte";
  import { minimumWidthQueryForPanes } from "./tokens";
  import { describeMissingDevices, problemLook, screenSoundNoticeSentence, signalLook } from "./voice-panel";

  // The voice panel (DESIGN.md §5.3, ADR-0030): a card like the user card, directly above it, in
  // the connection dock's slot (§4.2). While connected: the state with its signal bars, the channel
  // and server (a link to the server), and Disconnect. After a problem: what happened, how to fix
  // it, Try again when it may pass, and Close. Loaded only while voice is in use or a problem shows;
  // its live regions are `VoiceAnnouncements`, which always exist so their first change is read out.
  // In a private call (ADR-0062) the second line names the conversation and opens it, or says who
  // is being rung; there is no soundboard; a call that could not start, or that nobody answered,
  // says so here with "Rappeler" when calling again may work.
  interface Props {
    client: MellowClient;
    /** After the channel line opened its server (the narrow layout closes its drawer). */
    onnavigate: () => void;
    /** The soundboard's "Add sounds": Server settings at Soundboard. */
    onaddsounds: (guildId: Snowflake) => void;
  }

  let { client, onnavigate, onaddsounds }: Props = $props();

  // The soundboard sits beside the navigator when the window has room for both, else it rises
  // from the bottom of the screen like the emoji picker.
  const hasRoomForSoundboardBeside = new MediaQuery(
    minimumWidthQueryForPanes(["component-navigator-strip-width", "component-sidebar-width", "component-emoji-picker-width"]),
  );
  let soundboardButton = $state<HTMLButtonElement | null>(null);
  let isSoundboardOpen = $state(false);
  const soundboardToggle = createPopoverToggle(() => isSoundboardOpen);

  // The dock (owner's validated mockup, 2026-12-08): the camera, the share and the soundboard on
  // one row. Sharing is one pill: it starts the share, and while live it opens the share's menu
  // (what is shared, its quality, its sound, Stop), anchored on the row like the camera's.
  let dockRow = $state<HTMLElement | null>(null);
  let sharePill = $state<HTMLButtonElement | null>(null);
  let shareMenu = $state<ContextMenu | null>(null);
  let isShareMenuOpen = $state(false);
  let isSoundHelpOpen = $state(false);
  const shareMenuToggle = createPopoverToggle(() => isShareMenuOpen);
  /** The share menu's page: its rows, or one of the choices a row leads to. */
  let sharePage = $state<"main" | "quality" | "sound">("main");
  // Only Chromium shares a picker's sound, and only Linux gets the commands' help.
  const soundPlatform = screenSoundPlatform();
  const soundAdvice = soundlessShareAdvice(soundPlatform.chromiumPlatform);
  function openShareMenu(page: typeof sharePage, isFromPointer = false) {
    if (dockRow && sharePill) {
      void voice.refreshScreenSoundDevices();
      sharePage = page;
      shareMenu?.open({ kind: "anchor", bounds: dockRow.getBoundingClientRect(), align: "stretch" }, sharePill, isFromPointer);
    }
  }
  function pressSharePill() {
    if (!voice.isSharingScreen) {
      void voice.startScreenShare();
    } else if (shareMenuToggle.shouldOpenOnClick()) {
      openShareMenu("main");
    } else {
      shareMenu?.close();
    }
  }
  function chooseQuality(quality: ScreenShareQuality) {
    voice.setScreenShareQuality(quality);
    openShareMenu("main");
  }
  function chooseSound(deviceId: string | null) {
    voice.setScreenSoundDevice(deviceId);
    openShareMenu("main");
  }
  function openSoundHelp() {
    shareMenu?.close();
    isSoundHelpOpen = true;
  }
  function stopSharing() {
    shareMenu?.close();
    voice.stopScreenShare();
  }

  // The camera (ADR-0035): its pebble turns it on (and opens the call view, where your own tile
  // says it is starting) or off; a right-click, a long press, Shift+F10 or the Menu key on it
  // chooses which camera, applied live.
  let cameraMenu = $state<ContextMenu | null>(null);
  function openCameraMenu(_origin: MenuOrigin, invoker: HTMLElement, source: "pointer" | "keyboard"): boolean {
    if (!dockRow) {
      return false;
    }
    void voice.refreshCameraDevices();
    cameraMenu?.open({ kind: "anchor", bounds: dockRow.getBoundingClientRect(), align: "stretch" }, invoker, source === "pointer");
    return true;
  }
  function chooseCamera(deviceId: string | null) {
    cameraMenu?.close();
    void voice.setCameraDevice(deviceId);
  }
  function toggleCamera() {
    if (voice.isCameraOn || voice.isCameraStarting) {
      voice.stopCamera();
      return;
    }
    voice.openCallView();
    void voice.startCamera();
  }

  const voice = $derived(client.voice);
  const place = $derived(client.voiceChannel);
  const conversation = $derived(place ? null : client.callConversation);
  const conversationName = $derived(conversation ? conversationDisplayName(conversation, client.user?.id ?? null) : "");
  const ownCall = $derived(conversation ? (client.callsByChannelId.get(conversation.id) ?? null) : null);
  const isRinging = $derived(conversation !== null && client.callPhaseOf(conversation.id) === "outgoing");
  const cameraLabel = $derived(
    voice.isCameraStarting ? strings.camera.starting : voice.isCameraOn ? strings.camera.turnOff : strings.camera.turnOn,
  );
  const signal = $derived(signalLook(voice.roundTripMilliseconds));
  const problem = $derived(voice.problem);
  const problemChannelId = $derived(problem && "channelId" in problem ? problem.channelId : null);
  const problemConversation = $derived(client.conversations.find((candidate) => candidate.id === problemChannelId) ?? null);
  const problemChannelName = $derived.by(() => {
    if (problemConversation) {
      return conversationDisplayName(problemConversation, client.user?.id ?? null);
    }
    const channel = client.guilds.flatMap((guild) => guild.channels).find((candidate) => candidate.id === problemChannelId);
    return channel?.name ?? strings.voice.voiceChannel;
  });
  /** A call says some problems in its own words (nobody answered is not an error), and may offer to call again. */
  const callLook = $derived(problem && problemConversation ? callProblemLook(problem, problemChannelName) : null);
  const look = $derived.by(() => {
    if (callLook) {
      return { title: callLook.title, sentence: callLook.sentence, tone: callLook.tone, canRetry: false };
    }
    if (problem) {
      return problemLook(problem, problemChannelName);
    }
    const failed = client.callProblem;
    if (failed) {
      const failedConversation = client.conversations.find((candidate) => candidate.id === failed.channelId);
      const name = failedConversation ? conversationDisplayName(failedConversation, client.user?.id ?? null) : strings.voice.someone;
      return { title: strings.calls.couldNotCall(name), sentence: strings.calls.failures[failed.failure], tone: "error" as const, canRetry: false };
    }
    return null;
  });
  /** "Rappeler": after nobody answered, or a call that may start on a second try. */
  const callAgainChannelId = $derived(
    callLook?.canCallAgain && problemConversation
      ? problemConversation.id
      : !problem && client.callProblem && (client.callProblem.failure === "other" || client.callProblem.failure === "rate-limited")
        ? client.callProblem.channelId
        : null,
  );
  function dismissLook() {
    voice.dismissProblem();
    client.dismissCallProblem();
  }
  function callAgain(channelId: Snowflake) {
    voice.dismissProblem();
    void client.startCall(channelId);
  }
  function openConversation() {
    if (conversation) {
      client.selectGuild(null, conversation.id);
      onnavigate();
    }
  }
  const shownSoundDeviceId = $derived(shownScreenSoundDeviceId(voice.screenSoundDevices, voice.screenSoundDeviceId));
  /** The "Shared sound" row's value: what the share carries, or what it will carry. */
  const soundValue = $derived.by(() => {
    if (voice.isSharingScreen && voice.sharedSound === "none") {
      return strings.screenShare.noSound;
    }
    if (shownSoundDeviceId === null || (voice.isSharingScreen && voice.sharedSound === "screen")) {
      return strings.screenShare.soundFromScreen;
    }
    return voice.screenSoundDevices.find((device) => device.deviceId === shownSoundDeviceId)?.label ?? strings.screenShare.audioInputHint;
  });
  /** Under the sound row: how to get some sound, or why the chosen source failed. */
  const soundTip = $derived(
    screenSoundNoticeSentence(voice.screenSoundNotice ?? (voice.isSharingScreen && voice.sharedSound === "none" ? "no-sound" : null), soundAdvice),
  );
  /** A warning the pill wears as a dot; its sentence is in the menu. */
  const shareWarning = $derived(
    voice.isMutedMicrophoneHeardInShare
      ? strings.screenShare.mutedMicrophoneHeard
      : voice.screenSoundNotice === "source-unavailable"
        ? strings.screenShare.soundNotices["source-unavailable"]
        : "",
  );
  const hasVideoKeys = $derived(voice.canShareScreen || voice.isSharingScreen || voice.isCameraOn);
  // Leaving voice takes the soundboard with it.
  $effect(() => {
    if (voice.phase === "idle") {
      isSoundboardOpen = false;
    }
  });
  const statusLabel = $derived(
    voice.phase === "connected" ? strings.voice.connected : voice.phase === "reconnecting" ? strings.voice.reconnecting : strings.voice.connecting,
  );
  const pushToTalkKey = $derived(voice.settings.pushToTalkKey);
  const deviceNotices = $derived(describeMissingDevices(voice));
  const signalClass = $derived(
    voice.phase !== "connected" || signal.quality === null
      ? "text-(--mw-component-voice-panel-signal-unknown)"
      : {
          good: "text-(--mw-component-voice-panel-signal-good)",
          medium: "text-(--mw-component-voice-panel-signal-medium)",
          poor: "text-(--mw-component-voice-panel-signal-poor)",
        }[signal.quality],
  );

  function openServer() {
    if (place) {
      client.selectGuild(place.guild.id, client.selectedGuildId === place.guild.id ? client.selectedChannelId : null);
      onnavigate();
    }
  }

  const cardClass =
    "mx-(--mw-component-voice-panel-margin) mb-2xs rounded-(--mw-component-voice-panel-radius) bg-(--mw-component-voice-panel-background) px-(--mw-component-voice-panel-padding-inline) py-(--mw-component-voice-panel-padding-block)";
  const menuItemClass =
    "group flex min-h-(--mw-component-context-menu-item-height) w-full items-center gap-xs rounded-(--mw-component-context-menu-item-radius) px-(--mw-component-context-menu-item-padding-inline) py-2xs text-start text-(--mw-component-context-menu-item-text) hover:bg-(--mw-component-context-menu-item-background-focus) hover:text-(--mw-component-context-menu-item-text-focus) pointer-coarse:min-h-(--mw-size-hit-web-min)";
  const menuHintClass =
    "truncate type-body-sm text-(--mw-component-context-menu-item-hint-text) group-hover:text-(--mw-component-context-menu-item-hint-text-focus)";
  const menuGroupLabelClass =
    "px-(--mw-component-context-menu-item-padding-inline) pt-2xs pb-3xs type-category text-(--mw-component-context-menu-item-hint-text)";
  const menuSeparatorClass =
    "mx-(--mw-component-context-menu-separator-margin-inline) my-(--mw-component-context-menu-separator-margin-block) h-(--mw-component-context-menu-separator-height) shrink-0 border-0 bg-(--mw-component-context-menu-separator)";
  const placeLinkClass =
    "min-w-0 rounded-xs text-start type-user-panel-name [overflow-wrap:anywhere] text-(--mw-component-voice-panel-place-text) hover:underline pointer-coarse:min-h-(--mw-size-hit-web-min)";
  /** The panel's keys: pebbles standing on their lip (owner's mockup, 2026-12-08). */
  const pebbleClass = "mw-round mw-pebble size-(--mw-component-voice-panel-pebble-size)";
  const pebbleIconClass = "size-(--mw-component-voice-panel-pebble-icon-size)";
  const hangUpClass =
    "[--mw-round-fill:var(--mw-component-voice-panel-hang-up-background)] [--mw-round-ink:var(--mw-component-voice-panel-hang-up-icon)] [--mw-round-fill-hover:var(--mw-component-voice-panel-hang-up-background-hover)] [--mw-round-ink-hover:var(--mw-component-voice-panel-hang-up-icon-hover)] [--mw-round-lip:var(--mw-component-voice-panel-hang-up-lip)]";
  /** A notice's close (`.mw-close` gives its look). */
  const closeClass = "-me-3xs size-(--mw-component-user-panel-button-size)";
  const noticeClass = "mt-2xs flex items-center gap-2xs type-body-sm text-(--mw-component-voice-panel-hint-text)";
  const noticeIconClass = "size-(--mw-component-voice-panel-signal-icon-size) shrink-0";
  const menuRowClass =
    "flex min-h-(--mw-component-context-menu-item-height) w-full flex-wrap items-center gap-x-xs gap-y-3xs rounded-(--mw-component-context-menu-item-radius) px-(--mw-component-context-menu-item-padding-inline) py-2xs text-start text-(--mw-component-context-menu-item-text) hover:bg-(--mw-component-context-menu-item-background-focus) hover:text-(--mw-component-context-menu-item-text-focus) pointer-coarse:min-h-(--mw-size-hit-web-min)";
  const menuTipClass = "flex gap-2xs px-(--mw-component-context-menu-item-padding-inline) pb-2xs type-body-sm text-(--mw-component-voice-panel-menu-tip-text)";
</script>

{#snippet choice(isChecked: boolean, label: string, hint: string, onchoose: () => void, isFigure = false)}
  <button type="button" role="menuitemradio" aria-checked={isChecked} class={menuItemClass} onclick={onchoose}>
    <span class="flex min-w-0 flex-1 flex-col">
      <!-- Device names can be long ("Monitor of Built-in Audio Analog Stereo"): whole in the tooltip. -->
      <span class={["truncate type-menu-item", isFigure && "tabular-nums"]} title={label}>{label}</span>
      {#if hint}<span class={menuHintClass}>{hint}</span>{/if}
    </span>
    <!-- The check says which one is chosen without relying on colour. -->
    {#if isChecked}<Icon name="check" class="size-(--mw-component-context-menu-item-icon-size) shrink-0" />{/if}
  </button>
{/snippet}

<div class="min-w-0">
  {#if voice.phase !== "idle" && (place || conversation)}
    <section aria-label={strings.voice.panel} class={cardClass}>
      <!-- The head: the signal in a green pebble, the place in bold with its state in green under
           it, and hang up. The bars and the words change together; the round trip is the
           pebble's tooltip and is read out after the state. -->
      <div class="flex min-w-0 items-center gap-(--mw-component-voice-panel-head-gap)">
        <span
          class={[
            "mw-pebble-shape grid size-(--mw-component-voice-panel-pebble-size) shrink-0 place-items-center",
            voice.phase === "connected" ? "bg-(--mw-component-voice-panel-live-background)" : "bg-(--mw-component-voice-panel-live-background-pending)",
          ]}
          title={voice.phase === "connected" ? signal.description : undefined}
        >
          <Icon name={signal.icon} class="{pebbleIconClass} {signalClass}" />
        </span>
        <div class="flex min-w-0 flex-1 flex-col items-start">
          {#if place}
            <button type="button" aria-label={strings.voice.openServer(place.channel.name, place.guild.name)} class={placeLinkClass} onclick={openServer}>
              {place.channel.name} · {place.guild.name}
            </button>
          {:else}
            <button type="button" aria-label={strings.calls.openConversation(conversationName)} class={placeLinkClass} onclick={openConversation}>
              {strings.calls.callWith(conversationName)}
            </button>
          {/if}
          <p
            class={[
              "min-w-0 type-body-sm",
              voice.phase === "connected" ? "text-(--mw-component-voice-panel-status-connected-text)" : "text-(--mw-component-voice-panel-status-pending-text)",
            ]}
          >
            {isRinging && ownCall ? strings.calls.ringing(ringingNames(ownCall, conversation)) : statusLabel}
            {#if voice.phase === "connected"}<span class="sr-only">, {signal.description}</span>{/if}
          </p>
        </div>
        <IconButton
          icon="phone-disconnect"
          label={place ? strings.voice.disconnect : strings.calls.hangUp}
          class="{pebbleClass} {hangUpClass}"
          iconClass={pebbleIconClass}
          onclick={() => voice.leave()}
        />
      </div>
      {#if hasVideoKeys || place}
        <div aria-hidden="true" class="mw-profile-dots mt-(--mw-component-voice-panel-rule-margin-top) mb-(--mw-component-voice-panel-rule-margin-bottom)"></div>
        <!-- The dock: the camera, the share, the soundboard. The share's label wraps rather than
             being cut, its side padding kept. -->
        <div bind:this={dockRow} class="flex min-w-0 items-center gap-(--mw-component-voice-panel-dock-gap)">
          {#if hasVideoKeys}
            <IconButton
              icon="video-camera"
              label={cameraLabel}
              title="{cameraLabel}. {strings.camera.chooseHint}"
              aria-busy={voice.isCameraStarting}
              aria-controls="camera-options-menu"
              data-on={voice.isCameraOn || voice.isCameraStarting || undefined}
              class={pebbleClass}
              iconClass={pebbleIconClass}
              onclick={toggleCamera}
              {@attach contextMenuTrigger(openCameraMenu)}
            />
            <button
              bind:this={sharePill}
              type="button"
              aria-label={voice.isSharingScreen
                ? [strings.screenShare.livePillLabel(voice.screenShareQuality), shareWarning].filter(Boolean).join(". ")
                : undefined}
              aria-haspopup={voice.isSharingScreen ? "menu" : undefined}
              aria-expanded={voice.isSharingScreen ? isShareMenuOpen : undefined}
              aria-controls="screen-share-options-menu"
              title={voice.isSharingScreen ? strings.screenShare.optionsMenu : undefined}
              data-live={voice.isSharingScreen || undefined}
              disabled={!voice.canShareScreen && !voice.isSharingScreen}
              class="mw-share-pill flex min-h-(--mw-component-voice-panel-pill-height) min-w-0 flex-1 items-center justify-center gap-(--mw-component-voice-panel-pill-gap) px-(--mw-component-voice-panel-pill-padding-inline) py-(--mw-component-voice-panel-pill-padding-block) text-center type-button disabled:opacity-(--mw-component-button-disabled-opacity)"
              onpointerdown={shareMenuToggle.notePress}
              onclick={() => {
                playInterfaceSound("press");
                pressSharePill();
              }}
              {@attach contextMenuTrigger((_origin, _invoker, source) => {
                openShareMenu("main", source === "pointer");
                return true;
              })}
            >
              {#if voice.isSharingScreen}
                <span aria-hidden="true" class="mw-share-sweep"></span>
                <span aria-hidden="true" class="mw-beat"></span>
                <span class="relative min-w-0">{strings.screenShare.yourScreen}</span>
                <span class="mw-share-chip relative tabular-nums">{voice.screenShareQuality}</span>
                <Icon name="caret-up" class="relative size-(--mw-component-voice-panel-caret-size) shrink-0" />
                {#if shareWarning}<span aria-hidden="true" class="mw-share-warning"></span>{/if}
              {:else}
                <Icon name="monitor-arrow-up" class="size-(--mw-component-voice-panel-pill-icon-size) shrink-0" />
                <span class="min-w-0">{strings.screenShare.share}</span>
              {/if}
            </button>
          {/if}
          {#if place}
            {#if !hasVideoKeys}<span class="flex-1"></span>{/if}
            <IconButton
              bind:element={soundboardButton}
              icon="speaker-high"
              label={strings.soundboard.open}
              aria-haspopup="dialog"
              aria-expanded={isSoundboardOpen}
              data-on={isSoundboardOpen || undefined}
              class={pebbleClass}
              iconClass={pebbleIconClass}
              onpointerdown={soundboardToggle.notePress}
              onclick={() => {
                if (soundboardToggle.shouldOpenOnClick()) {
                  isSoundboardOpen = true;
                }
              }}
            />
          {/if}
        </div>
      {/if}
      {#if voice.cameraProblem}
        <div class={noticeClass}>
          <Icon name="warning-circle" class="{noticeIconClass} text-(--mw-component-voice-panel-problem-icon)" />
          <p class="min-w-0 flex-1">{strings.camera.problems[voice.cameraProblem]}</p>
          <IconButton
            icon="x"
            label={strings.common.close}
            isClose
            class={closeClass}
            iconClass={noticeIconClass}
            onclick={() => voice.dismissCameraProblem()}
          />
        </div>
      {/if}
      {#if voice.screenShareProblem}
        <!-- A cancelled picker is your own doing: no warning sign, just what happened. -->
        <div class={noticeClass}>
          {#if voice.screenShareProblem !== "denied"}
            <Icon name="warning-circle" class="{noticeIconClass} text-(--mw-component-voice-panel-problem-icon)" />
          {/if}
          <p class="min-w-0 flex-1">{strings.screenShare.problems[voice.screenShareProblem]}</p>
          <IconButton
            icon="x"
            label={strings.common.close}
            isClose
            class={closeClass}
            iconClass={noticeIconClass}
            onclick={() => voice.dismissScreenShareProblem()}
          />
        </div>
      {/if}
      {#if voice.microphoneProblem}
        <p class="{noticeClass} text-(--mw-component-voice-panel-microphone-problem-text)">
          <Icon name="microphone-slash" class={noticeIconClass} />
          <span class="min-w-0">{strings.voice.microphoneProblems[voice.microphoneProblem]}</span>
        </p>
      {/if}
      {#if voice.settings.inputMode === "push-to-talk"}
        <p class={noticeClass}>
          {#if !pushToTalkKey}
            <Icon name="warning-circle" class={noticeIconClass} />
          {/if}
          <span class="min-w-0">{pushToTalkKey ? strings.voice.pushToTalkHint(pushToTalkKey.label) : strings.voice.pushToTalkNoKey}</span>
        </p>
      {/if}
      {#each deviceNotices as notice (notice)}
        <p class={noticeClass}>
          <Icon name="warning-circle" class={noticeIconClass} />
          <span class="min-w-0">{notice}</span>
        </p>
      {/each}
    </section>
  {:else if look}
    <section aria-label={strings.voice.panel} class={cardClass}>
      <div role="alert" class="flex min-w-0 items-start gap-xs">
        <Icon
          name={callLook ? callLook.icon : look.tone === "error" ? "warning-circle" : "speaker-high"}
          class="mt-3xs size-(--mw-component-voice-panel-signal-icon-size) shrink-0 {look.tone === 'error'
            ? 'text-(--mw-component-voice-panel-problem-icon)'
            : 'text-(--mw-component-voice-panel-notice-icon)'}"
        />
        <div class="flex min-w-0 flex-1 flex-col gap-3xs">
          <p class="type-user-panel-name text-(--mw-component-voice-panel-problem-title-text)">{look.title}</p>
          <p class="type-body-sm text-(--mw-component-voice-panel-problem-text)">{look.sentence}</p>
        </div>
        <IconButton
          icon="x"
          label={strings.common.close}
          isClose
          class={closeClass}
          iconClass={noticeIconClass}
          onclick={dismissLook}
        />
      </div>
      {#if callAgainChannelId}
        {@const channelId = callAgainChannelId}
        <div class="mt-xs flex">
          <Button variant="secondary" isFullWidth onclick={() => callAgain(channelId)}>{strings.calls.callAgain}</Button>
        </div>
      {:else if look.canRetry}
        <div class="mt-xs flex">
          <Button variant="secondary" isFullWidth onclick={() => voice.retry()}>{strings.common.tryAgain}</Button>
        </div>
      {/if}
    </section>
  {/if}
  {#if isSoundboardOpen && soundboardButton && place}
    {@const guildId = place.guild.id}
    <SoundboardPopover
      {client}
      anchor={soundboardButton}
      isCompact={!hasRoomForSoundboardBeside.current}
      onaddsounds={holds(place.guild, Permission.MANAGE_EXPRESSIONS)
        ? () => {
            isSoundboardOpen = false;
            onaddsounds(guildId);
          }
        : null}
      onclose={(shouldReturnFocus) => {
        isSoundboardOpen = false;
        if (shouldReturnFocus) {
          soundboardButton?.focus();
        }
      }}
    />
  {/if}
  {#if voice.phase !== "idle"}
    <!-- The share's menu, in pages: what is shared, its quality and its sound (each leading to its
         choices), and Stop; before sharing, only the two rows. -->
    <ContextMenu
      bind:this={shareMenu}
      bind:isOpen={isShareMenuOpen}
      id="screen-share-options-menu"
      label={strings.screenShare.optionsMenu}
      gapToken="space-2xs"
    >
      {#if sharePage === "main"}
        {#if voice.isSharingScreen}
          <p class="flex items-center gap-xs px-(--mw-component-context-menu-item-padding-inline) pt-2xs pb-xs type-user-panel-name">
            <span aria-hidden="true" class="mw-beat"></span>{strings.screenShare.yourScreen}
          </p>
        {/if}
        <button type="button" role="menuitem" aria-haspopup="menu" class={menuRowClass} onclick={() => openShareMenu("quality")}>
          <Icon name="gauge" class="size-(--mw-component-context-menu-item-icon-size) shrink-0 text-(--mw-component-context-menu-item-hint-text)" />
          <span class="type-menu-item">{strings.screenShare.qualityGroup}</span>
          <span class="ms-auto flex items-center gap-3xs type-body-sm text-(--mw-component-context-menu-item-hint-text) tabular-nums">
            {strings.screenShare.qualityValue(voice.screenShareQuality)}
            <Icon name="caret-right" class="size-(--mw-component-voice-panel-caret-size) shrink-0" />
          </span>
        </button>
        <button type="button" role="menuitem" aria-haspopup="menu" class={menuRowClass} onclick={() => openShareMenu("sound")}>
          <Icon
            name={voice.isSharingScreen && voice.sharedSound === "none" ? "speaker-slash" : "speaker-high"}
            class="size-(--mw-component-context-menu-item-icon-size) shrink-0 text-(--mw-component-context-menu-item-hint-text)"
          />
          <span class="type-menu-item">{strings.screenShare.sharedSoundRow}</span>
          <span class="ms-auto flex min-w-0 items-center gap-3xs type-body-sm [overflow-wrap:anywhere] text-(--mw-component-context-menu-item-hint-text)">
            {soundValue}
            <Icon name="caret-right" class="size-(--mw-component-voice-panel-caret-size) shrink-0" />
          </span>
        </button>
        {#if soundTip}
          <p class={menuTipClass}>{soundTip}</p>
        {/if}
        {#if voice.isMutedMicrophoneHeardInShare}
          <p class={menuTipClass}>
            <Icon name="warning-circle" class="mt-3xs {noticeIconClass} text-(--mw-component-voice-panel-problem-icon)" />
            <span class="min-w-0">{strings.screenShare.mutedMicrophoneHeard}</span>
          </p>
        {/if}
        {#if voice.isSharingScreen}
          <button
            type="button"
            role="menuitem"
            class="mw-stop-pill mt-2xs mb-3xs flex min-h-(--mw-component-voice-panel-stop-height) w-full items-center justify-center gap-xs px-(--mw-component-voice-panel-pill-padding-inline) py-(--mw-component-voice-panel-pill-padding-block) text-center type-button"
            onclick={stopSharing}
          >
            <Icon name="square" class="size-(--mw-component-voice-panel-caret-size) shrink-0" />
            <span class="min-w-0">{strings.screenShare.stop}</span>
          </button>
        {/if}
      {:else}
        <button type="button" role="menuitem" class={menuItemClass} onclick={() => openShareMenu("main")}>
          <Icon name="caret-left" class="size-(--mw-component-context-menu-item-icon-size) shrink-0" />
          <span class="type-menu-item">{strings.screenShare.backToOptions}</span>
        </button>
        <hr class={menuSeparatorClass} />
        {#if sharePage === "quality"}
          <div role="group" aria-labelledby="screen-share-quality-group">
            <p id="screen-share-quality-group" class={menuGroupLabelClass}>{strings.screenShare.qualityGroup}</p>
            {#each SCREEN_SHARE_QUALITIES as quality (quality)}
              {@render choice(quality === voice.screenShareQuality, quality, strings.screenShare.qualityHints[quality], () => chooseQuality(quality), true)}
            {/each}
          </div>
        {:else}
          <div role="group" aria-labelledby="screen-share-sound-group">
            <p id="screen-share-sound-group" class={menuGroupLabelClass}>{strings.screenShare.soundGroup}</p>
            {@render choice(
              shownSoundDeviceId === null,
              strings.screenShare.soundFromScreen,
              soundAdvice === "sound-source" ? "" : strings.screenShare.soundFromScreenHint,
              () => chooseSound(null),
            )}
            {#each voice.screenSoundDevices as device (device.deviceId)}
              {@render choice(
                device.deviceId === shownSoundDeviceId,
                device.label,
                device.isSystemSound ? strings.screenShare.systemSoundHint : strings.screenShare.heardWhenMutedHint,
                () => chooseSound(device.deviceId),
              )}
            {/each}
          </div>
          {#if soundPlatform.isLinux}
            <hr class={menuSeparatorClass} />
            <button type="button" role="menuitem" class={menuItemClass} onclick={openSoundHelp}>
              <span class="type-menu-item">{strings.screenShare.soundHelp.open}</span>
            </button>
          {/if}
        {/if}
      {/if}
    </ContextMenu>
  {/if}
  {#if voice.phase !== "idle"}
    <ContextMenu
      bind:this={cameraMenu}
      id="camera-options-menu"
      label={strings.camera.optionsMenu}
      gapToken="space-2xs"
    >
      <div role="group" aria-labelledby="camera-choice-group">
        <p id="camera-choice-group" class={menuGroupLabelClass}>{strings.camera.chooseGroup}</p>
        {@render choice(
          voice.cameraDeviceId === null || !voice.cameraDevices.some((device) => device.deviceId === voice.cameraDeviceId),
          strings.camera.defaultCamera,
          voice.cameraDevices.length === 0 ? strings.camera.namesHidden : "",
          () => chooseCamera(null),
        )}
        {#each voice.cameraDevices as device (device.deviceId)}
          {@render choice(device.deviceId === voice.cameraDeviceId, device.label, "", () => chooseCamera(device.deviceId))}
        {/each}
      </div>
    </ContextMenu>
  {/if}
  {#if isSoundHelpOpen}
    <LazyComponent load={() => import("./ScreenSoundHelpDialog.svelte")} onclose={() => (isSoundHelpOpen = false)}>
      {#snippet children({ default: ScreenSoundHelpDialog })}
        <ScreenSoundHelpDialog onclose={() => (isSoundHelpOpen = false)} />
      {/snippet}
    </LazyComponent>
  {/if}
</div>

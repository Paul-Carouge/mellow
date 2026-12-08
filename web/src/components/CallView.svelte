<script lang="ts">
  import { onMount, tick, untrack } from "svelte";

  import { strings } from "../i18n";
  import type { MellowClient } from "../lib/client.svelte";
  import type { PublicUser, Snowflake } from "../lib/protocol";
  import { prepareChimeSound } from "./chime-sound";
  import Avatar from "./Avatar.svelte";
  import Button from "./Button.svelte";
  import CallTile from "./CallTile.svelte";
  import {
    type CallLayout,
    type CallPerson,
    arrangeCallTiles,
    cardGridShapeFor,
    featuredPersonOf,
    formatCallDuration,
    nextSpeaker,
    watchedCamerasOf,
  } from "./call-view";
  import { callPersonOf, ringingNames } from "./calls-view";
  import { displayName } from "./format";
  import GroupAvatar from "./GroupAvatar.svelte";
  import { conversationDisplayName, isGroupConversation, otherParticipants } from "./group-conversations";
  import Icon, { type IconName } from "./Icon.svelte";
  import IconButton from "./IconButton.svelte";
  import { playInterfaceSound } from "./interface-sounds.svelte";
  import { lengthTokenInPixels } from "./tokens";

  // The call view (ADR-0035, docs/design/web-cameras.md, the owner's keepsake-photo mockup of
  // 2026-12-07), in the conversation sheet's place like the stream view, the chat kept underneath:
  // a head of pills (the place with its live dot, the call's length, then the layout and Back to
  // the chat), a dark stage under a faint sky of stars with one card per person (nine at most, the
  // others as avatars under them), and a floating dock of round keys closed by "Hang up". The grid
  // is the default; the speaker view puts one person large, the one picked or else whoever talks,
  // over a strip of the others. Alone, one large card says so and offers to invite someone. A
  // shared screen is a card too; opening it watches it in the stream view. Esc goes back to the
  // chat. A private call (ADR-0062) is the same view for a conversation: its name and the phone in
  // the head, and while the others are rung, their faces and "Ça sonne chez Ada…" on the stage.
  interface Props {
    client: MellowClient;
    /** Phones: the navigator is a drawer, opened from the header as in the chat. */
    hasNavigationDrawer: boolean;
    onopennavigation: () => void;
    /** The invite flow that fits the call (the server's invite dialog, a group's "Add friends"); `null` when none does. */
    oninvite: (() => void) | null;
    onopenvoicesettings: () => void;
  }

  /** The call's length moves on once a second, while the page shows. */
  const CALL_LENGTH_TICK_MILLISECONDS = 1000;

  let { client, hasNavigationDrawer, onopennavigation, oninvite, onopenvoicesettings }: Props = $props();

  let view = $state<HTMLElement | null>(null);
  let layout = $state<CallLayout>("grid");
  let pickedUserId = $state<Snowflake | null>(null);
  let speakerUserId = $state<Snowflake | null>(null);
  let gridWidth = $state(0);
  let gridHeight = $state(0);
  let featuredWidth = $state(0);
  let featuredHeight = $state(0);
  let now = $state(performance.now());
  let aloneWordsHeight = $state(0);

  const voice = $derived(client.voice);
  const place = $derived(client.voiceChannel);
  const conversation = $derived(place ? null : client.callConversation);
  const ownUserId = $derived(client.user?.id ?? null);
  const placeName = $derived(
    place ? place.channel.name : conversation ? conversationDisplayName(conversation, ownUserId) : strings.voice.voiceChannel,
  );
  const call = $derived(conversation ? (client.callsByChannelId.get(conversation.id) ?? null) : null);
  const isRinging = $derived(conversation !== null && client.callPhaseOf(conversation.id) === "outgoing");
  /** What tiles need of a voice state, from a voice channel or from a call's participants. */
  const states = $derived.by(() => {
    if (place) {
      return client.voiceParticipants(place.channel.id);
    }
    return (call?.participants ?? []).map((participant) => ({ ...participant, suppressed: false }));
  });
  const ownVideo = $derived(voice.isSharingScreen ? "screen" : voice.isCameraOn || voice.isCameraStarting ? "camera" : null);
  const people = $derived.by((): CallPerson[] => {
    const listed = states.map(
      (state): CallPerson => ({
        userId: state.user_id,
        video: state.user_id === ownUserId ? ownVideo : state.self_stream === true ? "screen" : state.self_video === true ? "camera" : null,
      }),
    );
    // Your own state comes back from the instance a moment after joining: you are in the call already.
    return ownUserId === null || listed.some((person) => person.userId === ownUserId) ? listed : [...listed, { userId: ownUserId, video: ownVideo }];
  });
  const presentUserIds = $derived(people.map((person) => person.userId));

  // Whoever talks last stays large through silences; it is history, not a derivation of now.
  $effect(() => {
    const next = nextSpeaker(untrack(() => speakerUserId), client.speakingUserIds, ownUserId, presentUserIds);
    if (next !== untrack(() => speakerUserId)) {
      speakerUserId = next;
    }
  });

  const featuredUserId = $derived(layout === "speaker" ? featuredPersonOf(people, pickedUserId, speakerUserId, ownUserId) : null);
  const arrangement = $derived(arrangeCallTiles(people, featuredUserId));
  const tiles = $derived(arrangement.tiles);
  const stripTiles = $derived(layout === "speaker" ? tiles.slice(1) : []);
  const isAlone = $derived(!isRinging && people.length === 1);
  const cardChrome = $derived(cardChromeSize());
  const gridShape = $derived(cardGridShapeFor(tiles.length, gridWidth, gridHeight, tileGap(), cardChrome));
  const featuredTileWidth = $derived(cardGridShapeFor(1, featuredWidth, featuredHeight, 0, cardChrome).tileWidth);
  /** Alone: the card takes what the words and the invitation under it leave. */
  const soloTileWidth = $derived(
    Math.min(cardGridShapeFor(1, gridWidth, gridHeight - aloneWordsHeight - aloneGap(), 0, cardChrome).tileWidth, soloCardMaximumWidth()),
  );
  const callLength = $derived(voice.joinedAt === null ? null : formatCallDuration(now - voice.joinedAt));

  // The clock reads the monotonic time once a second, only while the page is visible.
  $effect(() => {
    if (voice.joinedAt === null) {
      return;
    }
    let timer: ReturnType<typeof setInterval> | undefined;
    const follow = () => {
      clearInterval(timer);
      timer = undefined;
      if (document.visibilityState === "visible") {
        now = performance.now();
        timer = setInterval(() => (now = performance.now()), CALL_LENGTH_TICK_MILLISECONDS);
      }
    };
    follow();
    document.addEventListener("visibilitychange", follow);
    return () => {
      clearInterval(timer);
      document.removeEventListener("visibilitychange", follow);
    };
  });

  // The pictures shown, and how large (the session sends a list only when it changes).
  $effect(() => {
    const watched = watchedCamerasOf(tiles, layout, ownUserId);
    untrack(() => voice.watchCameras(watched));
  });

  function tileGap(): number {
    return typeof document === "undefined" ? 0 : lengthTokenInPixels("component-call-view-tile-gap");
  }

  /** A card's frame around its 16:9 picture: the padding on both sides, and above with the caption and the lip under. */
  function cardChromeSize(): { width: number; height: number } {
    if (typeof document === "undefined") {
      return { width: 0, height: 0 };
    }
    const padding = lengthTokenInPixels("component-call-view-card-padding");
    return {
      width: 2 * padding,
      height:
        padding + lengthTokenInPixels("component-call-view-caption-min-height") + lengthTokenInPixels("component-call-view-card-lip-height"),
    };
  }

  function aloneGap(): number {
    return typeof document === "undefined" ? 0 : lengthTokenInPixels("component-call-view-alone-gap");
  }

  function soloCardMaximumWidth(): number {
    return typeof document === "undefined" ? 0 : lengthTokenInPixels("component-call-view-solo-card-max-width");
  }

  function personOf(userId: Snowflake): Pick<PublicUser, "id" | "display_name" | "username" | "avatar"> {
    if (conversation) {
      return userId === ownUserId && client.user ? client.user : callPersonOf(conversation, userId);
    }
    const guildId = place?.guild.id;
    const member = guildId ? client.membersByGuild.get(guildId)?.find((candidate) => candidate.user.id === userId) : undefined;
    if (member) {
      return member.user;
    }
    return userId === ownUserId && client.user ? client.user : { id: userId, username: userId, display_name: strings.voice.someone };
  }

  function isSpeaking(userId: Snowflake): boolean {
    return client.speakingUserIds.has(userId) || (userId === ownUserId && voice.isSelfSpeaking);
  }

  /** Their camera or screen comes in a codec this browser does not decode (ADR-0052): the instance sends it no picture. */
  function isUndecodable(person: CallPerson): boolean {
    const state = states.find((candidate) => candidate.user_id === person.userId);
    return person.video !== null && person.userId !== ownUserId && !voice.canShowVideoIn(state?.video_codec);
  }

  function isSoundOff(userId: Snowflake): boolean {
    if (userId === ownUserId) {
      return voice.toggles.isDeafened;
    }
    return states.find((candidate) => candidate.user_id === userId)?.self_deaf === true;
  }

  function isMicrophoneOff(userId: Snowflake): boolean {
    if (userId === ownUserId) {
      return voice.isMicrophoneMuted;
    }
    const state = states.find((candidate) => candidate.user_id === userId);
    return state !== undefined && (state.self_mute || state.suppressed);
  }

  function actionOf(person: CallPerson) {
    const name = displayName(personOf(person.userId));
    if (person.video === "screen" && person.userId !== ownUserId) {
      return { label: strings.screenShare.watch(name), isPressed: undefined, onclick: () => voice.watchStream(person.userId) };
    }
    const isPicked = layout === "speaker" && pickedUserId === person.userId;
    const label = strings.call.feature(person.userId === ownUserId ? strings.call.you(name) : name);
    return {
      label,
      isPressed: isPicked,
      onclick: async () => {
        if (isPicked) {
          pickedUserId = null;
        } else {
          layout = "speaker";
          pickedUserId = person.userId;
        }
        // The tile may move (to the large place, or back to the strip): focus follows it instead of falling to the page.
        await tick();
        view?.querySelector<HTMLButtonElement>(`[data-call-tile="${person.userId}"] button`)?.focus();
      },
    };
  }

  function chooseLayout(chosen: CallLayout) {
    layout = chosen;
    if (chosen === "grid") {
      pickedUserId = null;
    }
  }

  onMount(() => {
    // Opened from a click (a channel row, the camera button): focus follows, and goes back there.
    const opener = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    const element = view;
    element?.focus();
    return () => {
      voice.watchCameras([]);
      const focused = document.activeElement;
      if ((focused === document.body || (element?.contains(focused) ?? false)) && opener?.isConnected) {
        opener.focus();
      }
    };
  });

  /** Only while focus is in the view, so Esc keeps its meaning everywhere else (drawers, menus). */
  function closeOnEscape(event: KeyboardEvent) {
    const isInView = event.target instanceof Node && view?.contains(event.target) === true;
    if (event.key === "Escape" && isInView && !event.defaultPrevented) {
      event.preventDefault();
      voice.closeCallView();
    }
  }

  function toggleMicrophone() {
    void prepareChimeSound();
    void voice.toggleMicrophone();
  }

  const headerButtonClass =
    "size-(--mw-component-chat-header-button-size) text-(--mw-component-chat-header-icon) hover:bg-state-hover hover:text-text-normal";
  const chipClass =
    "call-chip inline-flex min-h-(--mw-component-call-view-chip-height) min-w-0 items-center gap-(--mw-component-call-view-chip-gap) rounded-full bg-(--mw-component-call-view-chip-background) ps-(--mw-component-call-view-chip-padding-start) pe-(--mw-component-call-view-chip-padding-end) type-button text-(--mw-component-call-view-chip-text)";

  /** A round key of the dock: at rest, on (apricot wash) or off (soft red). */
  interface DockKey {
    id: string;
    icon: IconName;
    label: string;
    title?: string;
    tone: "rest" | "on" | "off";
    isPressed?: boolean;
    isBusy?: boolean;
    keyShortcuts?: string;
    onclick: () => void;
  }
</script>

<svelte:window onkeydown={closeOnEscape} />

{#snippet tile(person: CallPerson, isSmall: boolean, isInStrip = false)}
  {@const isOwn = person.userId === ownUserId}
  <CallTile
    person={personOf(person.userId)}
    video={person.video}
    track={isOwn ? (voice.isSharingScreen ? undefined : (voice.cameraTrack ?? undefined)) : voice.videoTracks.get(person.userId)}
    {isOwn}
    isMirrored={isOwn && !voice.isSharingScreen}
    isSpeaking={isSpeaking(person.userId)}
    isMicrophoneOff={isMicrophoneOff(person.userId)}
    isSoundOff={isSoundOff(person.userId)}
    isPaused={!isOwn && voice.pausedVideoUserIds.has(person.userId)}
    sentence={isOwn && voice.isCameraStarting ? strings.call.startingCamera : isUndecodable(person) ? strings.call.undecodable : ""}
    {isSmall}
    {isInStrip}
    action={actionOf(person)}
  />
{/snippet}

{#snippet dockKey(key: DockKey)}
  <button
    type="button"
    data-call-key={key.id}
    aria-label={key.label}
    title={key.title ?? key.label}
    aria-pressed={key.isPressed}
    aria-busy={key.isBusy}
    aria-keyshortcuts={key.keyShortcuts}
    class={["call-key grid place-items-center rounded-full focus-visible:focus-ring", `is-${key.tone}`]}
    onclick={() => {
      playInterfaceSound("press");
      key.onclick();
    }}
  >
    <Icon name={key.icon} class="size-(--mw-component-call-view-control-icon-size)" />
  </button>
{/snippet}

<section
  bind:this={view}
  tabindex="-1"
  aria-label={conversation ? strings.calls.callWith(placeName) : strings.call.viewOf(placeName)}
  class={[
    // Over the conversation underneath, whose unread bar and call banner float at z-10.
    "absolute inset-0 z-20 flex min-w-0 flex-col overflow-hidden bg-(--mw-component-call-view-background) outline-none",
    !hasNavigationDrawer && "rounded-(--mw-component-sheet-radius)",
  ]}
>
  <header
    class="flex min-h-(--mw-component-chat-header-height) shrink-0 items-center gap-(--mw-component-call-view-head-gap) py-(--mw-component-call-view-head-padding-block) ps-(--mw-component-chat-header-padding-inline) pe-xs"
  >
    {#if hasNavigationDrawer}
      <IconButton
        icon="list"
        label={strings.chat.openNavigation}
        class={headerButtonClass}
        iconClass="size-(--mw-component-chat-header-icon-size)"
        onclick={onopennavigation}
      />
    {/if}
    <!-- The pills wrap among themselves, so the actions keep their place at the end of the line. -->
    <div class="flex min-w-0 flex-1 flex-wrap items-center gap-(--mw-component-call-view-head-gap)">
    <h1 class={chipClass}>
      <span aria-hidden="true" class="call-live-dot shrink-0 rounded-full"></span>
      <Icon name={conversation ? "phone-call" : "speaker-high"} class="size-(--mw-component-call-view-chip-icon-size) shrink-0" />
      <span class="min-w-0 break-words">{placeName}</span>
    </h1>
    {#if callLength !== null}
      <p class="{chipClass} tabular-nums">
        <Icon name="clock" class="size-(--mw-component-call-view-chip-icon-size) shrink-0" />
        <span aria-hidden="true">{callLength}</span>
        <span class="sr-only">{strings.call.length(callLength)}</span>
      </p>
    {/if}
    </div>
    <!-- Two toggles, the one in use pressed; their names say the layout, the icons draw it. -->
    <!-- Nothing to lay out while the others are rung. -->
    <div role="group" aria-label={strings.call.layout} class={["flex shrink-0 gap-3xs", isRinging && "hidden"]}>
      <IconButton
        icon="squares-four"
        label={strings.call.grid}
        aria-pressed={layout === "grid"}
        class="{headerButtonClass} {layout === 'grid' ? 'bg-(--mw-component-call-view-layout-background-selected) text-text-heading' : ''}"
        iconClass="size-(--mw-component-chat-header-icon-size)"
        onclick={() => chooseLayout("grid")}
      />
      <IconButton
        icon="user-focus"
        label={strings.call.speaker}
        aria-pressed={layout === "speaker"}
        class="{headerButtonClass} {layout === 'speaker' ? 'bg-(--mw-component-call-view-layout-background-selected) text-text-heading' : ''}"
        iconClass="size-(--mw-component-chat-header-icon-size)"
        onclick={() => chooseLayout("speaker")}
      />
    </div>
    <IconButton
      icon="x"
      isClose
      label={strings.call.close}
      aria-keyshortcuts="Escape"
      class={headerButtonClass}
      iconClass="size-(--mw-component-chat-header-icon-size)"
      onclick={() => voice.closeCallView()}
    />
  </header>
  <div
    class="call-stage relative isolate mx-(--mw-component-call-view-stage-inset) flex min-h-0 flex-1 flex-col gap-(--mw-component-call-view-tile-gap) overflow-hidden rounded-(--mw-component-call-view-stage-radius) bg-(--mw-component-call-view-stage) p-(--mw-component-call-view-stage-padding)"
  >
    {#if isRinging && call && conversation}
      <!-- Ringing: the faces of those being called, still (only Melli loops), and the words. -->
      <div class="flex min-h-0 flex-1 flex-col items-center justify-center gap-md text-center text-(--mw-component-call-view-tile-text)">
        {#if isGroupConversation(conversation)}
          <GroupAvatar
            people={otherParticipants(conversation, ownUserId)}
            sizeToken="--mw-component-call-view-avatar-size-large"
            ringColorToken="--mw-component-call-view-stage"
          />
        {:else}
          {@const callee = otherParticipants(conversation, ownUserId)[0]}
          {#if callee}
            <Avatar user={callee} sizeToken="--mw-component-call-view-avatar-size-large" animation="always" />
          {/if}
        {/if}
        <p role="status" class="max-w-full px-md type-heading-md break-words">{strings.calls.ringing(ringingNames(call, conversation))}</p>
      </div>
    {:else if isAlone && tiles[0]}
      <!-- Alone: one large card, then the words and, where a flow fits the call, an invitation. -->
      <div
        bind:clientWidth={gridWidth}
        bind:clientHeight={gridHeight}
        class="flex min-h-0 flex-1 flex-col items-center justify-center-safe gap-(--mw-component-call-view-alone-gap) overflow-y-auto pb-(--mw-component-call-view-card-lip-height)"
      >
        <ul aria-label={strings.voice.participantsIn(placeName)} class="flex w-full shrink-0 justify-center">
          <li style:width="{soloTileWidth}px">{@render tile(tiles[0], false)}</li>
        </ul>
        <div bind:clientHeight={aloneWordsHeight} class="flex max-w-full shrink-0 flex-col items-center gap-(--mw-component-call-view-alone-gap)">
          <p class="text-center type-body text-(--mw-component-call-view-alone-text)">{strings.call.alone}</p>
          {#if oninvite}
            <Button variant="primary" icon="user-plus" aria-haspopup="dialog" onclick={oninvite}>{strings.call.invite}</Button>
          {/if}
        </div>
      </div>
    {:else if layout === "grid"}
      <ul
        bind:clientWidth={gridWidth}
        bind:clientHeight={gridHeight}
        aria-label={strings.voice.participantsIn(placeName)}
        class="flex min-h-0 flex-1 flex-wrap content-center justify-center gap-(--mw-component-call-view-tile-gap) overflow-y-auto pb-(--mw-component-call-view-card-lip-height)"
      >
        <!-- Rows of the computed width, the last one centred as on Discord. -->
        {#each tiles as person (person.userId)}
          <li style:width="{gridShape.tileWidth}px">{@render tile(person, tiles.length > 4)}</li>
        {/each}
      </ul>
    {:else}
      {@const featured = tiles[0]}
      {#if featured}
        <div
          bind:clientWidth={featuredWidth}
          bind:clientHeight={featuredHeight}
          class="flex min-h-0 flex-1 items-center justify-center pb-(--mw-component-call-view-card-lip-height)"
        >
          <div style:width="{featuredTileWidth}px">{@render tile(featured, false)}</div>
        </div>
      {/if}
      {#if stripTiles.length > 0}
        <ul
          aria-label={strings.voice.participantsIn(placeName)}
          class="flex shrink-0 items-start justify-center-safe gap-(--mw-component-call-view-tile-gap) overflow-x-auto pb-(--mw-component-call-view-card-lip-height)"
        >
          {#each stripTiles as person (person.userId)}
            <li class="w-(--call-strip-card-width) shrink-0">{@render tile(person, true, true)}</li>
          {/each}
        </ul>
      {/if}
    {/if}
    {#if arrangement.overflow.length > 0}
      <!-- Past nine tiles (ADR-0035), the others as avatars, their names in tooltips and for screen readers. -->
      <ul
        aria-label={strings.call.overflow(arrangement.overflow.length)}
        class="flex shrink-0 flex-wrap items-center justify-center gap-xs text-(--mw-component-call-view-tile-text)"
      >
        {#each arrangement.overflow as person (person.userId)}
          {@const shown = personOf(person.userId)}
          <li class={["call-overflow-avatar rounded-full", isSpeaking(person.userId) && "is-speaking"]} title={displayName(shown)}>
            <Avatar user={shown} sizeToken="--mw-component-call-view-overflow-avatar-size" />
            <span class="sr-only">{displayName(shown)}</span>
          </li>
        {/each}
      </ul>
    {/if}
  </div>
  <!-- The call's own controls, so a phone needs no drawer to mute or turn the camera on: a floating pill of round keys. -->
  <div
    role="group"
    aria-label={strings.call.controls}
    class="call-dock mx-auto my-(--mw-component-call-view-dock-margin-block) flex max-w-[calc(100%-2*var(--mw-component-call-view-stage-inset))] shrink-0 flex-wrap items-center justify-center gap-(--call-key-gap) rounded-full bg-(--mw-component-call-view-dock-background) p-(--mw-component-call-view-dock-padding)"
  >
    {@render dockKey({
      id: "microphone",
      icon: voice.isMicrophoneMuted ? "microphone-slash" : "microphone",
      label: strings.userCard.muteMicrophone,
      title: voice.isMicrophoneMuted ? strings.userCard.unmuteMicrophone : strings.userCard.muteMicrophone,
      tone: voice.isMicrophoneMuted ? "off" : "rest",
      isPressed: voice.isMicrophoneMuted,
      keyShortcuts: "Control+Shift+M",
      onclick: toggleMicrophone,
    })}
    {#if voice.canUseCamera || voice.isCameraOn}
      {@const isCameraOn = voice.isCameraOn || voice.isCameraStarting}
      {@render dockKey({
        id: "camera",
        icon: isCameraOn ? "video-camera" : "video-camera-slash",
        label: voice.isCameraStarting ? strings.camera.starting : voice.isCameraOn ? strings.camera.turnOff : strings.camera.turnOn,
        tone: isCameraOn ? "on" : "off",
        isBusy: voice.isCameraStarting,
        onclick: () => (isCameraOn ? voice.stopCamera() : void voice.startCamera()),
      })}
    {/if}
    {#if voice.canShareScreen || voice.isSharingScreen}
      {@render dockKey({
        id: "screen",
        icon: "monitor-arrow-up",
        label: voice.isSharingScreen ? strings.screenShare.stop : strings.call.shareScreen,
        tone: voice.isSharingScreen ? "on" : "rest",
        onclick: () => (voice.isSharingScreen ? voice.stopScreenShare() : void voice.startScreenShare()),
      })}
    {/if}
    <span aria-hidden="true" class="call-dock-divider"></span>
    {@render dockKey({ id: "settings", icon: "gear-six", label: strings.call.voiceSettings, tone: "rest", onclick: onopenvoicesettings })}
    <button
      type="button"
      class="call-key call-hang-up inline-flex items-center gap-(--mw-component-call-view-hang-up-gap) rounded-full ps-(--mw-component-call-view-hang-up-padding-start) pe-(--call-hang-up-padding-end) type-button focus-visible:focus-ring"
      onclick={() => {
        playInterfaceSound("press");
        voice.leave();
      }}
    >
      <Icon name="phone-disconnect" class="size-(--mw-component-call-view-control-icon-size) shrink-0" />
      <span>{strings.calls.hangUp}</span>
    </button>
  </div>
</section>

<style>
  /* A very faint sky of stars behind the cards, drawn as a mask so its colour is a token. */
  .call-stage::before {
    content: "";
    position: absolute;
    inset: 0;
    z-index: -1;
    pointer-events: none;
    background-color: var(--mw-component-call-view-stars);
    opacity: var(--mw-component-call-view-stars-opacity);
    mask: url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' width='120' height='120'%3E%3Cpath d='M20 10l2.4 5 5.4.8-3.9 3.8.9 5.4L20 22.5 15.2 25l.9-5.4-3.9-3.8 5.4-.8z'/%3E%3Cpath d='M86 62l1.6 3.3 3.6.5-2.6 2.5.6 3.6-3.2-1.7-3.2 1.7.6-3.6-2.6-2.5 3.6-.5z'/%3E%3Ccircle cx='60' cy='100' r='1.6'/%3E%3Ccircle cx='104' cy='18' r='1.2'/%3E%3C/svg%3E")
      0 0 / var(--mw-component-call-view-stars-tile-size) var(--mw-component-call-view-stars-tile-size) repeat;
  }
  .call-stage {
    --call-strip-card-width: calc(
      (
          var(--mw-component-call-view-strip-tile-height) - var(--mw-component-call-view-card-padding) -
            var(--mw-component-call-view-caption-min-height)
        ) *
        16 / 9 + 2 * var(--mw-component-call-view-card-padding)
    );
  }

  /* The head's pills and the dock stand on a lip. */
  .call-chip {
    box-shadow: 0 var(--mw-component-call-view-chip-lip-height) 0 0 var(--mw-component-call-view-chip-lip);
  }
  .call-live-dot {
    width: var(--mw-component-call-view-live-dot-size);
    height: var(--mw-component-call-view-live-dot-size);
    background-color: var(--mw-component-call-view-live-dot);
    box-shadow: 0 0 0 var(--mw-component-call-view-live-halo-width) var(--mw-component-call-view-live-halo);
  }
  .call-dock {
    --call-key-size: var(--mw-component-call-view-control-size);
    --call-key-gap: var(--mw-component-call-view-control-gap);
    --call-hang-up-padding-end: var(--mw-component-call-view-hang-up-padding-end);
    box-shadow: 0 var(--mw-component-call-view-dock-lip-height) 0 0 var(--mw-component-call-view-chip-lip);
  }
  /* A phone: smaller keys and gaps, so the dock holds on one line. */
  @media (width < 40rem) {
    .call-dock {
      --call-key-size: var(--mw-component-call-view-control-size-narrow);
      --call-key-gap: var(--mw-component-call-view-control-gap-narrow);
      --call-hang-up-padding-end: var(--mw-component-call-view-hang-up-padding-end-narrow);
    }
  }
  .call-dock-divider {
    width: var(--mw-component-call-view-divider-width);
    height: var(--mw-component-call-view-divider-height);
    border-radius: var(--mw-component-call-view-divider-width);
    background-color: var(--mw-component-call-view-divider);
  }

  /* Round keys on their lip; pressed, they sink onto it. */
  .call-key {
    --call-key-background: var(--mw-component-call-view-control-background);
    --call-key-background-hover: var(--mw-component-call-view-control-background-hover);
    --call-key-text: var(--mw-component-call-view-control-text);
    --call-key-text-hover: var(--mw-component-call-view-control-text-hover);
    --call-key-lip: var(--mw-component-call-view-control-lip);
    min-width: var(--call-key-size);
    height: var(--call-key-size);
    background-color: var(--call-key-background);
    color: var(--call-key-text);
    box-shadow: 0 var(--mw-component-call-view-control-lip-height) 0 0 var(--call-key-lip);
    transition-property: color, background-color, transform, box-shadow;
    transition-duration: var(--mw-motion-duration-fast);
    transition-timing-function: var(--mw-motion-easing-standard);
  }
  .call-key.is-on {
    --call-key-background: var(--mw-component-call-view-control-background-active);
    --call-key-background-hover: var(--mw-component-call-view-control-background-active-hover);
    --call-key-text: var(--mw-component-call-view-control-text-active);
    --call-key-text-hover: var(--mw-component-call-view-control-text-active-hover);
  }
  .call-key.is-off {
    --call-key-background: var(--mw-component-call-view-control-off-background);
    --call-key-background-hover: var(--mw-component-call-view-control-off-background-hover);
    --call-key-text: var(--mw-component-call-view-control-off-text);
    --call-key-text-hover: var(--mw-component-call-view-control-off-text);
    --call-key-lip: var(--mw-component-call-view-control-off-lip);
  }
  .call-hang-up {
    --call-key-background: var(--mw-component-call-view-hang-up-background);
    --call-key-background-hover: var(--mw-component-call-view-hang-up-background-hover);
    --call-key-text: var(--mw-component-call-view-hang-up-text);
    --call-key-text-hover: var(--mw-component-call-view-hang-up-text);
    --call-key-lip: var(--mw-component-call-view-hang-up-lip);
  }
  .call-key:hover {
    background-color: var(--call-key-background-hover);
    color: var(--call-key-text-hover);
  }
  .call-key:active {
    transform: translateY(
      calc(var(--mw-component-call-view-control-lip-height) - var(--mw-component-call-view-control-lip-height-pressed))
    );
    box-shadow: 0 var(--mw-component-call-view-control-lip-height-pressed) 0 0 var(--call-key-lip);
  }
  @media (prefers-reduced-motion: reduce) {
    .call-key:active {
      transform: none;
    }
  }

  /* The same lamp as in the navigator, cut from the stage. */
  .call-overflow-avatar {
    display: inline-flex;
    box-shadow:
      0 0 0 var(--mw-component-voice-participant-speaking-ring-gap) transparent,
      0 0 0 calc(var(--mw-component-voice-participant-speaking-ring-gap) + var(--mw-component-call-view-speaking-ring-width)) transparent;
    transition: box-shadow var(--mw-motion-duration-fast) var(--mw-motion-easing-standard);
  }
  .call-overflow-avatar.is-speaking {
    box-shadow:
      0 0 0 var(--mw-component-voice-participant-speaking-ring-gap) var(--mw-component-call-view-stage),
      0 0 0 calc(var(--mw-component-voice-participant-speaking-ring-gap) + var(--mw-component-call-view-speaking-ring-width)) var(--mw-component-call-view-speaking-ring);
  }
</style>

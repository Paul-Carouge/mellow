<script lang="ts">
  import { strings } from "../i18n";
  import type { PublicUser } from "../lib/protocol";
  import Avatar from "./Avatar.svelte";
  import type { CallVideo } from "./call-view";
  import { avatarTintToken, displayName } from "./format";
  import Icon, { type IconName } from "./Icon.svelte";
  import { LIVE_BADGE_CLASS } from "./live-badge";

  // One person in the call view (docs/design/web-cameras.md, the owner's keepsake-photo mockup of
  // 2026-12-07): a card standing on its lip, holding their picture in a rounded frame (a camera
  // cropped to fill, a screen letterboxed), else their avatar on a veil of their avatar tint, with
  // a sentence while your camera starts or the instance paused their picture; under it, a caption
  // with their name and their state pills. Whoever talks gets an apricot ring around the avatar
  // and an apricot outline, whose light breathes slowly (held still under reduced motion). The
  // whole card is one toggle: put them forward in the speaker view (or, for a screen, watch it large).
  interface Props {
    person: Pick<PublicUser, "id" | "display_name" | "username" | "avatar">;
    video: CallVideo;
    track: MediaStreamTrack | undefined;
    /** Your own camera: mirrored, as a mirror shows you. */
    isOwn: boolean;
    /** Your own camera, shown as in a mirror; never your shared screen. */
    isMirrored: boolean;
    isSpeaking: boolean;
    isMicrophoneOff: boolean;
    isSoundOff: boolean;
    /** Paused by the instance for this connection (`VOICE_VIDEO_PAUSED`). */
    isPaused: boolean;
    /** Said on the picture while no picture shows, e.g. your camera starting. */
    sentence: string;
    /** Five cards or more, and the speaker view's strip: a smaller avatar, and pills as icons alone (their words stay for screen readers). */
    isSmall: boolean;
    /** The speaker view's strip: too short for a sentence, so a paused picture is a pill. */
    isInStrip: boolean;
    /** The toggle's name, and whether it is on; `null` when the card does nothing. */
    action: { label: string; isPressed: boolean | undefined; onclick: () => void } | null;
  }

  let {
    person,
    video,
    track,
    isOwn,
    isMirrored,
    isSpeaking,
    isMicrophoneOff,
    isSoundOff,
    isPaused,
    sentence,
    isSmall,
    isInStrip,
    action,
  }: Props = $props();

  let hasPicture = $state(false);
  const name = $derived(displayName(person));
  const shownName = $derived(isOwn ? strings.call.you(name) : name);
  const isPictureShown = $derived(track !== undefined && hasPicture && !isPaused);
  const stageSentence = $derived(isPaused ? strings.call.paused : sentence);
  const tint = $derived(avatarTintToken(person.id));
  const pills = $derived(
    (
      [
        isSoundOff && { icon: "speaker-slash", words: strings.voice.soundOff },
        isMicrophoneOff && !isSoundOff && { icon: "microphone-slash", words: strings.voice.microphoneOff },
        video === "camera" && { icon: "video-camera", words: strings.camera.cameraOn },
        video === "screen" && { icon: "monitor-arrow-up", words: strings.screenShare.sharesScreen },
        isPaused && { icon: "wifi-slash", words: strings.call.paused },
      ] satisfies (false | { icon: IconName; words: string })[]
    ).filter((pill) => pill !== false),
  );

  /** Plays `track`, and lets it go when it changes or the card goes. */
  function playTrack(element: HTMLVideoElement) {
    if (track === undefined) {
      return;
    }
    hasPicture = false;
    element.srcObject = new MediaStream([track]);
    return () => {
      element.srcObject = null;
    };
  }
</script>

<div
  data-call-tile={person.id}
  class={[
    "call-card relative flex w-full flex-col rounded-(--mw-component-call-view-tile-radius) bg-(--mw-component-call-view-tile-background) px-(--mw-component-call-view-card-padding) pt-(--mw-component-call-view-card-padding) text-(--mw-component-call-view-tile-text)",
    isSpeaking && "is-speaking",
  ]}
>
  <div
    class="relative aspect-video w-full shrink-0 overflow-hidden rounded-(--mw-component-call-view-shot-radius) bg-(--mw-component-call-view-shot-background)"
    style:background-image={isPictureShown
      ? undefined
      : `linear-gradient(160deg, color-mix(in srgb, var(${tint}) calc(var(--mw-component-call-view-shot-veil-start) * 100%), transparent), color-mix(in srgb, var(${tint}) calc(var(--mw-component-call-view-shot-veil-end) * 100%), transparent))`}
  >
    {#if track !== undefined}
      <!-- Muted: voices play through the session. The card's toggle carries the name. -->
      <video
        {@attach playTrack}
        autoplay
        playsinline
        muted
        aria-hidden="true"
        width="1280"
        height="720"
        class={[
          "absolute inset-0 size-full",
          video === "screen" ? "object-contain" : "object-cover",
          isMirrored && "-scale-x-100",
          !isPictureShown && "invisible",
        ]}
        onloadeddata={() => (hasPicture = true)}
      ></video>
    {/if}
    {#if !isPictureShown}
      <div class="absolute inset-0 flex flex-col items-center justify-center gap-xs p-xs text-center">
        <span class="call-face inline-flex rounded-full">
          <Avatar
            user={person}
            sizeToken={isSmall ? "--mw-component-call-view-avatar-size-small" : "--mw-component-call-view-avatar-size-large"}
          />
        </span>
        {#if stageSentence && !isInStrip}
          <p class="flex items-center gap-2xs type-body-sm">
            {#if isPaused}<Icon name="wifi-slash" class="size-(--mw-component-call-view-label-icon-size) shrink-0" />{/if}
            <span>{stageSentence}</span>
          </p>
        {/if}
      </div>
    {/if}
    {#if video === "screen"}
      <span aria-hidden="true" class="{LIVE_BADGE_CLASS} absolute start-xs top-xs">{strings.screenShare.live}</span>
    {/if}
  </div>
  <div
    aria-hidden="true"
    class="flex min-h-(--mw-component-call-view-caption-min-height) flex-wrap items-center justify-between gap-x-(--mw-component-call-view-caption-gap) gap-y-(--mw-component-call-view-pill-gap) px-(--mw-component-call-view-caption-padding-inline) py-(--mw-component-call-view-caption-padding-block)"
  >
    <span class="min-w-0 type-user-panel-name break-words">{shownName}</span>
    {#if pills.length > 0}
      <span class="flex flex-wrap gap-(--mw-component-call-view-pill-gap)">
        {#each pills as pill (pill.icon)}
          <span
            title={isSmall ? pill.words : undefined}
            class={[
              "inline-flex h-(--mw-component-call-view-pill-height) items-center justify-center gap-(--mw-component-call-view-pill-gap) rounded-full bg-(--mw-component-call-view-pill-background) type-badge whitespace-nowrap text-(--mw-component-call-view-pill-text)",
              isSmall ? "w-(--mw-component-call-view-pill-height)" : "px-(--mw-component-call-view-pill-padding-inline)",
            ]}
          >
            <Icon name={pill.icon} class="size-(--mw-component-call-view-pill-icon-size) shrink-0" />
            {#if !isSmall}<span>{pill.words}</span>{/if}
          </span>
        {/each}
      </span>
    {/if}
  </div>
  {#if action}
    <button
      type="button"
      aria-label={action.label}
      aria-pressed={action.isPressed}
      aria-describedby="call-tile-{person.id}-states"
      title={action.label}
      class="absolute inset-0 z-1 rounded-(--mw-component-call-view-tile-radius) focus-visible:focus-ring-inset"
      onclick={action.onclick}
    ></button>
  {/if}
  <span id="call-tile-{person.id}-states" class="sr-only">{[shownName, ...pills.map((pill) => pill.words)].join(", ")}</span>
</div>

<style>
  /* The card stands on its lip; whoever talks gets an apricot outline whose light breathes. */
  .call-card {
    box-shadow: 0 var(--mw-component-call-view-card-lip-height) 0 0 var(--mw-component-call-view-card-lip);
  }
  .call-card::after,
  .call-face::after {
    content: "";
    position: absolute;
    border-radius: inherit;
    pointer-events: none;
    opacity: 0;
    transition: opacity var(--mw-motion-duration-fast) var(--mw-motion-easing-standard);
  }
  .call-card::after {
    inset: 0;
    /* Inside the edge, so a scrolling grid never clips it. */
    box-shadow: inset 0 0 0 var(--mw-component-call-view-speaking-outline-width) var(--mw-component-call-view-speaking-ring);
  }
  /* The ring around the avatar, cut from the card's colour, and its soft light. */
  .call-face {
    position: relative;
    transition: box-shadow var(--mw-motion-duration-fast) var(--mw-motion-easing-standard);
  }
  .call-face::after {
    inset: 0;
    box-shadow: 0 0 var(--mw-component-call-view-speaking-glow-blur) var(--mw-component-call-view-speaking-glow-spread)
      var(--mw-component-call-view-speaking-glow);
  }
  .is-speaking .call-face {
    box-shadow:
      0 0 0 var(--mw-component-call-view-speaking-ring-gap) var(--mw-component-call-view-tile-background),
      0 0 0 calc(var(--mw-component-call-view-speaking-ring-gap) + var(--mw-component-call-view-speaking-ring-width))
        var(--mw-component-call-view-speaking-ring);
  }
  .is-speaking.call-card::after,
  .is-speaking .call-face::after {
    opacity: 1;
    animation: call-breath var(--mw-component-call-view-speaking-breath-duration) var(--mw-motion-easing-standard) infinite alternate;
  }
  @keyframes call-breath {
    from {
      opacity: 1;
    }
    to {
      opacity: var(--mw-component-call-view-speaking-breath-rest);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .is-speaking.call-card::after,
    .is-speaking .call-face::after {
      animation: none;
    }
  }
</style>

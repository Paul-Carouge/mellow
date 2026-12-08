<script lang="ts" module>
  import { lengthTokenInPixels, numberTokenValue } from "./tokens";

  // Read once: the bars' count and proportions are the same in both themes and at any zoom.
  let waveformTokens: { barCount: number; placeholderLevel: number; minimumBarRatio: number } | null = null;

  function waveformTokensOnce() {
    waveformTokens ??= {
      barCount: numberTokenValue("component-audio-player-wave-bar-count"),
      placeholderLevel: numberTokenValue("component-audio-player-wave-placeholder-level"),
      minimumBarRatio:
        lengthTokenInPixels("component-audio-player-wave-bar-min-height") / lengthTokenInPixels("component-audio-player-wave-height"),
    };
    return waveformTokens;
  }
</script>

<script lang="ts">
  import { formattingLocale, strings } from "../i18n";
  import { playAtRememberedVolume } from "../lib/media-volume";
  import { type Attachment, attachmentUrl } from "../lib/protocol";
  import { forgetMediaWhenItStops, pauseOtherMediaWhenOneStarts } from "./attachment-preview";
  import {
    nextPlaybackSpeed,
    placeholderPeaks,
    playbackFraction,
    playbackSpeedNumber,
    playedBarCount,
    seekFractionAfterKey,
  } from "./audio-player";
  import { readSoundShape, rememberSoundDuration, soundShapeOf } from "./audio-waveforms.svelte";
  import Icon from "./Icon.svelte";
  import { playInterfaceSound } from "./interface-sounds.svelte";
  import { MESSAGE_CARD_CHIP_CLASS } from "./message-card";
  import { clockDurationLabel, durationParts } from "./link-previews";

  // A sound attached to a message (DESIGN.md 5.4, "Sound player", owner's validated Soft Anime mockup
  // 3B): a raised card, its band with the file's whole name and the download key, a large apricot
  // play key and the sound's waveform as the seek bar in rounded bars, then the time, the size, the
  // speed and the volume in pills. The
  // shape shows once the sound played (read again and decoded, `audio-waveforms.svelte.ts`); until
  // then the line is flat. Nothing loads before play (`preload="none"`: each request decrypts the
  // whole file on the instance) and one sound plays at a time (ADR-0038).
  interface Props {
    attachment: Attachment;
    /** "51,9 Ko": always shown under the waveform, after the time once it is known. */
    sizeLabel: string;
    /** The browser cannot play this file: the list shows its download card instead. */
    onUnplayable: (hadFocus: boolean) => void;
  }

  let { attachment, sizeLabel, onUnplayable }: Props = $props();


  const { barCount, placeholderLevel, minimumBarRatio } = waveformTokensOnce();
  const percentFormat = new Intl.NumberFormat(formattingLocale, { style: "percent", maximumFractionDigits: 0 });

  let audio = $state<HTMLAudioElement | null>(null);
  let isPaused = $state(true);
  let currentSeconds = $state(0);
  let elementDuration = $state<number | undefined>(undefined);
  let speed = $state(1);
  let volume = $state(1);
  let isMuted = $state(false);
  let isWaiting = $state(false);
  let problem = $state<"offline" | "stopped" | null>(null);
  // Where a press on the waveform asked to start before the sound's length was known.
  let pendingFraction = $state<number | null>(null);

  const shape = $derived(soundShapeOf(attachment.id));
  const durationSeconds = $derived(
    elementDuration !== undefined && Number.isFinite(elementDuration) && elementDuration > 0
      ? elementDuration
      : (shape?.durationSeconds ?? null),
  );
  const fraction = $derived(pendingFraction ?? playbackFraction(currentSeconds, durationSeconds));
  const levels = $derived(shape?.peaks ?? placeholderPeaks(barCount, placeholderLevel));
  const playedBars = $derived(playedBarCount(fraction, barCount));
  const elapsedSeconds = $derived(durationSeconds === null ? currentSeconds : fraction * durationSeconds);

  function spokenTime(totalSeconds: number): string {
    const { hours, minutes, seconds } = durationParts(Math.floor(totalSeconds));
    return strings.linkPreviews.spokenDuration(hours, minutes, seconds) || strings.messages.zeroSeconds;
  }

  const positionText = $derived(
    durationSeconds === null
      ? spokenTime(elapsedSeconds)
      : strings.messages.soundPositionValue(spokenTime(elapsedSeconds), spokenTime(durationSeconds)),
  );

  function togglePlayback() {
    if (audio === null) {
      return;
    }
    if (!isPaused) {
      playInterfaceSound("press");
      audio.pause();
      return;
    }
    if (!navigator.onLine && audio.readyState < HTMLMediaElement.HAVE_FUTURE_DATA) {
      problem = "offline";
      return;
    }
    problem = null;
    playInterfaceSound("press");
    if (audio.error !== null) {
      // A lost connection leaves the element in error for good: only loading again retries. The
      // position comes back once the metadata is read again.
      pendingFraction = fraction;
      audio.load();
    }
    isWaiting = audio.readyState < HTMLMediaElement.HAVE_FUTURE_DATA;
    audio.play().catch((error: unknown) => {
      isWaiting = false;
      // A pause before the sound could start rejects the request; nothing went wrong.
      if (!(error instanceof DOMException && error.name === "AbortError")) {
        console.warn("couldn't play a sound", error);
      }
    });
  }

  // Unmounted while playing (scrolled out, edited away): the list must not keep a gone player as
  // the one to pause. An attachment's cleanup gets the element itself, which `bind:this` may
  // already have cleared when an `onDestroy` runs.
  function forgetWhenUnmounted(element: HTMLAudioElement) {
    return () => forgetMediaWhenItStops(element);
  }

  function seekTo(nextFraction: number) {
    if (audio !== null && durationSeconds !== null && elementDuration !== undefined && Number.isFinite(elementDuration)) {
      audio.currentTime = nextFraction * elementDuration;
      currentSeconds = audio.currentTime;
      pendingFraction = null;
    } else {
      pendingFraction = nextFraction;
    }
  }

  function seekWithKey(event: KeyboardEvent) {
    if (event.key === " ") {
      event.preventDefault();
      togglePlayback();
      return;
    }
    const nextFraction = seekFractionAfterKey(event.key, fraction, durationSeconds);
    if (nextFraction !== null) {
      event.preventDefault();
      seekTo(nextFraction);
    }
  }

  function applyMetadata() {
    if (audio === null) {
      return;
    }
    rememberSoundDuration(attachment.id, audio.duration);
    if (pendingFraction !== null && Number.isFinite(audio.duration)) {
      audio.currentTime = pendingFraction * audio.duration;
      pendingFraction = null;
    }
  }

  function stopAfterError() {
    isWaiting = false;
    if (audio?.error?.code === MediaError.MEDIA_ERR_NETWORK) {
      // A busy instance or a dropped connection: the player stays and play resumes.
      problem = "stopped";
      return;
    }
    // The player's card holds the focus while someone uses it.
    onUnplayable(audio?.parentElement?.contains(document.activeElement) ?? false);
  }
</script>

<div
  role="group"
  aria-label={strings.messages.audioPlayer(attachment.file_name)}
  class="sound-card w-full rounded-(--mw-component-message-card-radius) bg-(--mw-component-message-card-background)"
>
  <!-- The band: the notes, the file's whole name (the download link, wrapping, never cut) and the
       same download as a round key for the pointer. -->
  <div
    class="flex items-center gap-(--mw-component-audio-player-band-gap) rounded-t-(--mw-component-message-card-radius) bg-(--mw-component-audio-player-band-background) px-(--mw-component-audio-player-band-padding-inline) py-(--mw-component-audio-player-band-padding-block)"
  >
    <span
      aria-hidden="true"
      class="grid size-(--mw-component-audio-player-band-disc-size) shrink-0 place-items-center rounded-full bg-(--mw-component-audio-player-band-disc-background) text-(--mw-component-message-card-disc-icon)"
    >
      <Icon name="music-notes" class="size-(--mw-component-message-card-chip-icon-size)" />
    </span>
    <a
      href={attachmentUrl(attachment)}
      download={attachment.file_name}
      class="flex min-h-(--mw-size-hit-desktop-min) min-w-0 flex-1 items-center rounded-xs type-button text-(--mw-component-audio-player-name-text) hover:underline focus-visible:focus-ring pointer-coarse:min-h-(--mw-size-hit-web-min)"
    >
      <span class="min-w-0 [overflow-wrap:anywhere]">{attachment.file_name}</span>
      <span class="sr-only">{strings.messages.download(attachment.file_name)}</span>
    </a>
    <!-- The same download as the name, as a larger pointer target. -->
    <a
      href={attachmentUrl(attachment)}
      download={attachment.file_name}
      tabindex="-1"
      aria-hidden="true"
      title={strings.messages.download(attachment.file_name)}
      class="pebble grid size-(--mw-component-message-card-pebble-size) shrink-0 place-items-center rounded-full pointer-coarse:size-(--mw-size-hit-web-min)"
    >
      <Icon name="download-simple" class="size-(--mw-component-message-card-pebble-icon-size)" />
    </a>
  </div>
  <div
    class="flex items-center gap-(--mw-component-audio-player-body-gap) px-(--mw-component-message-card-padding-inline) py-(--mw-component-message-card-padding-block)"
  >
    <button
      type="button"
      aria-label={isPaused ? strings.messages.playSound(attachment.file_name) : strings.messages.pauseSound(attachment.file_name)}
      title={isPaused ? strings.messages.playSound(attachment.file_name) : strings.messages.pauseSound(attachment.file_name)}
      class="play-key grid size-(--mw-component-audio-player-play-button-size) shrink-0 cursor-pointer place-items-center rounded-full text-(--mw-component-audio-player-play-button-icon) outline-none focus-visible:focus-ring"
      onclick={togglePlayback}
    >
      <Icon name={isPaused ? "play" : "pause"} class="size-(--mw-component-audio-player-play-button-icon-size)" />
    </button>
    <!-- The waveform is the seek bar: a native slider laid over the bars, so pointers, touch and
         screen readers get the browser's own; Space plays and pauses from it. -->
    <div class="relative h-(--mw-component-audio-player-wave-height) min-w-0 flex-1 rounded-xs has-[input:focus-visible]:focus-ring">
      <div aria-hidden="true" class="absolute inset-0 flex items-center gap-(--mw-component-audio-player-wave-bar-gap)">
        {#each levels as level, index (index)}
          <span
            style:transform="scaleY({Math.max(level, minimumBarRatio)})"
            class={[
              "h-full min-w-0 flex-1 rounded-full transition-[transform,background-color] duration-(--mw-motion-duration-base) ease-(--mw-motion-easing-enter)",
              index < playedBars ? "bg-(--mw-component-audio-player-wave-played)" : "bg-(--mw-component-audio-player-wave-unplayed)",
            ]}
          ></span>
        {/each}
      </div>
      <input
        type="range"
        min="0"
        max="1"
        step="any"
        value={fraction}
        aria-label={strings.messages.soundPosition(attachment.file_name)}
        aria-valuetext={positionText}
        class="absolute inset-0 size-full cursor-pointer opacity-0"
        oninput={(event) => seekTo(Number(event.currentTarget.value))}
        onkeydown={seekWithKey}
      />
    </div>
  </div>
  <div
    class="flex flex-wrap items-center gap-(--mw-component-message-card-chip-gap) px-(--mw-component-message-card-padding-inline) pb-(--mw-component-message-card-padding-block)"
  >
    {#if isWaiting}
      <!-- Only when loading takes a while, so a fast start does not flash it. -->
      <span class="{MESSAGE_CARD_CHIP_CLASS} animate-[mw-fade-in_var(--mw-motion-duration-fast)_var(--mw-motion-delay-loading-notice)_both]"
        >{strings.messages.soundLoading}</span
      >
    {:else if durationSeconds !== null}
      <!-- The slider says it in words. -->
      <span aria-hidden="true" class="{MESSAGE_CARD_CHIP_CLASS} tabular-nums"
        >{clockDurationLabel(Math.floor(elapsedSeconds))} / {clockDurationLabel(Math.round(durationSeconds))}</span
      >
    {/if}
    <span class="{MESSAGE_CARD_CHIP_CLASS} tabular-nums">{sizeLabel}</span>
    <span class="flex-1"></span>
    <button
      type="button"
      aria-label={strings.messages.playbackSpeed(playbackSpeedNumber(speed, formattingLocale))}
      title={strings.messages.playbackSpeed(playbackSpeedNumber(speed, formattingLocale))}
      class="control {MESSAGE_CARD_CHIP_CLASS} h-(--mw-component-audio-player-control-height) cursor-pointer tabular-nums focus-visible:focus-ring pointer-coarse:h-(--mw-size-hit-web-min)"
      onclick={() => (speed = nextPlaybackSpeed(speed))}
    >
      <span aria-hidden="true">{playbackSpeedNumber(speed, formattingLocale)}×</span>
    </button>
    <span
      class="{MESSAGE_CARD_CHIP_CLASS} h-(--mw-component-audio-player-control-height) gap-[calc(var(--mw-component-audio-player-volume-gap)-var(--mw-component-audio-player-volume-knob-size)/2)] ps-0 pe-[calc(var(--mw-component-audio-player-volume-padding-end)-var(--mw-component-audio-player-volume-knob-size)/2)] pointer-coarse:h-(--mw-size-hit-web-min) pointer-coarse:pe-0"
    >
      <button
        type="button"
        aria-label={isMuted ? strings.messages.unmuteSound : strings.messages.muteSound}
        title={isMuted ? strings.messages.unmuteSound : strings.messages.muteSound}
        class="control grid aspect-square h-full cursor-pointer place-items-center rounded-full focus-visible:focus-ring"
        onclick={() => (isMuted = !isMuted)}
      >
        <Icon name={isMuted ? "speaker-x" : "speaker-high"} class="size-(--mw-component-message-card-chip-icon-size)" />
      </button>
      <!-- Phones have their own volume buttons: no slider under a coarse pointer. The browser keeps
           the knob inside the input, so the gap and end padding give back its half (the desktop's
           knob is centred on its value). -->
      <input
        type="range"
        min="0"
        max="1"
        step="0.01"
        bind:value={volume}
        aria-label={strings.messages.soundVolume}
        aria-valuetext={percentFormat.format(volume)}
        style:--volume-share="{(isMuted ? 0 : volume) * 100}%"
        class="volume w-(--mw-component-audio-player-volume-track-width) cursor-pointer rounded-full focus-visible:focus-ring pointer-coarse:hidden"
        oninput={() => (isMuted = false)}
      />
    </span>
  </div>
  {#if problem !== null}
    <p
      role="alert"
      class="flex items-center gap-2xs px-(--mw-component-message-card-padding-inline) pb-(--mw-component-message-card-padding-block) type-body-sm text-(--mw-component-audio-player-error-text)"
    >
      <Icon name="warning-circle" class="size-(--mw-component-message-card-chip-icon-size) shrink-0" />
      {problem === "offline" ? strings.messages.soundOffline : strings.messages.soundStopped}
    </p>
  {/if}
  <audio
    bind:this={audio}
    src={attachmentUrl(attachment)}
    preload="none"
    bind:paused={isPaused}
    bind:currentTime={currentSeconds}
    bind:duration={elementDuration}
    bind:playbackRate={speed}
    bind:volume
    bind:muted={isMuted}
    onplay={(event) => pauseOtherMediaWhenOneStarts(event.currentTarget)}
    onpause={(event) => {
      isWaiting = false;
      forgetMediaWhenItStops(event.currentTarget);
    }}
    onwaiting={() => (isWaiting = true)}
    onplaying={() => {
      isWaiting = false;
      if (audio !== null) {
        void readSoundShape(attachment, audio.duration, barCount);
      }
    }}
    onloadedmetadata={applyMetadata}
    onerror={stopAfterError}
    {@attach playAtRememberedVolume}
    {@attach forgetWhenUnmounted}
  ></audio>
</div>

<style>
  /* The card and its keys stand on their lips (owner's validated Soft Anime mockup 3B). */
  .sound-card {
    box-shadow: 0 var(--mw-component-message-card-lip-height) 0 0 var(--mw-component-message-card-lip);
  }
  .play-key {
    background-color: var(--mw-component-audio-player-play-button-background);
    box-shadow: 0 var(--mw-component-audio-player-play-button-lip-height) 0 0 var(--mw-component-audio-player-play-button-lip);
    transition:
      background-color var(--mw-motion-duration-fast) var(--mw-motion-easing-standard),
      transform var(--mw-motion-duration-fast) var(--mw-motion-easing-standard),
      box-shadow var(--mw-motion-duration-fast) var(--mw-motion-easing-standard);
  }
  .play-key:hover {
    background-color: var(--mw-component-audio-player-play-button-background-hover);
  }
  .play-key:active {
    transform: translateY(calc(var(--mw-component-audio-player-play-button-lip-height) - var(--mw-component-button-lip-height-pressed)));
    box-shadow: 0 var(--mw-component-button-lip-height-pressed) 0 0 var(--mw-component-audio-player-play-button-lip);
  }
  .pebble {
    background-color: var(--mw-component-message-card-pebble-background);
    color: var(--mw-component-message-card-pebble-icon);
    box-shadow: 0 var(--mw-component-message-card-pebble-lip-height) 0 0 var(--mw-component-message-card-pebble-lip);
    transition:
      background-color var(--mw-motion-duration-fast) var(--mw-motion-easing-standard),
      color var(--mw-motion-duration-fast) var(--mw-motion-easing-standard);
  }
  .pebble:hover {
    background-color: var(--mw-component-message-card-pebble-background-hover);
    color: var(--mw-component-message-card-pebble-icon-hover);
  }
  .control:hover {
    color: var(--mw-component-message-card-chip-strong-text);
  }
  /* The volume: a hollow track, apricot up to a round white knob on its lip. */
  .volume {
    appearance: none;
    height: var(--mw-component-audio-player-volume-knob-size);
    background: transparent;
    --volume-track: linear-gradient(
      to right,
      var(--mw-component-audio-player-volume-fill) var(--volume-share),
      var(--mw-component-message-card-well-background) var(--volume-share)
    );
  }
  :global([dir="rtl"]) .volume {
    --volume-track: linear-gradient(
      to left,
      var(--mw-component-audio-player-volume-fill) var(--volume-share),
      var(--mw-component-message-card-well-background) var(--volume-share)
    );
  }
  .volume::-webkit-slider-runnable-track {
    height: var(--mw-component-audio-player-volume-track-height);
    border-radius: 9999px;
    background: var(--volume-track);
  }
  .volume::-moz-range-track {
    height: var(--mw-component-audio-player-volume-track-height);
    border-radius: 9999px;
    background: var(--volume-track);
  }
  .volume::-webkit-slider-thumb {
    appearance: none;
    margin-top: calc((var(--mw-component-audio-player-volume-track-height) - var(--mw-component-audio-player-volume-knob-size)) / 2);
    width: var(--mw-component-audio-player-volume-knob-size);
    height: var(--mw-component-audio-player-volume-knob-size);
    border-radius: 9999px;
    background: var(--mw-component-message-card-knob);
    box-shadow: 0 var(--mw-component-message-card-pebble-lip-height) 0 0 var(--mw-component-message-card-knob-lip);
  }
  .volume::-moz-range-thumb {
    width: var(--mw-component-audio-player-volume-knob-size);
    height: var(--mw-component-audio-player-volume-knob-size);
    border: 0;
    border-radius: 9999px;
    background: var(--mw-component-message-card-knob);
    box-shadow: 0 var(--mw-component-message-card-pebble-lip-height) 0 0 var(--mw-component-message-card-knob-lip);
  }
</style>

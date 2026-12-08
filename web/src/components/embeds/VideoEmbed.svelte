<script lang="ts">
  import { onDestroy } from "svelte";

  import { strings } from "../../i18n";
  import type { LinkPreview, Snowflake } from "../../lib/protocol";
  import Icon from "../Icon.svelte";
  import IconButton from "../IconButton.svelte";
  import {
    clockDurationLabel,
    durationParts,
    EMBED_PLAYER_SANDBOX,
    VIDEO_PLAYER_PERMISSIONS,
    type YouTubeEmbed,
    youTubeEmbedUrl,
  } from "../link-previews";
  import { playInterfaceSound } from "../interface-sounds.svelte";
  import EmbedCard from "./EmbedCard.svelte";
  import { embedPlayerKey, embedPlayers } from "./embed-players.svelte";
  import PreviewPicture from "./PreviewPicture.svelte";
  import { playYouTubeAtRememberedVolume } from "./youtube-player";
  import YouTubeMark from "./YouTubeMark.svelte";

  // A YouTube video or Short (owner's validated Soft Anime mockup 4B, DESIGN.md 5.4 "Link cards"):
  // the tab "YouTube · channel" with YouTube's own mark, the instance's poster with a large apricot
  // play key and the length in a pill, then the whole title. A press plays it in the poster's box,
  // from where the link starts. Nothing comes from YouTube before the press (ADR-0041, ADR-0044).
  interface Props {
    preview: LinkPreview;
    video: YouTubeEmbed;
    messageId: Snowflake;
    title: string;
    imageUrl: string | null;
    /** The video's length when the instance knows it, for the badge; else no badge. */
    durationSeconds: number | null;
    /** The channel, from the instance's YouTube embed only (`youTubeChannelNameOf`). */
    channelName: string | null;
  }

  let { preview, video, messageId, title, imageUrl, durationSeconds, channelName }: Props = $props();

  // The service's own name, as its mark says it: never translated.
  const YOUTUBE_NAME = "YouTube";

  const playerKey = $derived(embedPlayerKey(messageId, preview.id));
  const isPlaying = $derived(embedPlayers.isOpen(playerKey));
  let isPictureFailed = $state(false);
  const hasPoster = $derived(imageUrl !== null && !isPictureFailed);
  let isOffline = $state(false);
  // Set by "Close player" only: a player closed because another opened leaves the focus alone.
  let shouldFocusPlayKey = false;

  function spokenTime(totalSeconds: number): string {
    const { hours, minutes, seconds } = durationParts(totalSeconds);
    return strings.linkPreviews.spokenDuration(hours, minutes, seconds);
  }

  const playLabel = $derived.by(() => {
    let name = video.isShort ? strings.linkPreviews.playYouTubeShort(title) : strings.linkPreviews.playYouTubeVideo(title);
    if (channelName !== null) {
      name += strings.linkPreviews.byChannel(channelName);
    }
    if (durationSeconds !== null) {
      name += strings.linkPreviews.lasting(spokenTime(durationSeconds));
    }
    if (video.startSeconds !== null) {
      name += strings.linkPreviews.startingAt(spokenTime(video.startSeconds));
    }
    if (video.playlistId !== null) {
      name += strings.linkPreviews.inPlaylist;
    }
    return name;
  });

  // Unmounted (edited away, scrolled out), the iframe and its sound are gone: so is the claim.
  onDestroy(() => embedPlayers.close(playerKey));

  function play() {
    isOffline = !navigator.onLine;
    if (!isOffline) {
      playInterfaceSound("press");
      embedPlayers.open(playerKey);
    }
  }

  function closePlayer() {
    shouldFocusPlayKey = true;
    embedPlayers.close(playerKey);
  }

  function focusPlayer(player: HTMLIFrameElement) {
    // The play key that held the focus is gone: the player takes it, so keys reach the video.
    player.focus();
  }

  function focusPlayKeyAfterClosing(playKey: HTMLButtonElement) {
    if (shouldFocusPlayKey) {
      shouldFocusPlayKey = false;
      playKey.focus();
    }
  }
</script>

{#snippet posterChip(text: string, icon: "clock" | "list-bullets" | null, position: string)}
  <!-- Said in the play key's name; shown for the eye. -->
  <span
    aria-hidden="true"
    class="pointer-events-none absolute inline-flex items-center gap-2xs rounded-(--mw-component-link-preview-start-chip-radius) bg-(--mw-component-link-preview-start-chip-background) px-xs py-3xs type-body-sm font-bold text-(--mw-component-link-preview-start-chip-text) tabular-nums {position}"
  >
    {#if icon !== null}
      <Icon name={icon} class="size-(--mw-component-link-preview-action-icon-size)" />
    {/if}
    {text}
  </span>
{/snippet}

<EmbedCard
  siteName={channelName === null ? YOUTUBE_NAME : `${YOUTUBE_NAME} · ${channelName}`}
  label={channelName === null ? title : `${title}, ${channelName}`}
  class={video.isShort
    ? "w-[calc(var(--mw-component-link-preview-short-player-max-height)*9/16+2*var(--mw-component-link-preview-screen-padding))] max-w-full"
    : "w-full max-w-[calc(var(--mw-component-link-preview-video-player-width)+2*var(--mw-component-link-preview-screen-padding))]"}
  boxClass="gap-(--mw-component-link-preview-text-gap) px-(--mw-component-link-preview-screen-padding) pb-(--mw-component-link-preview-screen-padding)"
>
  {#snippet brand()}
    <YouTubeMark href={preview.url} label={strings.linkPreviews.openOnYouTube(title)} />
  {/snippet}
  <!-- The final box from the start, poster then player, so nothing moves on play. Its corner under
       the tab stays square, as the tab runs into it. -->
  <div
    class={[
      "relative w-full overflow-hidden rounded-[0_var(--mw-component-link-preview-poster-radius)_var(--mw-component-link-preview-poster-radius)] bg-(--mw-component-link-preview-player-background) rtl:rounded-[var(--mw-component-link-preview-poster-radius)_0_var(--mw-component-link-preview-poster-radius)_var(--mw-component-link-preview-poster-radius)]",
      video.isShort ? "aspect-9/16" : "aspect-video",
    ]}
  >
    {#if isPlaying}
      <iframe
        src={youTubeEmbedUrl(video, location.origin)}
        title={strings.linkPreviews.youTubePlayer(title)}
        allow={VIDEO_PLAYER_PERMISSIONS}
        sandbox={EMBED_PLAYER_SANDBOX}
        referrerpolicy="strict-origin-when-cross-origin"
        class="absolute inset-0 size-full border-0"
        {@attach focusPlayer}
        {@attach playYouTubeAtRememberedVolume}
      ></iframe>
    {:else}
      {#if hasPoster && imageUrl !== null}
        <PreviewPicture {preview} src={imageUrl} alt="" class="absolute inset-0 size-full object-cover" onFailed={() => (isPictureFailed = true)} />
      {/if}
      <button
        type="button"
        aria-label={playLabel}
        title={playLabel}
        class="play-button absolute inset-0 grid cursor-pointer place-items-center outline-none focus-visible:focus-ring-inset"
        onclick={play}
        {@attach focusPlayKeyAfterClosing}
      >
        <!-- The apricot round stands on its lip, rises under the pointer and sinks when pressed. -->
        <span class="play-key grid size-(--mw-component-link-preview-play-button-size) place-items-center rounded-full text-(--mw-component-link-preview-play-button-icon)">
          <Icon name="play" class="size-(--mw-component-link-preview-play-button-icon-size)" />
        </span>
      </button>
      {#if video.playlistId !== null}
        {@render posterChip(strings.linkPreviews.playlist, "list-bullets", "start-(--mw-component-link-preview-start-chip-inset) top-(--mw-component-link-preview-start-chip-inset)")}
      {/if}
      {#if video.startSeconds !== null}
        {@render posterChip(
          strings.linkPreviews.startsAt(clockDurationLabel(video.startSeconds)),
          null,
          "start-(--mw-component-link-preview-start-chip-inset) bottom-(--mw-component-link-preview-start-chip-inset)",
        )}
      {/if}
      {#if durationSeconds !== null}
        {@render posterChip(
          clockDurationLabel(durationSeconds),
          null,
          "end-(--mw-component-link-preview-start-chip-inset) bottom-(--mw-component-link-preview-start-chip-inset)",
        )}
      {/if}
    {/if}
  </div>
  <div class="flex w-full items-start gap-(--mw-component-link-preview-gap) px-(--mw-component-link-preview-text-gap)">
    <!-- The whole title, wrapping: never cut. -->
    <a
      href={preview.url}
      target="_blank"
      rel="noopener noreferrer"
      class="flex min-h-(--mw-size-hit-desktop-min) min-w-0 flex-1 items-center rounded-xs type-heading-md break-words text-(--mw-component-link-preview-screen-title-text) hover:underline focus-visible:focus-ring pointer-coarse:min-h-(--mw-size-hit-web-min)"
      >{title}</a
    >
    {#if isPlaying}
      <IconButton
        icon="x"
        isClose
        label={strings.linkPreviews.closePlayer}
        class="-me-2xs size-(--mw-component-button-height-small) shrink-0 text-(--mw-component-link-preview-screen-control-icon) hover:bg-(--mw-component-link-preview-screen-control-background-hover) hover:text-(--mw-component-link-preview-screen-control-icon-hover) focus-visible:focus-ring pointer-coarse:size-(--mw-size-hit-web-min)"
        iconClass="size-(--mw-component-link-preview-action-icon-size)"
        onclick={closePlayer}
      />
    {/if}
  </div>
  {#if isOffline}
    <p role="alert" class="flex items-center gap-2xs px-(--mw-component-link-preview-text-gap) type-body-sm text-(--mw-component-link-preview-screen-error-text)">
      <Icon name="warning-circle" class="size-(--mw-component-link-preview-action-icon-size) shrink-0" />
      {strings.linkPreviews.offlinePlayer}
    </p>
  {/if}
</EmbedCard>

<style>
  .play-key {
    background-color: var(--mw-component-link-preview-play-button-background);
    box-shadow: 0 var(--mw-component-link-preview-play-button-lip-height) 0 0 var(--mw-component-link-preview-play-button-lip);
    transition:
      background-color var(--mw-motion-duration-fast) var(--mw-motion-easing-standard),
      transform var(--mw-motion-duration-fast) var(--mw-motion-easing-standard),
      box-shadow var(--mw-motion-duration-fast) var(--mw-motion-easing-standard);
  }
  .play-button:hover .play-key,
  .play-button:focus-visible .play-key {
    background-color: var(--mw-component-link-preview-play-button-background-hover);
    transform: translateY(calc(var(--mw-component-button-lip-height) - var(--mw-component-button-lip-height-hover)));
    box-shadow: 0 calc(var(--mw-component-link-preview-play-button-lip-height) + var(--mw-component-button-lip-height-hover) - var(--mw-component-button-lip-height)) 0 0
      var(--mw-component-link-preview-play-button-lip);
  }
  .play-button:active .play-key {
    background-color: var(--mw-component-link-preview-play-button-background-pressed);
    transform: translateY(calc(var(--mw-component-link-preview-play-button-lip-height) - var(--mw-component-button-lip-height-pressed)));
    box-shadow: 0 var(--mw-component-button-lip-height-pressed) 0 0 var(--mw-component-link-preview-play-button-lip);
  }
</style>

<script lang="ts">
  import type { Snippet } from "svelte";

  import { type PublicUser, type Role, profileImageUrl } from "../lib/protocol";
  import { isPictureAnimationWanted } from "../lib/motion.svelte";
  import { strings } from "../i18n";
  import Avatar from "./Avatar.svelte";
  import Icon from "./Icon.svelte";
  import { avatarTintToken, displayName } from "./format";
  import { PROFILE_WAVE_PATH, PROFILE_WAVE_VIEW_BOX, profileBump } from "./profile-card-shape";
  import RoleIcon from "./RoleIcon.svelte";
  import StatusIndicator, { type ShownStatus } from "./StatusIndicator.svelte";
  import { lengthTokenInRem } from "./tokens";

  // A member's profile card (DESIGN.md §5.7, owner's validated mockup of 2026-12-07): one outline
  // for the card and a bump rising under the avatar, the banner in a rounded frame (or a veil of
  // the avatar's tint), the name with the presence as a pill, a dotted rule, then the caller's
  // content above a soft wave with two stars. In the profile window, the hover card and the
  // settings preview (§5.9); pictures play animated unless reduced motion keeps them still.
  interface Props {
    user: Pick<PublicUser, "id" | "display_name" | "username" | "avatar" | "banner">;
    /** The modal's heading (it names the dialog); plain text in the settings preview, under its own heading. */
    nameElement?: "h2" | "h3" | "p";
    /** Gives the name (without the role icon) an id, for the dialog that it names. */
    nameId?: string;
    /** The presence shape on the avatar (the profile modal); the preview shows none. */
    presence?: ShownStatus | null;
    /** The person's highest role with an icon here, after their name (ADR-0050). */
    roleIcon?: Role | null;
    /** The card's own colour: the bump and the avatar's ring are cut from it. */
    surfaceToken?: string;
    /** Floating over the page (the hover card): the card casts the popover's shadow. */
    isRaised?: boolean;
    /** Actions under the name, such as "Send message". */
    children?: Snippet;
    /** Drawn in the banner's place, in a box of its size: the crop dialog's live framing. */
    bannerPicture?: Snippet;
  }

  let {
    user,
    nameElement = "h3",
    nameId,
    presence = null,
    roleIcon = null,
    surfaceToken = "--mw-component-profile-popover-background",
    isRaised = false,
    children,
    bannerPicture,
  }: Props = $props();

  let failedBannerId = $state<string | null>(null);
  const banner = $derived(user.banner && user.banner.id !== failedBannerId ? user.banner : null);

  // Drawn in rem from the tokens, so the bump follows the reader's font size like the rest.
  const bumpRise = lengthTokenInRem("component-profile-card-bump-rise");
  const bumpRadius = lengthTokenInRem("component-profile-card-bump-radius");
  const bumpInset = lengthTokenInRem("component-profile-card-bump-inset");
  const bump = profileBump(bumpRadius, bumpRise, lengthTokenInRem("component-profile-card-bump-fillet-radius"));
  const avatarSize = lengthTokenInRem("component-profile-card-avatar-size");
  // The avatar sits on the bump's disc, its centre where the disc's is.
  const avatarStart = `${bumpInset + bump.centreX - avatarSize / 2}rem`;
  const avatarTop = `${bumpRadius - bumpRise - avatarSize / 2}rem`;
</script>

<div class="relative pt-(--mw-component-profile-card-bump-rise)" style:--mw-profile-card-surface="var({surfaceToken})">
  {#if isRaised}
    <!-- The shadow is its own layer under the bump: on the card it would darken the bump's foot. -->
    <div
      aria-hidden="true"
      class="absolute inset-x-0 top-(--mw-component-profile-card-bump-rise) bottom-0 rounded-(--mw-component-profile-card-radius) shadow-(--mw-component-profile-hover-card-shadow)"
    ></div>
  {/if}
  <svg
    aria-hidden="true"
    class="absolute top-0 start-(--mw-component-profile-card-bump-inset)"
    style:width="{bump.width}rem"
    style:height="{bump.height}rem"
    viewBox="0 0 {bump.width} {bump.height}"
  >
    <path d={bump.path} fill="var(--mw-profile-card-surface)" />
  </svg>
  <div
    class="relative isolate flex flex-col rounded-(--mw-component-profile-card-radius) bg-(--mw-profile-card-surface) pb-[calc(var(--mw-component-profile-card-wave-height)+var(--mw-component-profile-card-foot-gap))]"
  >
    <div
      class="relative mx-(--mw-component-profile-card-frame-inset) mt-(--mw-component-profile-card-frame-inset) aspect-5/2 overflow-hidden rounded-(--mw-component-profile-card-frame-radius) bg-(--mw-component-profile-popover-banner)"
    >
      {#if bannerPicture}
        {@render bannerPicture()}
      {:else if banner}
        {@const bannerId = banner.id}
        <img
          src={profileImageUrl(banner, isPictureAnimationWanted(true))}
          alt=""
          decoding="async"
          draggable="false"
          class="block size-full object-cover select-none"
          onerror={() => (failedBannerId = bannerId)}
        />
      {:else}
        <!-- No banner picture: a veil of the person's avatar tint. -->
        <div
          aria-hidden="true"
          class="size-full"
          style:background-image="linear-gradient(160deg, color-mix(in srgb, var({avatarTintToken(user.id)}) 60%, transparent), color-mix(in srgb, var({avatarTintToken(user.id)}) 20%, transparent))"
        ></div>
      {/if}
    </div>
    <!-- The ring is drawn outside the avatar, in the card's colour, over the frame. -->
    <span
      class="mw-profile-avatar absolute rounded-full"
      style:inset-inline-start={avatarStart}
      style:top={avatarTop}
      style:background-color="var(--mw-profile-card-surface)"
      style:box-shadow="0 0 0 var(--mw-component-profile-card-avatar-ring-width) var(--mw-profile-card-surface)"
    >
      <Avatar
        {user}
        sizeToken="--mw-component-profile-card-avatar-size"
        animation="always"
        {presence}
        ringColorToken={surfaceToken}
        statusSizeToken="--mw-component-status-size-large"
      />
    </span>
    <div class="relative flex flex-col gap-(--mw-component-profile-card-content-gap) px-(--mw-component-profile-card-padding) pt-(--mw-component-profile-card-name-gap)">
      <div class="flex flex-wrap items-center justify-between gap-x-xs gap-y-2xs">
        <svelte:element this={nameElement} class="min-w-0 type-heading-lg break-words text-(--mw-component-profile-popover-name-text)">
          <!-- The name alone names the dialog; the role icon after it keeps its own label. -->
          <span id={nameId}>{displayName(user)}</span>
          {#if roleIcon}
            <!-- After the name, as in messages; the role's name is its label. -->
            <span class="ms-(--mw-component-role-icon-gap) inline-flex align-middle"
              ><RoleIcon role={roleIcon} sizeToken="--mw-component-role-icon-message-size" /></span
            >
          {/if}
        </svelte:element>
        {#if presence}
          <!-- The avatar already says it to screen readers. -->
          <span
            aria-hidden="true"
            class="inline-flex h-(--mw-component-profile-card-status-height) items-center gap-2xs rounded-full bg-(--mw-component-profile-card-status-background) ps-xs pe-sm type-body-sm font-semibold text-(--mw-component-profile-card-status-text)"
          >
            <StatusIndicator status={presence} sizeToken="--mw-component-status-size-small" />
            {strings.presence[presence]}
          </span>
        {/if}
      </div>
      <div aria-hidden="true" class="mw-profile-dots"></div>
      {@render children?.()}
    </div>
    <svg aria-hidden="true" class="absolute inset-x-0 bottom-0 -z-10 h-(--mw-component-profile-card-wave-height) w-full rounded-b-(--mw-component-profile-card-radius)" viewBox={PROFILE_WAVE_VIEW_BOX} preserveAspectRatio="none">
      <path d={PROFILE_WAVE_PATH} fill="var(--mw-component-profile-card-wave-color)" />
    </svg>
    <Icon name="star" class="mw-profile-star absolute end-(--mw-component-profile-card-star-inset-large) bottom-(--mw-component-profile-card-star-bottom-large) -z-10 size-(--mw-component-profile-card-star-size) text-(--mw-component-profile-card-star-color)" />
    <Icon name="star" class="mw-profile-star absolute end-(--mw-component-profile-card-star-inset-small) bottom-(--mw-component-profile-card-star-bottom-small) -z-10 size-(--mw-component-profile-card-star-small-size) text-(--mw-component-profile-card-star-color)" />
  </div>
</div>

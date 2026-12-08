<script lang="ts" module>
  import { colorNumberOf, siteSealInkOn, type SiteSealInk } from "../link-previews";
  import { colorTokenValue } from "../tokens";

  // The two inks are the same in both themes, so they are read once.
  let sealInks: { dark: number; light: number } | null = null;

  function sealInkOn(pageColor: string): SiteSealInk | null {
    sealInks ??= {
      dark: colorNumberOf(colorTokenValue("component-link-preview-seal-ink-dark")) ?? 0,
      light: colorNumberOf(colorTokenValue("component-link-preview-seal-ink-light")) ?? 0xffffff,
    };
    const color = colorNumberOf(pageColor);
    return color === null ? null : siteSealInkOn(color, sealInks);
  }
</script>

<script lang="ts">
  import type { Snippet } from "svelte";

  import Icon, { type IconName } from "../Icon.svelte";
  import { siteInitialOf } from "../link-previews";

  // The frame every link card wears (owner's validated Soft Anime mockups 4B and 5C, 2026-12-08,
  // DESIGN.md 5.4 "Link cards"): the site's tab, its mark in a round and its name, joined to the
  // raised card by a hollowed fillet without a seam. The tab never passes the card: it keeps
  // `tab-reserve` free at the card's end, and a long name wraps inside it, never cut.
  interface Props {
    siteName: string;
    /** Said after the name in the tab ("rust-lang/rust" after "GitHub"). */
    detail?: string;
    /** The page's colour for the seal (its initial), or null for the dusk seal. */
    pageColor?: string | null;
    /** A glyph on the light plate instead of the seal (GitHub's fork, Wikipedia's book). */
    glyph?: IconName;
    /** A provider's own mark in the tab's round (YouTube's icon). */
    brand?: Snippet;
    /** The site's icon fetched by the instance, on the light plate; the seal when it fails. */
    iconUrl?: string | null;
    /** Names the card for screen readers ("title, artist, service"); none when its link says it. */
    label?: string;
    /** The card is one link: it lights up under the pointer, tab included. */
    isLink?: boolean;
    /** Width only (max-width, width). */
    class?: string;
    /** The card's padding, when the content sets its own (a video's poster). */
    boxClass?: string;
    children: Snippet;
  }

  let {
    siteName,
    detail,
    pageColor = null,
    glyph,
    brand,
    iconUrl = null,
    label,
    isLink = false,
    class: className = "w-full max-w-(--mw-component-link-preview-max-width)",
    boxClass = "px-(--mw-component-message-card-padding-inline) py-(--mw-component-message-card-padding-block)",
    children,
  }: Props = $props();

  const ink = $derived(pageColor === null ? null : sealInkOn(pageColor));
  let failedIconUrl = $state<string | null>(null);
  const hasMark = $derived(Boolean(glyph || brand || (iconUrl !== null && iconUrl !== failedIconUrl)));
</script>

<div
  role={label === undefined ? undefined : "group"}
  aria-label={label}
  class={[
    "embed-card group/card relative flex flex-col items-start pb-(--mw-component-message-card-lip-height)",
    isLink && "is-link",
    className,
  ]}
>
  <div
    class="embed-tab relative flex max-w-[calc(100%-var(--mw-component-message-card-tab-reserve))] items-center gap-(--mw-component-message-card-tab-gap) rounded-t-(--mw-component-message-card-tab-radius) ps-(--mw-component-message-card-tab-padding-start) pe-(--mw-component-message-card-tab-padding-end) pt-(--mw-component-message-card-tab-padding-top) pb-(--mw-component-message-card-tab-padding-bottom)"
  >
    <span
      aria-hidden="true"
      style:background-color={ink === null || hasMark ? undefined : pageColor}
      class={[
        "grid size-(--mw-component-message-card-tab-disc-size) shrink-0 place-items-center overflow-hidden rounded-full type-badge",
        hasMark && "bg-(--mw-component-message-card-site-plate) text-(--mw-component-message-card-site-plate-ink)",
        !hasMark && ink === null && "bg-(--mw-component-link-preview-seal-fallback) text-(--mw-component-link-preview-seal-fallback-text)",
        !hasMark && ink === "dark" && "text-(--mw-component-link-preview-seal-ink-dark)",
        !hasMark && ink === "light" && "text-(--mw-component-link-preview-seal-ink-light)",
      ]}
    >
      {#if brand}
        {@render brand()}
      {:else if glyph}
        <Icon name={glyph} class="size-(--mw-component-message-card-tab-icon-size)" />
      {:else if iconUrl !== null && iconUrl !== failedIconUrl}
        <!-- On the light plate: many sites draw dark marks on transparency. -->
        <img
          src={iconUrl}
          alt=""
          loading="lazy"
          decoding="async"
          draggable="false"
          width="64"
          height="64"
          class="size-(--mw-component-link-preview-brand-mark-size) object-contain"
          onerror={() => (failedIconUrl = iconUrl)}
        />
      {:else}
        {siteInitialOf(siteName)}
      {/if}
    </span>
    <!-- A real space (Svelte trims a bare one here), so the name and the detail stay two words when
         read or copied. -->
    <p class="min-w-0 type-body font-bold break-words text-(--mw-component-message-card-tab-text)">
      {siteName}{#if detail}<span class="font-medium text-(--mw-component-message-card-tab-detail-text)">{` ${detail}`}</span>{/if}
    </p>
    <span aria-hidden="true" class="embed-fillet absolute bottom-0 start-full size-(--mw-component-message-card-tab-fillet-size)"></span>
  </div>
  <div class={["embed-box relative flex w-full min-w-0 flex-col gap-(--mw-component-message-card-gap)", boxClass]}>
    {@render children()}
  </div>
</div>

<style>
  .embed-card {
    --embed-card-background: var(--mw-component-message-card-background);
  }
  .embed-card.is-link:hover {
    --embed-card-background: var(--mw-component-message-card-background-hover);
  }
  /* A card that is one link shows the focus of that link around the whole card. */
  .embed-card.is-link:has(:global(a:focus-visible)) > .embed-box {
    outline: var(--mw-size-focus-ring-width) solid var(--mw-color-focus);
    outline-offset: var(--mw-size-focus-ring-offset);
  }
  .embed-tab,
  .embed-box {
    background-color: var(--embed-card-background);
    transition: background-color var(--mw-motion-duration-fast) var(--mw-motion-easing-standard);
  }
  .embed-box {
    border-radius: 0 var(--mw-component-message-card-radius) var(--mw-component-message-card-radius);
    box-shadow: 0 var(--mw-component-message-card-lip-height) 0 0 var(--mw-component-message-card-lip);
  }
  /* The hollowed fillet: the card's colour outside a quarter circle, so the tab's side curves
     into the card's top edge. */
  .embed-fillet {
    background: radial-gradient(
      circle at 100% 0,
      transparent calc(var(--mw-component-message-card-tab-fillet-size) - 0.5px),
      var(--embed-card-background) var(--mw-component-message-card-tab-fillet-size)
    );
    transition: background var(--mw-motion-duration-fast) var(--mw-motion-easing-standard);
  }
  :global([dir="rtl"]) .embed-box {
    border-radius: var(--mw-component-message-card-radius) 0 var(--mw-component-message-card-radius)
      var(--mw-component-message-card-radius);
  }
  :global([dir="rtl"]) .embed-fillet {
    background: radial-gradient(
      circle at 0 0,
      transparent calc(var(--mw-component-message-card-tab-fillet-size) - 0.5px),
      var(--embed-card-background) var(--mw-component-message-card-tab-fillet-size)
    );
  }
</style>

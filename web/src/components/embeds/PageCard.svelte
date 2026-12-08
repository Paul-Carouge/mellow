<script lang="ts">
  import type { LinkPreview } from "../../lib/protocol";
  import { siteLabelOf, thumbnailWidth } from "../link-previews";
  import EmbedCard from "./EmbedCard.svelte";
  import PreviewPicture from "./PreviewPicture.svelte";

  // A page (owner's choice P2, modified, 2026-12-08, DESIGN.md 5.4 "Link cards"): the site's tab,
  // then the page's picture at the head of the card (a wide banner across it, a smaller picture at
  // its own size, never taller than `picture-max-height`), then the whole title as the link. The
  // description shows only when there is no picture. The whole card is the link: it lights up
  // under the pointer, and keyboards reach it through its title, its only Tab stop.
  interface Props {
    preview: LinkPreview;
    title: string;
    layout: "large-picture" | "thumbnail" | "text-only";
    pageColor: string | null;
    imageUrl: string | null;
    /** The site's icon in the tab, else its initial. */
    iconUrl: string | null;
  }

  let { preview, title, layout, pageColor, imageUrl, iconUrl }: Props = $props();

  let isPictureFailed = $state(false);
  const picture = $derived(imageUrl !== null && !isPictureFailed && preview.image ? { src: imageUrl, ...preview.image } : null);
</script>

<EmbedCard siteName={siteLabelOf(preview)} {pageColor} {iconUrl} isLink>
  {#if picture !== null}
    <!-- Sized before it loads: a banner fills the card's width, cropped to the height bound; a
         smaller picture keeps its own shape. -->
    <PreviewPicture
      {preview}
      src={picture.src}
      alt=""
      width={layout === "large-picture" ? undefined : thumbnailWidth(picture)}
      class={[
        "block rounded-(--mw-component-message-card-inner-radius) bg-(--mw-component-link-preview-picture-placeholder) object-cover",
        layout === "large-picture"
          ? "h-auto max-h-(--mw-component-link-preview-picture-max-height) w-full"
          : "h-auto max-h-(--mw-component-link-preview-picture-max-height) max-w-full",
      ].join(" ")}
      onFailed={() => (isPictureFailed = true)}
    />
  {/if}
  <!-- Stretched over the card: a press anywhere opens the page, and the card is one Tab stop. -->
  <a
    href={preview.url}
    target="_blank"
    rel="noopener noreferrer"
    title={preview.url}
    class="type-heading-md break-words text-(--mw-component-link-preview-page-title-text) outline-none group-hover/card:underline after:absolute after:inset-0 after:rounded-[inherit] after:content-['']"
    >{title}</a
  >
  {#if picture === null && preview.description}
    <p class="-mt-(--mw-space-xs) type-body break-words whitespace-pre-line text-(--mw-component-link-preview-description-text)">{preview.description}</p>
  {/if}
</EmbedCard>

<script lang="ts">
  import { SvelteSet } from "svelte/reactivity";

  import { language, strings } from "../../i18n";
  import type { LinkPreview, Snowflake, WikipediaArticleEmbed } from "../../lib/protocol";
  import { retryImageOnceThenMarkFailed } from "../image-retry";
  import { thumbnailWidth } from "../link-previews";
  import { wikipediaLanguageName } from "./provider-cards";
  import EmbedCard from "./EmbedCard.svelte";

  // A Wikipedia article (docs/design/web-provider-embeds.md §4.6, owner's Soft Anime mockup 5C): the
  // site's tab with the wiki's language when it is not the reader's, the title as the link, the
  // article's whole summary and its thumbnail.
  interface Props {
    preview: LinkPreview;
    embed: WikipediaArticleEmbed;
    /** The thumbnail as the instance stored it, or null. */
    imageUrl: string | null;
  }

  let { preview, embed, imageUrl }: Props = $props();

  const languageName = $derived(wikipediaLanguageName(embed.language, language));
  const retriedImageIds = new SvelteSet<Snowflake>();
  const failedImageIds = new SvelteSet<Snowflake>();
  const summary = $derived(embed.is_disambiguation ? strings.providerCards.disambiguation : preview.description);
</script>

<EmbedCard
  siteName={languageName === null ? strings.providerCards.wikipedia : strings.providerCards.wikipediaIn(languageName)}
  glyph="book-open"
  label={preview.title ?? preview.url}
>
  <div class="flex min-w-0 items-start gap-(--mw-component-message-card-gap)">
    <div class="flex min-w-0 flex-1 flex-col gap-(--mw-component-link-preview-text-gap)">
      <a
        href={preview.url}
        target="_blank"
        rel="noopener noreferrer"
        class="inline-flex min-h-(--mw-size-hit-desktop-min) items-center self-start rounded-xs type-heading-md break-words text-(--mw-component-link-preview-title-text) hover:underline focus-visible:focus-ring pointer-coarse:min-h-(--mw-size-hit-web-min)"
        >{preview.title ?? preview.url}</a
      >
      {#if summary}
        <p class="type-body break-words text-(--mw-component-link-preview-description-text)">{summary}</p>
      {/if}
    </div>
    {#if imageUrl !== null && preview.image && !failedImageIds.has(preview.id)}
      <!-- The title link is the keyboard's way to the article; the picture is a larger pointer target. -->
      <a href={preview.url} target="_blank" rel="noopener noreferrer" tabindex="-1" aria-hidden="true" class="shrink-0">
        {#key retriedImageIds.has(preview.id)}
          <img
            src={imageUrl}
            alt=""
            width={preview.image.width}
            height={preview.image.height}
            loading="lazy"
            decoding="async"
            style:width={thumbnailWidth(preview.image)}
            class="block h-auto rounded-(--mw-component-message-card-inner-radius) bg-(--mw-component-link-preview-picture-placeholder)"
            onerror={() => retryImageOnceThenMarkFailed(preview.id, retriedImageIds, failedImageIds)}
          />
        {/key}
      </a>
    {/if}
  </div>
</EmbedCard>

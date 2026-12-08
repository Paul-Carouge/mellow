<script lang="ts">
  import { formattingLocale, strings } from "../../i18n";
  import type { LinkEmbed, LinkPreview } from "../../lib/protocol";
  import { mediumDateLabel, mediumDateLabelWithoutRepeatedYear } from "../format";
  import Icon from "../Icon.svelte";
  import { siteLabelOf } from "../link-previews";
  import { MESSAGE_CARD_CHIP_CLASS } from "../message-card";
  import { compactCount, issueStateBadge, type IssueStateTone, languageColorOf, MAXIMUM_SHOWN_TOPICS } from "./provider-cards";
  import EmbedCard from "./EmbedCard.svelte";

  // A GitHub repository, or an issue or pull request with its state (docs/design/web-provider-embeds.md §4.3,
  // owner's validated Soft Anime mockup 5C): the site's tab, the title as the link, the whole description, the facts
  // in pills instead of GitHub's social picture, states in Mellow's colours with a word and a glyph each.
  interface Props {
    preview: LinkPreview;
    embed: Extract<LinkEmbed, { kind: "github_repository" | "github_issue" | "github_pull_request" }>;
  }

  let { preview, embed }: Props = $props();


  const BADGE_TONE_CLASSES: Record<IssueStateTone, string> = {
    open: "bg-(--mw-component-link-preview-state-open-background) text-(--mw-component-link-preview-state-open-text)",
    draft:
      "border-(length:--mw-component-link-preview-state-draft-border-width) border-(--mw-component-link-preview-state-draft-border) text-(--mw-component-link-preview-state-draft-text)",
    merged: "bg-(--mw-component-link-preview-state-merged-background) text-(--mw-component-link-preview-state-merged-text)",
    completed: "bg-(--mw-component-link-preview-state-completed-background) text-(--mw-component-link-preview-state-completed-text)",
    closed: "bg-(--mw-component-link-preview-state-closed-background) text-(--mw-component-link-preview-state-closed-text)",
  };
</script>

{#snippet stat(icon: "star" | "git-fork" | "scales", shown: string, spoken: string)}
  <li class="{MESSAGE_CARD_CHIP_CLASS}" title={spoken}>
    <Icon name={icon} class="size-(--mw-component-message-card-chip-icon-size) text-(--mw-component-link-preview-stat-icon)" />
    <span aria-hidden="true" class="text-(--mw-component-message-card-chip-strong-text)">{shown}</span>
    <span class="sr-only">{spoken}</span>
  </li>
{/snippet}

<EmbedCard
  siteName={siteLabelOf(preview)}
  detail={embed.kind === "github_repository" ? undefined : `${embed.owner}/${embed.repository}`}
  glyph="git-fork"
  label={preview.title ?? preview.url}
>
  {#if embed.kind === "github_repository"}
    {@const languageColor = languageColorOf(embed)}
    <div class="flex min-w-0 flex-wrap items-center gap-x-(--mw-component-link-preview-gap) gap-y-3xs">
      <a
        href={preview.url}
        target="_blank"
        rel="noopener noreferrer"
        class="inline-flex min-h-(--mw-size-hit-desktop-min) min-w-0 flex-wrap items-center gap-x-2xs rounded-xs type-heading-md break-words text-(--mw-component-link-preview-title-text) hover:underline focus-visible:focus-ring pointer-coarse:min-h-(--mw-size-hit-web-min)"
      >
        <span class="min-w-0">{embed.owner} /</span>
        <span class="min-w-0">{embed.name}</span>
      </a>
      {#if embed.is_archived}
        <span
          class="inline-flex h-(--mw-component-link-preview-state-badge-height) items-center rounded-full px-xs type-body-sm font-semibold {BADGE_TONE_CLASSES.draft}"
          >{strings.providerCards.archived}</span
        >
      {/if}
    </div>
    {#if preview.description}
      <p class="type-body break-words text-(--mw-component-link-preview-description-text)">{preview.description}</p>
    {/if}
    {#if embed.topics.length > 0}
      <ul aria-label={strings.providerCards.topics} class="flex flex-wrap gap-(--mw-component-message-card-chip-gap)">
        {#each embed.topics.slice(0, MAXIMUM_SHOWN_TOPICS) as topic (topic)}
          <li class="{MESSAGE_CARD_CHIP_CLASS} break-all text-(--mw-component-link-preview-topic-text)">{topic}</li>
        {/each}
      </ul>
    {/if}
    <ul class="flex flex-wrap gap-(--mw-component-message-card-chip-gap) tabular-nums">
      {#if embed.language}
        <li class={MESSAGE_CARD_CHIP_CLASS}>
          <span
            aria-hidden="true"
            style:background-color={languageColor}
            class="size-(--mw-component-link-preview-language-dot-size) shrink-0 rounded-full bg-(--mw-component-link-preview-language-dot-fallback) ring-1 ring-(--mw-component-link-preview-language-dot-ring)"
          ></span>
          <span aria-hidden="true">{embed.language}</span>
          <span class="sr-only">{strings.providerCards.language(embed.language)}</span>
        </li>
      {/if}
      {@render stat("star", compactCount(embed.stars, formattingLocale), strings.providerCards.stars(embed.stars))}
      {@render stat("git-fork", compactCount(embed.forks, formattingLocale), strings.providerCards.forks(embed.forks))}
      {#if embed.licence_spdx}
        {@render stat("scales", embed.licence_spdx, strings.providerCards.licence(embed.licence_spdx))}
      {/if}
    </ul>
  {:else}
    {@const badge = issueStateBadge(embed.state, embed.kind === "github_pull_request")}
    <div class="flex flex-wrap items-center gap-x-xs gap-y-3xs">
      <span
        class="inline-flex h-(--mw-component-link-preview-state-badge-height) items-center gap-2xs rounded-full px-xs type-body-sm font-semibold {BADGE_TONE_CLASSES[
          badge.tone
        ]}"
      >
        <Icon name={badge.icon} class="size-(--mw-component-link-preview-state-badge-icon-size)" />
        {strings.providerCards.issueStates[embed.state]}
      </span>
      <span class="type-body-sm font-bold tabular-nums text-(--mw-component-link-preview-site-text)">#{embed.number}</span>
    </div>
    <a
      href={preview.url}
      target="_blank"
      rel="noopener noreferrer"
      class="inline-flex min-h-(--mw-size-hit-desktop-min) items-center self-start rounded-xs type-heading-md break-words text-(--mw-component-link-preview-title-text) hover:underline focus-visible:focus-ring pointer-coarse:min-h-(--mw-size-hit-web-min)"
      >{preview.title ?? `${embed.owner}/${embed.repository}#${embed.number}`}</a
    >
    {#if preview.description}
      <p class="type-body break-words text-(--mw-component-link-preview-description-text)">{preview.description}</p>
    {/if}
    <ul class="flex flex-wrap gap-(--mw-component-message-card-chip-gap) tabular-nums">
      {#if embed.opened_at_unix_milliseconds !== undefined && embed.author !== ""}
        <li class={MESSAGE_CARD_CHIP_CLASS}>{strings.providerCards.openedBy(embed.author, mediumDateLabel(embed.opened_at_unix_milliseconds))}</li>
      {/if}
      {#if embed.merged_at_unix_milliseconds !== undefined}
        <!-- The opening date just before shows the year (§4.3). -->
        {@const shownOpenedAt = embed.author === "" ? undefined : embed.opened_at_unix_milliseconds}
        <li class={MESSAGE_CARD_CHIP_CLASS}>{strings.providerCards.mergedOn(mediumDateLabelWithoutRepeatedYear(embed.merged_at_unix_milliseconds, shownOpenedAt))}</li>
      {/if}
      <li class={MESSAGE_CARD_CHIP_CLASS}>
        <Icon name="chat-circle" class="size-(--mw-component-message-card-chip-icon-size) text-(--mw-component-link-preview-stat-icon)" />
        <span aria-hidden="true" class="text-(--mw-component-message-card-chip-strong-text)">{embed.comments}</span>
        <span class="sr-only">{strings.providerCards.comments(embed.comments)}</span>
      </li>
    </ul>
  {/if}
</EmbedCard>

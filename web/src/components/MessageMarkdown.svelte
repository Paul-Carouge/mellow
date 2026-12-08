<script lang="ts">
  import type { Snippet } from "svelte";
  import { SvelteSet } from "svelte/reactivity";

  import { strings } from "../i18n";
  import type { PublicUser, Snowflake } from "../lib/protocol";
  import Avatar from "./Avatar.svelte";
  import CustomEmojiImage from "./CustomEmojiImage.svelte";
  import { displayName } from "./format";
  import Icon from "./Icon.svelte";
  import type { BlockNode, InlineNode, MarkdownList } from "./markdown";
  import MessageCodeBlock from "./MessageCodeBlock.svelte";
  import { profileTrigger } from "./profile-surfaces.svelte";
  import { roleMentionLabel } from "./role-mentions";
  import { NO_ROLE_COLOR, roleColorHex } from "./server-access";

  // A message body parsed by `markdown.ts` (DESIGN.md §5.4). Every node becomes an element or a
  // text node here: message text is never inserted as HTML.
  interface Props {
    blocks: readonly BlockNode[];
    /** Shown at the end of the last paragraph, as Discord places "(edited)"; on its own line otherwise. */
    trailing?: Snippet;
    /** Only emoji (`isJumboEmojiMessage`): they show large, as on Discord. */
    isJumbo?: boolean;
    /** The reader: a chip naming them fills apricot. */
    currentUserId?: Snowflake | null;
  }

  let { blocks, trailing, isJumbo = false, currentUserId = null }: Props = $props();

  const revealedSpoilerIds = new SvelteSet<number>();
  let lastRevealedSpoilerId: number | null = null;

  function revealSpoiler(id: number) {
    lastRevealedSpoilerId = id;
    revealedSpoilerIds.add(id);
  }

  /** The button disappears on reveal, so focus moves to the text it hid instead of the page. */
  function focusIfJustRevealed(id: number) {
    return (element: HTMLElement) => {
      if (lastRevealedSpoilerId === id) {
        lastRevealedSpoilerId = null;
        element.focus();
      }
    };
  }

  const lastBlock = $derived(blocks.at(-1));
  /** Blocks that end in a line of text, where "(edited)" can follow the last word. */
  const isLastBlockInline = $derived(lastBlock?.kind === "paragraph" || lastBlock?.kind === "subtext");

  /** Digits of a numbered list's last number, so its markers get room and never hang into the gutter. */
  function largestNumberDigitCount(list: MarkdownList): number {
    return String((list.start ?? 0) + list.items.length - 1).length;
  }

</script>

<!-- A mention (DESIGN.md §5.4, owner's validated mockup A, 2026-12-08): a pill whose words sit on
     the sentence's baseline, the face placed at its start. Read out as "mention of Bruno"; the
     read-out words are left out of a copied selection. -->
{#snippet mentionChip(label: string, face: Snippet, person: PublicUser | null, isInteractive: boolean)}<span
    class={["mention-chip", person !== null && person.id === currentUserId && "is-self", isInteractive && "is-interactive"]}
    {@attach isInteractive && person ? profileTrigger(person, { placement: "below", opensProfileOnClick: true }) : null}
    ><span class="mention-chip-face" aria-hidden="true">{@render face()}</span><span aria-hidden="true">{label}</span><span
      class="sr-only select-none">{strings.messages.mentionOf(label)}</span
    ></span
  >{/snippet}

{#snippet everyoneFace()}<span class="mention-chip-disc"><Icon name="speaker-high" class="mention-chip-disc-icon" /></span>{/snippet}

<!-- Inline nodes are written without whitespace between tags: paragraphs keep the sender's spaces. -->
{#snippet inlines(nodes: readonly InlineNode[], areLinksActive: boolean)}{#each nodes as node, index (index)}{#if node.kind === "text"}{#if isJumbo && node.text.trim() !== ""}<span
          class="text-(length:--mw-component-custom-emoji-jumbo-size) leading-none">{node.text}</span
        >{:else}{node.text}{/if}{:else if node.kind === "match"}<mark class="search-match">{node.text}</mark
      >{:else if node.kind === "customEmoji"}<CustomEmojiImage
        emoji={node.emoji}
        class={isJumbo ? "size-(--mw-component-custom-emoji-jumbo-size)" : "size-(--mw-component-custom-emoji-inline-size)"}
      />{:else if node.kind === "mention"}{@const person = node.user}{#snippet personFace()}<Avatar
            user={person}
            sizeToken="--mention-chip-face-size"
          />{/snippet}{@render mentionChip(displayName(person), personFace, person, areLinksActive)}{:else if node.kind === "everyoneMention"}{@render mentionChip(
          strings.messages.everyoneMentionChip,
          everyoneFace,
          null,
          false,
        )}{:else if node.kind === "roleMention"}{#if node.role === null}{roleMentionLabel(null)}{:else}{@const color = node.role.color}{#snippet roleFace()}<span
            class="mw-gem mention-chip-gem"
            style:background-color={color === NO_ROLE_COLOR ? "var(--mw-component-mention-chip-gem-neutral)" : roleColorHex(color)}
          ></span>{/snippet}{@render mentionChip(node.role.name, roleFace, null, false)}{/if}{:else if node.kind === "code"}<code class="inline-code">{node.text}</code
      >{:else if node.kind === "strong"}<strong class="font-bold">{@render inlines(node.children, areLinksActive)}</strong
      >{:else if node.kind === "emphasis"}<em>{@render inlines(node.children, areLinksActive)}</em
      >{:else if node.kind === "underline"}<u>{@render inlines(node.children, areLinksActive)}</u
      >{:else if node.kind === "strikethrough"}<s>{@render inlines(node.children, areLinksActive)}</s
      >{:else if node.kind === "spoiler"}{#if revealedSpoilerIds.has(node.id)}<span
          class="spoiler-revealed"
          tabindex="-1"
          {@attach focusIfJustRevealed(node.id)}
          ><span class="sr-only">{strings.messages.spoilerRevealedPrefix}</span>{@render inlines(node.children, areLinksActive)}</span
        >{:else}<button
          type="button"
          class="spoiler-hidden focus-visible:focus-ring"
          aria-label={strings.messages.spoilerHidden}
          onclick={() => revealSpoiler(node.id)}
          ><span class="invisible" aria-hidden="true">{@render inlines(node.children, false)}</span></button
        >{/if}{:else if node.kind === "link"}{#if areLinksActive}<a
          href={node.url}
          target="_blank"
          rel="noopener noreferrer"
          title={node.isMasked ? node.url : undefined}
          class="text-text-link hover:underline">{@render inlines(node.children, false)}</a
        >{:else}<span class="text-text-link">{@render inlines(node.children, false)}</span>{/if}{/if}{/each}{/snippet}

<!-- Items are written without whitespace, as they keep the sender's spaces (whitespace-pre-wrap). -->
{#snippet markdownList(list: MarkdownList)}
  <svelte:element
    this={list.start === null ? "ul" : "ol"}
    start={list.start ?? undefined}
    class="markdown-list"
    style:--list-number-digits={list.start === null ? undefined : largestNumberDigitCount(list)}
  >
    {#each list.items as item, itemIndex (itemIndex)}
      <li class="break-words whitespace-pre-wrap">{@render inlines(item.children, true)}{#each item.sublists as sublist, sublistIndex (sublistIndex)}{@render markdownList(sublist)}{/each}</li>
    {/each}
  </svelte:element>
{/snippet}

{#snippet blockList(nodes: readonly BlockNode[])}
  {#each nodes as block, index (index)}
    {#if block.kind === "paragraph"}
      <p class="break-words whitespace-pre-wrap">{@render inlines(block.children, true)}{#if block === lastBlock && trailing}{" "}{@render trailing()}{/if}</p>
    {:else if block.kind === "heading"}
      <p
        role="heading"
        aria-level={3 + block.level}
        class={[
          "mt-xs mb-2xs break-words whitespace-pre-wrap text-text-heading first:mt-0",
          block.level === 1 && "type-message-h1",
          block.level === 2 && "type-message-h2",
          block.level === 3 && "type-message-h3",
        ]}
      >{@render inlines(block.children, true)}</p>
    {:else if block.kind === "subtext"}
      <p class="type-message-subtext break-words whitespace-pre-wrap text-text-muted">{@render inlines(block.children, true)}{#if block === lastBlock && trailing}{" "}{@render trailing()}{/if}</p>
    {:else if block.kind === "quote"}
      <blockquote class="quote">{@render blockList(block.children)}</blockquote>
    {:else if block.kind === "list"}
      {@render markdownList(block)}
    {:else if block.kind === "codeBlock"}
      <!-- Keyed by its text: an edit that changes a block starts it folded again, even if blocks moved. -->
      {#key block.text}<MessageCodeBlock text={block.text} />{/key}
    {/if}
  {/each}
{/snippet}

{@render blockList(blocks)}
{#if trailing && !isLastBlockInline}
  <p>{@render trailing()}</p>
{/if}

<style>
  /* Words a search matched (DESIGN.md 6.61): the lamp's amber wash, and weight so the match never
     rests on colour alone. */
  .search-match {
    border-radius: var(--mw-component-search-match-radius);
    background: var(--mw-component-search-match-background);
    color: var(--mw-component-search-match-text);
    font-weight: var(--mw-font-weight-semibold);
    box-decoration-break: clone;
  }

  /* Registered so the face's size is worked out in pixels on the chip and inherited as such: the
     avatar inside sets its own font size. */
  @property --mention-chip-face-size {
    syntax: "<length>";
    inherits: true;
    initial-value: 0px;
  }

  /* The chip's words sit on the sentence's baseline: an inline block whose line is the chip's
     height, shorter than the message's line, so a chip never makes its line taller. The face is
     placed over the chip's start padding, never laid out. */
  .mention-chip {
    --mention-chip-face-size: calc(var(--mw-component-mention-chip-face-share) * 1em);
    --mention-chip-face-inset: calc(var(--mw-component-mention-chip-face-inset-share) * 1em);
    position: relative;
    display: inline-block;
    max-width: 100%;
    vertical-align: baseline;
    border-radius: var(--mw-component-mention-chip-radius);
    background: var(--mw-component-mention-chip-background);
    padding-inline: calc(
        var(--mention-chip-face-inset) + var(--mention-chip-face-size) +
          var(--mw-component-mention-chip-face-gap-share) * 1em
      )
      calc(var(--mw-component-mention-chip-padding-end-share) * 1em);
    color: var(--mw-component-mention-chip-text);
    font-weight: var(--mw-font-weight-bold);
    line-height: calc(var(--mw-component-mention-chip-height-share) * 1em);
    white-space: normal;
    transition:
      translate var(--mw-motion-duration-fast) var(--mw-motion-easing-standard),
      box-shadow var(--mw-motion-duration-fast) var(--mw-motion-easing-standard);
  }

  .mention-chip.is-self {
    background: var(--mw-component-mention-chip-background-self);
    box-shadow: 0 var(--mw-component-mention-chip-lip-height) 0 var(--mw-component-mention-chip-lip-self);
    color: var(--mw-component-mention-chip-text-self);
  }

  /* A person's chip opens their card: it rises onto its lip under the pointer. */
  .mention-chip.is-interactive {
    cursor: pointer;
  }

  .mention-chip.is-interactive:hover {
    translate: 0 calc(-1 * var(--mw-component-mention-chip-lift));
    box-shadow: 0 calc(var(--mw-component-mention-chip-lip-height) + var(--mw-component-mention-chip-lift)) 0
      var(--mw-component-mention-chip-lip);
  }

  .mention-chip.is-self.is-interactive:hover {
    box-shadow: 0 calc(var(--mw-component-mention-chip-lip-height) + var(--mw-component-mention-chip-lift)) 0
      var(--mw-component-mention-chip-lip-self);
  }

  @media (prefers-reduced-motion: reduce) {
    .mention-chip.is-interactive:hover {
      translate: none;
    }
  }

  .mention-chip-face {
    position: absolute;
    top: 50%;
    left: var(--mention-chip-face-inset);
    display: grid;
    width: var(--mention-chip-face-size);
    height: var(--mention-chip-face-size);
    place-items: center;
    translate: 0 -50%;
    line-height: 1;
  }

  .mention-chip-gem {
    --mw-gem-size: calc(var(--mw-component-mention-chip-gem-share) * 1em);
  }

  .mention-chip-disc {
    display: grid;
    width: 100%;
    height: 100%;
    place-items: center;
    border-radius: 9999px;
    background: var(--mw-component-mention-chip-disc);
    color: var(--mw-component-mention-chip-disc-icon);
  }

  .mention-chip-disc :global(.mention-chip-disc-icon) {
    width: calc(var(--mw-component-mention-chip-icon-share) * 1em);
    height: calc(var(--mw-component-mention-chip-icon-share) * 1em);
  }

  .inline-code {
    border-radius: var(--mw-radius-xs);
    background: var(--mw-component-message-code-background);
    padding-inline: var(--mw-space-3xs);
    font-family: var(--mw-type-code-font-family);
    font-size: var(--mw-type-code-font-size);
  }

  .quote {
    border-inline-start: var(--mw-component-message-quote-bar-width) solid var(--mw-component-message-quote-bar-color);
    border-radius: var(--mw-radius-xs);
    padding-inline-start: var(--mw-space-sm);
  }

  .markdown-list {
    margin-inline-start: var(--mw-space-md);
    list-style: disc outside;
  }

  /* A level down reads as a level down: hollow bullets, as on Discord. */
  li > ul.markdown-list {
    list-style-type: circle;
  }

  /* Outside markers end where the text starts; each digit past the first takes one more figure's
     width, so "10." lines up with "9." and never hangs into the avatar gutter. */
  ol.markdown-list {
    margin-inline-start: calc(var(--mw-space-md) + (var(--list-number-digits) - 1) * 1ch);
    list-style-type: decimal;
  }

  ol.markdown-list > li::marker {
    font-variant-numeric: tabular-nums;
  }

  .spoiler-hidden {
    border-radius: var(--mw-radius-xs);
    background: var(--mw-component-message-spoiler-background);
    cursor: pointer;
    transition: background-color var(--mw-motion-duration-fast) var(--mw-motion-easing-standard);
  }

  .spoiler-hidden:hover {
    background: var(--mw-component-message-spoiler-background-hover);
  }

  .spoiler-revealed {
    border-radius: var(--mw-radius-xs);
    background: var(--mw-component-message-spoiler-revealed-background);
    outline: none;
  }
</style>

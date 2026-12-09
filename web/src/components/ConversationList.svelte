<script lang="ts" module>
  // Whether Archived is unfolded: kept while the list comes and goes during the session.
  const archivedList = $state({ isOpen: false });
</script>

<script lang="ts">
  import { tick } from "svelte";
  import { strings } from "../i18n";
  import type { MellowClient } from "../lib/client.svelte";
  import type { DirectMessageChannel, PublicUser, Snowflake } from "../lib/protocol";
  import Avatar from "./Avatar.svelte";
  import Button from "./Button.svelte";
  import { conversationRemoval, neighbourOf, pebbleClickAction, recentAndArchived } from "../lib/conversations";
  import { contextMenuTrigger } from "./context-menu-trigger";
  import { removeAtOnce, toggleArchived } from "./conversation-actions";
  import { playInterfaceSound } from "./interface-sounds.svelte";
  import { nameWithUnreadState } from "./format";
  import GroupAvatar from "./GroupAvatar.svelte";
  import {
    conversationDisplayName,
    isGroupConversation,
    otherParticipants,
    participantCount,
  } from "./group-conversations";
  import Icon from "./Icon.svelte";
  import { mentionBadgeText } from "./format";
  import type { MenuOrigin } from "./menu-placement";
  import { isTargetMuted } from "./notification-preferences.svelte";
  import { mutedMark, pillRowClasses } from "./SidebarRowParts.svelte";

  // Home's list in the navigator card (ADR-0025, ADR-0026): Friends, then the conversations.
  interface Props {
    client: MellowClient;
    /** Right-click, long press or Shift+F10 on a row: the person's menu, or the group's. */
    onopenmenu: (
      conversation: DirectMessageChannel,
      recipient: PublicUser | undefined,
      origin: MenuOrigin,
      invoker: HTMLElement,
    ) => boolean;
    /** After Friends or a conversation was chosen (the narrow layout closes its drawer). */
    onnavigate: () => void;
    /** The empty list's action: the people picker, as the header's "+". */
    onnewmessage: () => void;
  }

  let { client, onopenmenu, onnavigate, onnewmessage }: Props = $props();

  const user = $derived(client.user);
  const incomingRequests = $derived(client.incomingRequestCount());
  const lists = $derived(recentAndArchived(client.conversations));
  let announcement = $state("");

  function toggleArchivedList() {
    archivedList.isOpen = !archivedList.isOpen;
    playInterfaceSound(archivedList.isOpen ? "open" : "close");
  }

  let archivedHeader = $state<HTMLButtonElement | null>(null);

  /**
   * The row's pebble: archive or bring back; a pointer's Shift+click deletes for everyone (or
   * leaves a group). The later clicks of a double click do nothing: they would land on the row
   * that moved up. Focus that fell with the row goes to its neighbour.
   */
  async function archiveOrRemove(conversation: DirectMessageChannel, event: MouseEvent) {
    const action = pebbleClickAction(event.detail, event.shiftKey);
    if (action === "ignore") {
      return;
    }
    const shownIds = [...lists.recent, ...(archivedList.isOpen ? lists.archived : [])].map((row) => row.id);
    const neighbourId = neighbourOf(shownIds, conversation.id);
    if (action === "remove") {
      announcement = (await removeAtOnce(client, conversation)) ?? "";
    } else {
      const outcome = await toggleArchived(client, conversation);
      announcement = "announcement" in outcome ? outcome.announcement : outcome.error;
    }
    await tick();
    focusAfterRowLeft(neighbourId);
  }

  /** Only when focus fell to the page: a refused change leaves the row, and focus, where they were. */
  function focusAfterRowLeft(neighbourId: Snowflake | null) {
    if (document.activeElement !== null && document.activeElement !== document.body) {
      return;
    }
    const neighbour =
      neighbourId === null
        ? null
        : document.querySelector<HTMLElement>(`[data-conversation-row="${CSS.escape(neighbourId)}"]`);
    (neighbour ?? archivedHeader)?.focus();
  }

  /** `null` opens the Friends space. */
  function selectConversation(channelId: Snowflake | null) {
    client.selectGuild(null, channelId);
    client.voice.closeCallView();
    client.voice.watchStream(null);
    onnavigate();
  }
</script>

<!-- Friends sits above the conversations, as on Discord (ADR-0025); its badge counts the
     requests waiting for an answer. -->
<div class="mt-xs me-(--mw-component-channel-row-margin-inline)">
  <button
    type="button"
    aria-current={client.isFriendsSpaceOpen ? "page" : undefined}
    aria-label={strings.sidebar.friendsWithRequests(incomingRequests)}
    class={[pillRowClasses(client.isFriendsSpaceOpen, false, false), "pointer-coarse:min-h-(--mw-size-hit-web-min)"]}
    onclick={() => selectConversation(null)}
  >
    <!-- Its icon in a disc, apricot while Friends is open (owner's mockup, 2026-12-07). -->
    <span
      class={[
        "grid size-(--mw-component-conversation-row-pill-avatar-size) shrink-0 place-items-center rounded-full transition-colors duration-(--mw-motion-duration-fast) ease-(--mw-motion-easing-standard)",
        client.isFriendsSpaceOpen
          ? "bg-(--mw-component-conversation-row-friends-icon-background-selected) text-(--mw-component-conversation-row-friends-icon-selected)"
          : "bg-(--mw-component-conversation-row-friends-icon-background) text-(--mw-component-conversation-row-friends-icon)",
      ]}
    >
      <Icon name="users" class="size-(--mw-component-channel-row-icon-size)" />
    </span>
    <span class="min-w-0 flex-1 break-words">{strings.sidebar.friends}</span>
    {#if incomingRequests > 0}{@render mentionPip(incomingRequests)}{/if}
  </button>
</div>
{#if client.conversations.length === 0}
  <!-- DESIGN.md §5: a short title, one sentence, one action (the header's "+" opens the same picker). -->
  <!-- A rounded well with a quiet star, its bulleted title, one sentence and the whole-width action. -->
  <div
    class="relative mt-md me-(--mw-component-channel-row-margin-inline) flex flex-col gap-(--mw-component-conversation-row-empty-gap) rounded-(--mw-component-conversation-row-empty-radius) bg-(--mw-component-conversation-row-empty-background) p-(--mw-component-conversation-row-empty-padding)"
  >
    <Icon
      name="star"
      class="absolute end-(--mw-component-conversation-row-empty-padding) top-(--mw-component-conversation-row-empty-padding) size-(--mw-component-conversation-row-empty-star-size) text-(--mw-component-conversation-row-empty-star) opacity-(--mw-component-conversation-row-empty-star-opacity)"
    />
    <h3 class="mw-bullet-heading pe-[calc(var(--mw-component-conversation-row-empty-star-size)+var(--mw-component-conversation-row-empty-gap))] type-category text-text-muted">{strings.sidebar.noConversationsTitle}</h3>
    <p class="type-body-sm text-text-secondary">{strings.sidebar.noConversations}</p>
    <Button variant="primary" icon="chat-circle" isFullWidth aria-haspopup="dialog" onclick={onnewmessage}>{strings.groups.newMessage}</Button>
  </div>
{:else}
  <ul class="mt-xs">
    {#each lists.recent as conversation (conversation.id)}
      {@render conversationRow(conversation)}
    {/each}
  </ul>
  {#if lists.archived.length > 0}
    <!-- Archived conversations (ADR-0070): a folding list under the recent ones, its rows quiet
         like a muted conversation's. A new message brings one back up. -->
    <h3 class="mt-(--mw-component-category-margin-top) me-(--mw-component-channel-row-margin-inline) flex ps-2xs">
      <button
        bind:this={archivedHeader}
        type="button"
        aria-expanded={archivedList.isOpen}
        aria-label={strings.conversations.archivedCount(lists.archived.length)}
        class="flex min-h-(--mw-component-category-add-round-size) min-w-0 flex-1 items-center gap-(--mw-component-category-title-gap) rounded-xs text-start type-button text-(--mw-component-category-text) transition-colors duration-(--mw-motion-duration-fast) ease-(--mw-motion-easing-standard) hover:text-(--mw-component-category-text-hover) focus-visible:focus-ring-inset pointer-coarse:min-h-(--mw-size-hit-web-min)"
        onclick={toggleArchivedList}
        onkeydown={(event) => {
          if ((event.key === "ArrowLeft" && archivedList.isOpen) || (event.key === "ArrowRight" && !archivedList.isOpen)) {
            event.preventDefault();
            toggleArchivedList();
          }
        }}
      >
        <Icon name={archivedList.isOpen ? "caret-down" : "caret-right"} class="size-(--mw-component-category-chevron-size) shrink-0" />
        <span class="min-w-0 break-words">{strings.conversations.archived}</span>
        <span aria-hidden="true" class="tabular-nums">{lists.archived.length}</span>
      </button>
    </h3>
    {#if archivedList.isOpen}
      <ul>
        {#each lists.archived as conversation (conversation.id)}
          {@render conversationRow(conversation)}
        {/each}
      </ul>
    {/if}
  {/if}
{/if}

<p class="sr-only" aria-live="polite">{announcement}</p>

{#snippet conversationRow(conversation: DirectMessageChannel)}
  {@const isSelected = conversation.id === client.selectedChannelId}
  {@const isArchived = conversation.is_archived === true}
  {@const isConversationMuted = isTargetMuted({ kind: "conversation", channelId: conversation.id })}
  {@const isQuiet = isConversationMuted || isArchived}
  {@const hasUnread = !isSelected && !isConversationMuted && client.hasUnread(conversation.id)}
  {@const mentionCount = isSelected || isConversationMuted ? 0 : client.mentionCount(conversation.id)}
  {@const others = otherParticipants(conversation, user?.id ?? null)}
  {@const [recipient] = others}
  {@const name = conversationDisplayName(conversation, user?.id ?? null)}
  {@const isGroup = isGroupConversation(conversation)}
  {@const memberCount = participantCount(conversation, user?.id ?? null)}
  {@const rowName = isGroup ? strings.groups.rowLabel(name, memberCount) : name}
  {@const leavesInstead = conversationRemoval(conversation, user?.id ?? null) === "leave-group"}
  <li class="group/row relative mt-(--mw-component-channel-row-pill-gap) me-(--mw-component-channel-row-margin-inline)">
    <!-- Right-click, long press or Shift+F10: the person's menu, or the group's. The status is
         cut out of the pill's own colour, which changes under the pointer and when open. The
         pebble is a sibling over the pill's end, so the row keeps hovering while it is pointed at. -->
    <button
      type="button"
      data-conversation-row={conversation.id}
      aria-current={isSelected ? "page" : undefined}
      aria-label={nameWithUnreadState(
        isConversationMuted ? strings.notifications.withMuted(rowName) : rowName,
        hasUnread,
        mentionCount,
      )}
      class={[
        pillRowClasses(isSelected, hasUnread, isQuiet),
        "pointer-coarse:min-h-(--mw-size-hit-web-min)",
        isSelected
          ? "[--conversation-ring:var(--mw-component-channel-row-pill-background-selected)]"
          : "[--conversation-ring:var(--mw-component-navigator-background)] group-hover/row:bg-(--mw-component-channel-row-pill-background-hover) group-hover/row:text-(--mw-component-channel-row-text-hover) group-hover/row:[--conversation-ring:var(--mw-component-channel-row-pill-background-hover)]",
      ]}
      onclick={() => selectConversation(conversation.id)}
      {@attach contextMenuTrigger((origin, invoker) => onopenmenu(conversation, recipient, origin, invoker))}
    >
      {#if isGroup}
        <!-- No presence on a group: its second line counts its people, as on Discord. -->
        <GroupAvatar people={others} sizeToken="--mw-component-conversation-row-pill-avatar-size" ringColorToken="--conversation-ring" />
      {:else if recipient}
        <Avatar
          user={recipient}
          sizeToken="--mw-component-conversation-row-pill-avatar-size"
          presence={client.presenceOf(recipient.id)}
          ringColorToken="--conversation-ring"
        />
      {/if}
      <span class="flex min-w-0 flex-1 flex-col py-(--mw-component-channel-row-pill-gap)">
        <span class="break-words">{name}</span>
        {#if isGroup}
          <span
            class={[
              "type-body-sm font-normal",
              isSelected ? "text-(--mw-component-channel-row-pill-text-selected)" : "text-(--mw-component-group-avatar-member-count-text)",
            ]}
          >
            {strings.groups.memberCount(memberCount)}
          </span>
        {/if}
      </span>
      <!-- The end keeps the pebble's room, so a name never runs under it; the marks there step
           aside while the pebble shows. -->
      <span
        class="flex min-w-(--mw-component-conversation-row-close-size) shrink-0 items-center justify-end gap-(--mw-component-channel-row-icon-gap) pointer-fine:group-hover/row:invisible pointer-fine:group-focus-within/row:invisible"
      >
        {#if isConversationMuted}{@render mutedMark()}{/if}
        {#if mentionCount > 0}{@render mentionPip(mentionCount)}{/if}
      </span>
    </button>
    <!-- Archive, or bring back; Shift+click deletes for everyone without asking (as Shift deletes a
         message), or leaves a group someone else owns. Shown under the pointer and on focus, as a
         channel's gear: invisible, it takes no click. On a touch screen it never shows (a touch on
         the row's end would archive it); the long press menu archives and deletes there. -->
    <button
      type="button"
      aria-label={isArchived ? strings.conversations.unarchive(name) : strings.conversations.archive(name)}
      title={leavesInstead
        ? isArchived
          ? strings.conversations.unarchiveHintInGroup
          : strings.conversations.archiveHintInGroup
        : isArchived
          ? strings.conversations.unarchiveHint
          : strings.conversations.archiveHint}
      class={[
        "absolute end-(--mw-component-conversation-row-close-inset-end) top-1/2 grid size-(--mw-component-conversation-row-close-size) -translate-y-1/2 place-items-center rounded-full transition-colors duration-(--mw-motion-duration-fast) ease-(--mw-motion-easing-standard) invisible group-hover/row:visible group-focus-within/row:visible pointer-coarse:hidden focus-visible:focus-ring",
        isSelected
          ? "bg-(--mw-component-conversation-row-close-background-selected) text-(--mw-component-conversation-row-close-icon-selected)"
          : "bg-(--mw-component-conversation-row-close-background) text-(--mw-component-conversation-row-close-icon) hover:text-(--mw-component-conversation-row-close-icon-hover)",
      ]}
      onclick={(event) => void archiveOrRemove(conversation, event)}
    >
      <Icon name={isArchived ? "arrow-bend-up-left" : "x"} class="size-(--mw-component-conversation-row-close-icon-size)" />
    </button>
  </li>
{/snippet}

<!-- Mentions and new messages at the pill's end: a red pip on its lip (owner's mockup 1A). The
     row's name says the count to screen readers. -->
{#snippet mentionPip(count: number)}
  <span
    aria-hidden="true"
    class="grid h-(--mw-component-channel-row-pip-size) min-w-(--mw-component-channel-row-pip-size) shrink-0 place-items-center rounded-full bg-(--mw-component-conversation-row-mention-pip-background) px-(--mw-component-channel-row-pip-padding-inline) type-badge font-extrabold text-(--mw-component-conversation-row-mention-pip-text) tabular-nums shadow-[0_var(--mw-component-channel-row-pip-lip-height)_0_0_var(--mw-component-conversation-row-mention-pip-lip)]"
    >{mentionBadgeText(count)}</span
  >
{/snippet}

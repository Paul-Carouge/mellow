<script lang="ts">
  import { strings } from "../i18n";
  import type { MellowClient } from "../lib/client.svelte";
  import type { DirectMessageChannel, PublicUser, Snowflake } from "../lib/protocol";
  import Avatar from "./Avatar.svelte";
  import Button from "./Button.svelte";
  import { contextMenuTrigger } from "./context-menu-trigger";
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
    {#each client.conversations as conversation (conversation.id)}
      {@const isSelected = conversation.id === client.selectedChannelId}
      {@const isConversationMuted = isTargetMuted({ kind: "conversation", channelId: conversation.id })}
      {@const hasUnread = !isSelected && !isConversationMuted && client.hasUnread(conversation.id)}
      {@const mentionCount = isSelected || isConversationMuted ? 0 : client.mentionCount(conversation.id)}
      {@const others = otherParticipants(conversation, user?.id ?? null)}
      {@const [recipient] = others}
      {@const name = conversationDisplayName(conversation, user?.id ?? null)}
      {@const isGroup = isGroupConversation(conversation)}
      {@const memberCount = participantCount(conversation, user?.id ?? null)}
      {@const rowName = isGroup ? strings.groups.rowLabel(name, memberCount) : name}
      <li class="mt-(--mw-component-channel-row-pill-gap) me-(--mw-component-channel-row-margin-inline)">
        <!-- Right-click, long press or Shift+F10: the person's menu, or the group's. The status is
             cut out of the pill's own colour, which changes under the pointer and when open. -->
        <button
          type="button"
          aria-current={isSelected ? "page" : undefined}
          aria-label={nameWithUnreadState(
            isConversationMuted ? strings.notifications.withMuted(rowName) : rowName,
            hasUnread,
            mentionCount,
          )}
          class={[
            pillRowClasses(isSelected, hasUnread, isConversationMuted),
            "pointer-coarse:min-h-(--mw-size-hit-web-min)",
            isSelected
              ? "[--conversation-ring:var(--mw-component-channel-row-pill-background-selected)]"
              : "[--conversation-ring:var(--mw-component-navigator-background)] hover:[--conversation-ring:var(--mw-component-channel-row-pill-background-hover)]",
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
          {#if isConversationMuted}{@render mutedMark()}{/if}
          {#if mentionCount > 0}{@render mentionPip(mentionCount)}{/if}
        </button>
      </li>
    {/each}
  </ul>
{/if}

<!-- Mentions and new messages at the pill's end: a red pip on its lip (owner's mockup 1A). The
     row's name says the count to screen readers. -->
{#snippet mentionPip(count: number)}
  <span
    aria-hidden="true"
    class="grid h-(--mw-component-channel-row-pip-size) min-w-(--mw-component-channel-row-pip-size) shrink-0 place-items-center rounded-full bg-(--mw-component-conversation-row-mention-pip-background) px-(--mw-component-channel-row-pip-padding-inline) type-badge font-extrabold text-(--mw-component-conversation-row-mention-pip-text) tabular-nums shadow-[0_var(--mw-component-channel-row-pip-lip-height)_0_0_var(--mw-component-conversation-row-mention-pip-lip)]"
    >{mentionBadgeText(count)}</span
  >
{/snippet}

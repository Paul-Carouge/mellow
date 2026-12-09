<script lang="ts">
  import { strings } from "../i18n";
  import { type MellowClient, describeError } from "../lib/client.svelte";
  import type { DirectMessageChannel, PublicUser, Snowflake } from "../lib/protocol";
  import { archiveMenuHandler } from "./conversation-actions";
  import LazyComponent from "./LazyComponent.svelte";
  import ContextMenu, { type ContextMenuOutcome } from "./ContextMenu.svelte";
  import {
    type MenuItemHandler,
    type PersonMenuAction,
    copyIdentifier,
    menuEntries,
    personMenuActions,
  } from "./context-menus";
  import { displayName } from "./format";
  import type { MenuOrigin } from "./menu-placement";
  import { isTargetMuted, notificationMenuHandler } from "./notification-preferences.svelte";
  import { openProfileModal } from "./profile-surfaces.svelte";
  import Icon from "./Icon.svelte";
  import RangeField from "./RangeField.svelte";
  import RelationshipConfirmDialog from "./RelationshipConfirmDialog.svelte";
  import { MAXIMUM_VOLUME_PERCENT, MINIMUM_VOLUME_PERCENT } from "../lib/voice-settings";

  // A person's context menu (DESIGN.md §6.33): a member row, a message's author, a friend row, a
  // one-to-one conversation's row, the profile modal's More button. Friend requests and Unblock wait in the menu; Remove friend and
  // Block ask first in the destructive dialog of DESIGN.md §8, as in the Friends space.
  interface Props {
    client: MellowClient;
    /** The profile modal's More menu: no "Profile", and nothing its buttons already do (DESIGN.md §5.7.1). */
    isInProfile?: boolean;
    /** After "Message" opened the conversation (the composer takes focus, an overlay closes). */
    onopenedconversation: () => void;
    /** Where focus goes when the person's row left meanwhile (a friend removed or blocked). */
    fallbackFocus?: () => void;
  }

  let { client, isInProfile = false, onopenedconversation, fallbackFocus }: Props = $props();

  let menu = $state<ContextMenu | null>(null);
  let target = $state<{
    user: PublicUser;
    invoker: HTMLElement;
    canOpenConversation: boolean;
    conversationChannelId: Snowflake | null;
    isInVoice: boolean;
  } | null>(null);
  let confirming = $state<{ action: "remove" | "block"; user: PublicUser; invoker: HTMLElement } | null>(null);
  let deleting = $state<{ conversation: DirectMessageChannel; invoker: HTMLElement } | null>(null);

  function conversationOf(channelId: Snowflake | null): DirectMessageChannel | undefined {
    return channelId === null ? undefined : client.conversations.find((conversation) => conversation.id === channelId);
  }
  let announcement = $state("");

  const entries = $derived.by(() => {
    if (!target) {
      return [];
    }
    const { user, invoker, conversationChannelId } = target;
    const lines = personMenuActions({
      isSelf: user.id === client.user?.id,
      relationship: client.relationshipByUserId.get(user.id)?.kind ?? null,
      canShowProfile: !isInProfile,
      isInProfile,
      canOpenConversation: target.canOpenConversation,
      conversationChannel: conversationChannelId !== null,
      isConversationMuted:
        conversationChannelId !== null && isTargetMuted({ kind: "conversation", channelId: conversationChannelId }),
      isConversationArchived: conversationOf(conversationChannelId)?.is_archived === true,
    });
    return menuEntries(lines, (action) => handlerOf(action, user, invoker, conversationChannelId));
  });

  /** Opens the menu about `user`; `false` when there is no menu to show (never: the ID is always there). */
  export function openFor(
    user: PublicUser,
    origin: MenuOrigin,
    invoker: HTMLElement,
    options: { canOpenConversation?: boolean; conversationChannelId?: Snowflake; isInVoice?: boolean } = {},
  ): boolean {
    target = {
      user,
      invoker,
      canOpenConversation: options.canOpenConversation ?? true,
      conversationChannelId: options.conversationChannelId ?? null,
      isInVoice: options.isInVoice ?? false,
    };
    menu?.open(origin, invoker);
    return true;
  }

  async function waitFor(change: () => Promise<unknown>, done: string, failed: string): Promise<ContextMenuOutcome> {
    try {
      await change();
      return { announcement: done };
    } catch (error) {
      return { error: describeError(error, failed) };
    }
  }

  function handlerOf(
    action: PersonMenuAction,
    user: PublicUser,
    invoker: HTMLElement,
    conversationChannelId: Snowflake | null,
  ): MenuItemHandler {
    const person = displayName(user);
    switch (action) {
      case "profile":
        return { onselect: () => openProfileModal(user, invoker) };
      case "message":
        return {
          onselectAndWait: async () => {
            try {
              await client.openDirectMessage(user.id);
            } catch (error) {
              return { error: describeError(error, strings.members.openConversationFailed) };
            }
            onopenedconversation();
            return { announcement: "" };
          },
        };
      case "add-friend":
        return {
          onselectAndWait: async () => {
            try {
              const relationship = await client.sendFriendRequest({ username: user.username });
              return {
                announcement:
                  relationship.kind === "friend" ? strings.friends.acceptedTheirs(person) : strings.friends.sent(person),
              };
            } catch (error) {
              return { error: describeError(error, strings.members.friendRequestFailed) };
            }
          },
        };
      case "accept-request":
        return {
          onselectAndWait: () =>
            waitFor(() => client.acceptFriendRequest(user.id), strings.friends.accepted(person), strings.friends.acceptFailed(person)),
        };
      case "ignore-request":
        return {
          onselectAndWait: () =>
            waitFor(() => client.removeRelationship(user.id), strings.friends.ignored(person), strings.friends.ignoreFailed(person)),
        };
      case "cancel-request":
        return {
          onselectAndWait: () =>
            waitFor(() => client.removeRelationship(user.id), strings.friends.cancelled(person), strings.friends.cancelFailed(person)),
        };
      case "unblock":
        return {
          onselectAndWait: () =>
            waitFor(() => client.removeRelationship(user.id), strings.friends.unblocked(person), strings.friends.unblockFailed(person)),
        };
      case "copy-user-id":
        return { onselectAndWait: () => copyIdentifier(user.id, strings.contextMenu.userIdCopied) };
      case "copy-channel-id":
        return {
          onselectAndWait: () => copyIdentifier(conversationChannelId ?? "", strings.contextMenu.channelIdCopied),
        };
      case "archive-conversation":
      case "unarchive-conversation":
      case "delete-conversation": {
        // Only on a conversation's row, where `conversationChannelId` is set.
        const conversation = conversationOf(conversationChannelId);
        if (!conversation) {
          return { onselect: () => {} };
        }
        return action === "delete-conversation"
          ? { onselect: () => (deleting = { conversation, invoker }) }
          : archiveMenuHandler(client, conversation);
      }
      case "remove-friend":
        return { onselect: () => (confirming = { action: "remove", user, invoker }) };
      case "block":
        return { onselect: () => (confirming = { action: "block", user, invoker }) };
      case "mute":
      case "unmute":
      case "notification-settings":
        // Only on a conversation's row, where `conversationChannelId` is set.
        return notificationMenuHandler(action, { kind: "conversation", channelId: conversationChannelId ?? "" }, person);
    }
  }
</script>

{#snippet voiceControls()}
  <!-- Someone in a voice channel, not you: Discord's user volume and local mute, kept in this browser. -->
  {#if target?.isInVoice && target.user.id !== client.user?.id}
    {@const userId = target.user.id}
    {@const setting = client.voice.personSetting(userId)}
    <div class="px-(--mw-component-context-menu-item-padding-inline) pt-2xs">
      <RangeField
        label={strings.voice.userVolume}
        value={setting.volumePercent}
        min={MINIMUM_VOLUME_PERCENT}
        max={MAXIMUM_VOLUME_PERCENT}
        valueText={strings.voiceSettings.percent}
        inputAttributes={{ "data-menu-control": "" }}
        oninput={(value) => client.voice.setPersonVolume(userId, value)}
      />
    </div>
    <!-- A checkbox item stays open, so the change can be heard and undone at once. -->
    <button
      type="button"
      role="menuitemcheckbox"
      aria-checked={setting.isLocallyMuted}
      class="mw-menu-row min-h-(--mw-component-context-menu-item-height) type-menu-item focus-visible:focus-ring-inset pointer-coarse:min-h-(--mw-size-hit-web-min)"
      onclick={() => client.voice.togglePersonMuted(userId)}
    >
      <span class="mw-menu-disc"><Icon name="speaker-slash" class="size-(--mw-component-context-menu-item-disc-icon-size)" /></span>
      <span class="min-w-0 flex-1">{strings.voice.muteForMe}</span>
      <!-- A knob, a hole when off and ticked when on: a checkbox reads as one, not as another action. -->
      <span class="mw-menu-knob"><Icon name="check" class="size-(--mw-component-user-panel-menu-check-icon-size)" /></span>
    </button>
    <hr class="mw-dot-rule mx-sm my-2xs shrink-0 border-0" />
  {/if}
{/snippet}

<ContextMenu
  bind:this={menu}
  label={target ? strings.contextMenu.actionsFor(displayName(target.user)) : strings.members.profile}
  {entries}
  header={voiceControls}
  {fallbackFocus}
/>

{#if confirming}
  {@const pending = confirming}
  <RelationshipConfirmDialog
    {client}
    action={pending.action}
    user={pending.user}
    onclose={() => (confirming = null)}
    ondone={(sentence) => (announcement = sentence)}
    fallbackFocus={() => (pending.invoker.isConnected ? pending.invoker.focus() : fallbackFocus?.())}
  />
{/if}

{#if deleting}
  {@const pending = deleting}
  <!-- Rare: loads on first use. -->
  <LazyComponent load={() => import("./DeleteConversationDialog.svelte")} onclose={() => (deleting = null)}>
    {#snippet children({ default: DeleteConversationDialog })}
      <DeleteConversationDialog
        {client}
        conversation={pending.conversation}
        onclose={() => (deleting = null)}
        ondone={(sentence) => (announcement = sentence)}
        fallbackFocus={() => (pending.invoker.isConnected ? pending.invoker.focus() : fallbackFocus?.())}
      />
    {/snippet}
  </LazyComponent>
{/if}

<p class="sr-only" aria-live="polite">{announcement}</p>

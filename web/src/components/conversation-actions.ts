// Archiving and deleting a conversation from its row's pebble or its menu (ADR-0070): what each
// does and the sentence read out afterwards.

import { strings } from "../i18n";
import { type MellowClient, describeError } from "../lib/client.svelte";
import { conversationRemoval } from "../lib/conversations";
import type { DirectMessageChannel } from "../lib/protocol";
import type { ContextMenuOutcome } from "./ContextMenu.svelte";
import type { MenuItemHandler } from "./context-menus";
import { conversationDisplayName } from "./group-conversations";
import { forgetConversationNotificationSettings } from "./notification-preferences.svelte";

function nameOf(client: MellowClient, conversation: DirectMessageChannel): string {
  return conversationDisplayName(conversation, client.user?.id ?? null);
}

/** Archives the conversation, or brings it back; answers the sentence to read out. */
export async function toggleArchived(client: MellowClient, conversation: DirectMessageChannel): Promise<ContextMenuOutcome> {
  const isArchived = conversation.is_archived === true;
  try {
    await client.setConversationArchived(conversation.id, !isArchived);
  } catch (error) {
    return {
      error: describeError(error, isArchived ? strings.conversations.unarchiveFailed : strings.conversations.archiveFailed),
    };
  }
  const name = nameOf(client, conversation);
  return { announcement: isArchived ? strings.conversations.unarchivedDone(name) : strings.conversations.archivedDone(name) };
}

/**
 * Shift+click on the pebble: deletes it for everyone without asking, as Shift deletes a message at
 * once, or leaves a group someone else owns. Answers the sentence to read out, or `null` when the
 * open conversation closed (the shell reads that one out).
 */
export async function removeAtOnce(client: MellowClient, conversation: DirectMessageChannel): Promise<string | null> {
  const name = nameOf(client, conversation);
  const removal = conversationRemoval(conversation, client.user?.id ?? null);
  const wasOpen = client.selectedGuildId === null && client.selectedChannelId === conversation.id;
  try {
    await client.removeConversation(conversation.id);
  } catch (error) {
    return describeError(error, removal === "leave-group" ? strings.groups.leaveFailed : strings.conversations.deleteFailed);
  }
  if (removal === "delete-for-everyone") {
    forgetConversationNotificationSettings(conversation.id);
  }
  if (wasOpen) {
    return null;
  }
  return removal === "leave-group" ? strings.groups.left(name) : strings.conversations.deleted(name);
}

/** "Archive" or "Unarchive" in a conversation's menu. */
export function archiveMenuHandler(client: MellowClient, conversation: DirectMessageChannel): MenuItemHandler {
  return { onselectAndWait: () => toggleArchived(client, conversation) };
}

// Archiving and deleting conversations (ADR-0070): the rules the instance applies, so the list and
// the row's pebble act without asking it first. Pure.

import type { DirectMessageChannel, Snowflake } from "./protocol";

/** What "delete" does: for everyone, or, in a group the user does not own, leaving it (ADR-0026). */
export type ConversationRemoval = "delete-for-everyone" | "leave-group";

/** Either person deletes a one-to-one conversation; only a group's owner deletes the group. */
export function conversationRemoval(
  conversation: DirectMessageChannel,
  currentUserId: Snowflake | null,
): ConversationRemoval {
  return conversation.owner_id !== undefined && conversation.owner_id !== currentUserId
    ? "leave-group"
    : "delete-for-everyone";
}

/** The list in its two parts, each keeping its order: recent ones first, then those archived. */
export function recentAndArchived(conversations: readonly DirectMessageChannel[]): {
  recent: DirectMessageChannel[];
  archived: DirectMessageChannel[];
} {
  const recent: DirectMessageChannel[] = [];
  const archived: DirectMessageChannel[] = [];
  for (const conversation of conversations) {
    (conversation.is_archived === true ? archived : recent).push(conversation);
  }
  return { recent, archived };
}

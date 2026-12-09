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

/** What a click on a row's pebble does (ADR-0070). */
export type PebbleClickAction = "ignore" | "toggle-archive" | "remove";

/**
 * `clickCount` is the event's `detail`: 0 for a key (Enter or Space), which never removes; 1 for a
 * pointer's click, which removes with Shift; more for the later clicks of a double click, which
 * would land on the row that moved up into the pebble's place, and do nothing.
 */
export function pebbleClickAction(clickCount: number, isShiftHeld: boolean): PebbleClickAction {
  if (clickCount > 1) {
    return "ignore";
  }
  return isShiftHeld && clickCount === 1 ? "remove" : "toggle-archive";
}

/** The row focus goes to when `id` leaves the list: the next one, else the previous, else none. */
export function neighbourOf(ids: readonly Snowflake[], id: Snowflake): Snowflake | null {
  const index = ids.indexOf(id);
  if (index === -1) {
    return null;
  }
  return ids[index + 1] ?? ids[index - 1] ?? null;
}

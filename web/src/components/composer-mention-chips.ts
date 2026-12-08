// The people a draft mentions, shown in the composer as the chips the message will show (DESIGN.md
// §5.5, owner's validated mockup of 2026-12-08). The text keeps "@name" as typed and sent: the
// chips are drawn under the field, and Backspace takes a chip away whole.

import type { PublicUser } from "../lib/protocol";
import { findCodeSpans } from "./markdown";
import { type MentionablePeople, splitMentions } from "./mentions";

/** A mention of a person in the draft, from the "@" to the end of the name. */
export interface ComposerMentionChip {
  start: number;
  end: number;
  user: PublicUser;
}

/** The draft's mentions of people, outside code, in order. */
export function composerMentionChips(text: string, people: MentionablePeople): ComposerMentionChip[] {
  if (!text.includes("@") || people.size === 0) {
    return [];
  }
  const chips: ComposerMentionChip[] = [];
  const addChipsOf = (from: number, to: number) => {
    let offset = from;
    for (const segment of splitMentions(text.slice(from, to), people)) {
      if (segment.kind === "mention") {
        chips.push({ start: offset, end: offset + segment.text.length, user: segment.user });
      }
      offset += segment.text.length;
    }
  };
  let readUpTo = 0;
  // In increasing order of start: the scan runs forward.
  for (const [start, span] of findCodeSpans(text)) {
    addChipsOf(readUpTo, start);
    readUpTo = span.end;
  }
  addChipsOf(readUpTo, text.length);
  return chips;
}

/**
 * The chip a key deletes whole: Backspace with the caret after a chip's first character, Delete
 * with it before its last. Null for a selection, which deletes as usual.
 */
export function mentionChipDeletedByKey(
  chips: readonly ComposerMentionChip[],
  key: string,
  selectionStart: number,
  selectionEnd: number,
): ComposerMentionChip | null {
  if (selectionStart !== selectionEnd) {
    return null;
  }
  const caret = selectionStart;
  if (key === "Backspace") {
    return chips.find((chip) => chip.start < caret && caret <= chip.end) ?? null;
  }
  if (key === "Delete") {
    return chips.find((chip) => chip.start <= caret && caret < chip.end) ?? null;
  }
  return null;
}

import { describe, expect, it } from "vitest";

import type { PublicUser } from "../lib/protocol";
import { composerMentionChips, mentionChipDeletedByKey } from "./composer-mention-chips";
import { mentionablePeople } from "./mentions";

const bruno: PublicUser = { id: "1", username: "bruno", display_name: "bruno" };
const elodie: PublicUser = { id: "2", username: "Élodie Martin", display_name: "Élodie Martin" };
const people = mentionablePeople([bruno, elodie]);

describe("composerMentionChips", () => {
  it("finds each person mentioned, names with spaces included", () => {
    expect(composerMentionChips("hi @bruno and @Élodie Martin!", people)).toEqual([
      { start: 3, end: 9, user: bruno },
      { start: 14, end: 28, user: elodie },
    ]);
  });

  it("leaves mentions in code and unknown names as text", () => {
    expect(composerMentionChips("`@bruno` @nobody @bruno", people)).toEqual([{ start: 17, end: 23, user: bruno }]);
  });
});

describe("mentionChipDeletedByKey", () => {
  const chips = composerMentionChips("hi @bruno ok", people);

  it("takes the whole chip with Backspace after it or inside it", () => {
    expect(mentionChipDeletedByKey(chips, "Backspace", 9, 9)).toEqual(chips[0]);
    expect(mentionChipDeletedByKey(chips, "Backspace", 5, 5)).toEqual(chips[0]);
    expect(mentionChipDeletedByKey(chips, "Backspace", 3, 3)).toBeNull();
    expect(mentionChipDeletedByKey(chips, "Backspace", 10, 10)).toBeNull();
  });

  it("takes it with Delete before it, and leaves selections and other keys alone", () => {
    expect(mentionChipDeletedByKey(chips, "Delete", 3, 3)).toEqual(chips[0]);
    expect(mentionChipDeletedByKey(chips, "Delete", 9, 9)).toBeNull();
    expect(mentionChipDeletedByKey(chips, "Backspace", 3, 9)).toBeNull();
    expect(mentionChipDeletedByKey(chips, "a", 9, 9)).toBeNull();
  });
});

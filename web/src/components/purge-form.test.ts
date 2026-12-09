import { describe, expect, it } from "vitest";

import { MAXIMUM_PURGE_CONTAINS_LENGTH, type PublicUser } from "../lib/protocol";
import {
  DEFAULT_PURGE_COUNT,
  emptyPurgeDraft,
  purgeAuthorOf,
  purgeDraftProblems,
  purgePreviewKey,
  purgeRequestOf,
} from "./purge-form";

const HOUR = 3_600_000;

function person(id: string, username: string, displayName: string): PublicUser {
  return { id, username, display_name: displayName };
}

describe("purge form", () => {
  it("counts again for another period, never for the time alone", () => {
    const anyone = { kind: "anyone" } as const;
    const keys = [0, 1, 24, 168].map((periodHours) => purgePreviewKey({ ...emptyPurgeDraft(), periodHours }, anyone));
    expect(new Set(keys).size).toBe(4);
    expect(purgePreviewKey({ ...emptyPurgeDraft(), count: "0" }, anyone)).toBeNull();
  });

  it("finds the author by unique name, then by a display name only one has", () => {
    const people = [person("1", "ana", "Ana"), person("2", "bob", "Léa"), person("3", "chloe", "Léa"), person("4", "léa", "Dan")];
    expect(purgeAuthorOf("  ", people)).toEqual({ kind: "anyone" });
    expect(purgeAuthorOf("@ANA", people)).toEqual({ kind: "found", id: "1" });
    expect(purgeAuthorOf("Lea", people)).toEqual({ kind: "found", id: "4" });
    expect(purgeAuthorOf("dan", people)).toEqual({ kind: "found", id: "4" });
    expect(purgeAuthorOf("eve", people)).toEqual({ kind: "unknown" });
    expect(purgeAuthorOf("léa", [people[1]!, people[2]!])).toEqual({ kind: "unknown" });
    expect(purgeAuthorOf("léa", [people[1]!, people[1]!])).toEqual({ kind: "found", id: "2" });
  });

  it("turns a draft into its request once nothing is wrong", () => {
    const draft = { ...emptyPurgeDraft(), count: " 20 ", contains: "  spam ", hasLink: true, periodHours: 24 };
    expect(purgeRequestOf(draft, { kind: "found", id: "9" }, 100 * HOUR, true)).toEqual({
      limit: 20,
      author_id: "9",
      contains: "spam",
      has_link: true,
      has_file: false,
      newer_than_unix_milliseconds: 76 * HOUR,
      dry_run: true,
    });
    expect(purgeRequestOf(emptyPurgeDraft(), { kind: "anyone" }, 0, false)).toEqual({
      limit: DEFAULT_PURGE_COUNT,
      has_link: false,
      has_file: false,
      dry_run: false,
    });
    for (const count of ["0", "501", "ten", "2.5", ""]) {
      const wrong = { ...emptyPurgeDraft(), count };
      expect(purgeDraftProblems(wrong, { kind: "anyone" }).isCountInvalid).toBe(true);
      expect(purgeRequestOf(wrong, { kind: "anyone" }, 0, false)).toBeNull();
    }
    const tooLong = { ...emptyPurgeDraft(), contains: "a".repeat(MAXIMUM_PURGE_CONTAINS_LENGTH + 1) };
    expect(purgeDraftProblems(tooLong, { kind: "anyone" }).isContainsTooLong).toBe(true);
    expect(purgeDraftProblems(emptyPurgeDraft(), { kind: "unknown" }).isAuthorUnknown).toBe(true);
  });
});

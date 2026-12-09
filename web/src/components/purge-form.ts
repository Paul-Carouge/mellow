// The "/clear" dialog's rules (ADR-0068), as client-core's `purge_form` for the desktop: what the
// instance would refuse, said before asking, the author typed by name, and the request a draft
// becomes, for the preview and for the purge itself.

import { foldForSearch } from "../lib/search-text";
import {
  MAXIMUM_PURGED_MESSAGES,
  MAXIMUM_PURGE_CONTAINS_LENGTH,
  type PublicUser,
  type PurgeMessagesRequest,
  type Snowflake,
} from "../lib/protocol";
import { characterCount } from "./poll-form";

/** How many a new purge deletes: a screenful of spam, well under the cap. */
export const DEFAULT_PURGE_COUNT = 50;
/** "Sent": any time, the last hour, day or week. 0 is any time. */
export const PURGE_PERIODS_IN_HOURS = [0, 1, 24, 168] as const;
const HOUR_MILLISECONDS = 3_600_000;

export interface PurgeDraft {
  /** As typed: a whole number from 1 to `MAXIMUM_PURGED_MESSAGES`. */
  count: string;
  /** A member's name as typed, with or without "@"; empty for anyone. */
  author: string;
  contains: string;
  hasLink: boolean;
  hasFile: boolean;
  /** One of `PURGE_PERIODS_IN_HOURS`. */
  periodHours: number;
}

export function emptyPurgeDraft(): PurgeDraft {
  return { count: String(DEFAULT_PURGE_COUNT), author: "", contains: "", hasLink: false, hasFile: false, periodHours: 0 };
}

/** Who the typed name is: anyone (nothing typed), someone, or no one known (or two sharing a display name). */
export type PurgeAuthor = { kind: "anyone" } | { kind: "found"; id: Snowflake } | { kind: "unknown" };

/**
 * The person `typed` names among `people` (the server's members and the channel's authors): their
 * unique name first (ADR-0048), else a display name only one of them has; case and accents
 * ignored, a leading "@" too.
 */
export function purgeAuthorOf(typed: string, people: Iterable<PublicUser>): PurgeAuthor {
  const trimmed = typed.trim();
  const folded = foldForSearch((trimmed.startsWith("@") ? trimmed.slice(1) : trimmed).trim());
  if (folded === "") {
    return { kind: "anyone" };
  }
  const byDisplayName = new Set<Snowflake>();
  for (const person of people) {
    if (foldForSearch(person.username) === folded) {
      return { kind: "found", id: person.id };
    }
    if (foldForSearch(person.display_name) === folded) {
      byDisplayName.add(person.id);
    }
  }
  const [only] = byDisplayName;
  return byDisplayName.size === 1 && only !== undefined ? { kind: "found", id: only } : { kind: "unknown" };
}

export interface PurgeDraftProblems {
  isCountInvalid: boolean;
  isAuthorUnknown: boolean;
  isContainsTooLong: boolean;
}

export function hasPurgeDraftProblems(problems: PurgeDraftProblems): boolean {
  return problems.isCountInvalid || problems.isAuthorUnknown || problems.isContainsTooLong;
}

function countOf(draft: PurgeDraft): number | null {
  const typed = draft.count.trim();
  if (!/^\+?\d+$/u.test(typed)) {
    return null;
  }
  const count = Number(typed);
  return count >= 1 && count <= MAXIMUM_PURGED_MESSAGES ? count : null;
}

export function purgeDraftProblems(draft: PurgeDraft, author: PurgeAuthor): PurgeDraftProblems {
  return {
    isCountInvalid: countOf(draft) === null,
    isAuthorUnknown: author.kind === "unknown",
    isContainsTooLong: characterCount(draft.contains) > MAXIMUM_PURGE_CONTAINS_LENGTH,
  };
}

/** What is asked, once the draft has no problem: `dryRun` for the preview. The period counts back from `now`. */
export function purgeRequestOf(
  draft: PurgeDraft,
  author: PurgeAuthor,
  nowUnixMilliseconds: number,
  dryRun: boolean,
): PurgeMessagesRequest | null {
  const count = countOf(draft);
  if (count === null || hasPurgeDraftProblems(purgeDraftProblems(draft, author))) {
    return null;
  }
  const contains = draft.contains.trim();
  return {
    limit: count,
    ...(author.kind === "found" ? { author_id: author.id } : {}),
    ...(contains === "" ? {} : { contains }),
    has_link: draft.hasLink,
    has_file: draft.hasFile,
    ...(draft.periodHours > 0
      ? { newer_than_unix_milliseconds: Math.max(0, nowUnixMilliseconds - draft.periodHours * HOUR_MILLISECONDS) }
      : {}),
    dry_run: dryRun,
  };
}

/**
 * The question the preview counts, as text, `null` while the draft has a problem. It leaves the time
 * out (a question asked again a minute later is the same) but keeps the period, which the request
 * built at time zero no longer tells apart.
 */
export function purgePreviewKey(draft: PurgeDraft, author: PurgeAuthor): string | null {
  const request = purgeRequestOf(draft, author, 0, true);
  return request === null ? null : JSON.stringify([request, draft.periodHours]);
}

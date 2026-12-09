// The role menu dialog's rules (ADR-0069): what the instance would refuse, said before sending,
// counted as it counts (Unicode scalar values, trimmed). Which roles may be offered is the
// instance's permission function; `canGrantWithoutModeration` mirrors it to offer only those.

import {
  MAXIMUM_ROLE_MENU_DESCRIPTION_LENGTH,
  MAXIMUM_ROLE_MENU_OPTIONS,
  MAXIMUM_ROLE_MENU_OPTION_LABEL_LENGTH,
  MAXIMUM_ROLE_MENU_TITLE_LENGTH,
  type NewRoleMenu,
  type Role,
  type RoleMenu,
  type RoleMenuMode,
  type Snowflake,
} from "../lib/protocol";
import { characterCount } from "./poll-form";

export interface RoleMenuOptionDraft {
  /** Stays with its row, so a removed row takes its own fields and focus with it. */
  key: number;
  roleId: Snowflake;
  label: string;
  /** A reaction key, or `null` for none. */
  emoji: string | null;
}

export interface RoleMenuDraft {
  title: string;
  description: string;
  mode: RoleMenuMode;
  options: RoleMenuOptionDraft[];
}

type LengthProblem = "empty" | "tooLong" | null;

export interface RoleMenuOptionProblems {
  label: LengthProblem;
  /** The writer may not offer this role (a moderation power, or at or above their rank). */
  isRoleNotGrantable: boolean;
  isRoleRepeated: boolean;
}

export interface RoleMenuDraftProblems {
  title: LengthProblem;
  isDescriptionTooLong: boolean;
  hasNoOption: boolean;
  /** One per row. */
  options: RoleMenuOptionProblems[];
}

function lengthProblem(text: string, maximum: number): LengthProblem {
  const length = characterCount(text);
  return length === 0 ? "empty" : length > maximum ? "tooLong" : null;
}

function optionDraftOf(role: Role, key: number): RoleMenuOptionDraft {
  return { key, roleId: role.id, label: role.name, emoji: null };
}

/**
 * The menu being edited as it was when the dialog opened, its options whose role is gone left out
 * (the instance dropped them too); a new menu starts with the highest role `grantable` offers.
 */
export function roleMenuDraftOf(
  menu: RoleMenu | null,
  knownRoleIds: ReadonlySet<Snowflake>,
  grantable: readonly Role[],
): RoleMenuDraft {
  if (menu) {
    return {
      title: menu.title,
      description: menu.description ?? "",
      mode: menu.mode,
      options: menu.options
        .filter((option) => knownRoleIds.has(option.role_id))
        .map((option, index) => ({ key: index, roleId: option.role_id, label: option.label, emoji: option.emoji ?? null })),
    };
  }
  const first = grantable[0];
  return { title: "", description: "", mode: "multiple", options: first ? [optionDraftOf(first, 0)] : [] };
}

export function roleMenuDraftProblems(
  draft: RoleMenuDraft,
  isGrantable: (roleId: Snowflake) => boolean,
): RoleMenuDraftProblems {
  return {
    title: lengthProblem(draft.title, MAXIMUM_ROLE_MENU_TITLE_LENGTH),
    isDescriptionTooLong: characterCount(draft.description) > MAXIMUM_ROLE_MENU_DESCRIPTION_LENGTH,
    hasNoOption: draft.options.length === 0,
    options: draft.options.map((option, index) => ({
      label: lengthProblem(option.label, MAXIMUM_ROLE_MENU_OPTION_LABEL_LENGTH),
      isRoleNotGrantable: !isGrantable(option.roleId),
      isRoleRepeated: draft.options.findIndex((other) => other.roleId === option.roleId) !== index,
    })),
  };
}

export function hasRoleMenuDraftProblems(problems: RoleMenuDraftProblems): boolean {
  return (
    problems.title !== null ||
    problems.isDescriptionTooLong ||
    problems.hasNoOption ||
    problems.options.length > MAXIMUM_ROLE_MENU_OPTIONS ||
    problems.options.some((option) => option.label !== null || option.isRoleNotGrantable || option.isRoleRepeated)
  );
}

/** What is sent, once the draft has no problem. */
export function newRoleMenuOf(draft: RoleMenuDraft): NewRoleMenu {
  const description = draft.description.trim();
  return {
    title: draft.title.trim(),
    ...(description === "" ? {} : { description }),
    mode: draft.mode,
    options: draft.options.map((option) => ({
      role_id: option.roleId,
      label: option.label.trim(),
      ...(option.emoji === null ? {} : { emoji: option.emoji }),
    })),
  };
}

/** The roles a row's picker lists: those `grantable` not chosen in another row, its own first if it is not one. */
export function rolesOfferedInRow(
  draft: RoleMenuDraft,
  rowIndex: number,
  grantable: readonly Role[],
  knownRoles: ReadonlyMap<Snowflake, Role>,
): Role[] {
  const own = draft.options[rowIndex]?.roleId;
  const takenElsewhere = new Set(draft.options.filter((_, index) => index !== rowIndex).map((option) => option.roleId));
  const offered = grantable.filter((role) => !takenElsewhere.has(role.id));
  const ownRole = own === undefined ? undefined : knownRoles.get(own);
  return ownRole && !offered.includes(ownRole) ? [ownRole, ...offered] : offered;
}

/** A new row on the highest grantable role not in the menu yet; `null` when full or none is left. */
export function addedOptionDraft(draft: RoleMenuDraft, grantable: readonly Role[], key: number): RoleMenuOptionDraft | null {
  if (draft.options.length >= MAXIMUM_ROLE_MENU_OPTIONS) {
    return null;
  }
  const chosen = new Set(draft.options.map((option) => option.roleId));
  const next = grantable.find((role) => !chosen.has(role.id));
  return next ? optionDraftOf(next, key) : null;
}

/** A row's label once its role changes: the new role's name, unless the writer had written their own. */
export function labelAfterRoleChange(label: string, previousRoleName: string | undefined, nextRoleName: string): string {
  return label.trim() === "" || label === previousRoleName ? nextRoleName : label;
}

/** The modes this version knows; a newer server's mode reads as `unknown` (an inert card). */
export function knownRoleMenuMode(mode: string): RoleMenuMode {
  return mode === "multiple" || mode === "single" || mode === "verification" ? mode : "unknown";
}

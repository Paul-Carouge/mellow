// How a checklist, a progress bar (ADR-0047) or a role menu (ADR-0069) reads where its card does
// not show: the one line that stands for it where a message is quoted, and its look while still in
// the outbox.

import { strings } from "../i18n";
import type {
  Checklist,
  Message,
  NewChecklist,
  NewProgressBar,
  NewRoleMenu,
  ProgressBar,
  RoleMenu,
} from "../lib/protocol";

/** "Checklist: Release", "Progress: Migration" or "Role menu: Colours"; `null` for any other message. */
export function trackerSummary(message: Pick<Message, "checklist" | "progress_bar" | "role_menu">): string | null {
  if (message.checklist) {
    return strings.checklists.summary(message.checklist.title);
  }
  if (message.progress_bar) {
    return strings.progressBars.summary(message.progress_bar.label);
  }
  return message.role_menu ? strings.roleMenus.summary(message.role_menu.title) : null;
}

/** A checklist still in the outbox, shown as it will arrive: nothing ticked. */
export function pendingChecklistPreview(checklist: NewChecklist): Checklist {
  return {
    title: checklist.title,
    items: checklist.items.map((text, index) => ({ id: index + 1, text })),
    revision: 0,
  };
}

export function pendingProgressBarPreview(bar: NewProgressBar): ProgressBar {
  return { ...bar, revision: 0 };
}

export function pendingRoleMenuPreview(roleMenu: NewRoleMenu): RoleMenu {
  return { ...roleMenu, revision: 0 };
}

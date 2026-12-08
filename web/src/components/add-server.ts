// "Join a server"'s invite code as people type or paste it (DESIGN.md §5.2): three pills of four
// symbols, which a paste, a link or a typo flows across. The instance reads the code the same
// way (`normalize_invite_code`): any case, spaces and dashes ignored, O read as 0, I and L as 1.

export const INVITE_CODE_PARTS = 3;
export const INVITE_CODE_PART_LENGTH = 4;
export const INVITE_CODE_SYMBOLS = INVITE_CODE_PARTS * INVITE_CODE_PART_LENGTH;
/** Codes from before v0.18.0: ten case-sensitive characters, previewed but never called wrong. */
export const LEGACY_INVITE_CODE_LENGTH = 10;

const CROCKFORD_SYMBOLS = /^[0-9A-HJKMNP-TV-Z]+$/;

/** The symbols in what was typed or pasted: a link's last path segment, without spaces, dashes or
 * anything else a code never holds, at most a code's worth. Case is kept (older codes need it). */
export function inviteCodeSymbols(typed: string): string {
  const lastSegment = typed.includes("/") ? (typed.split(/[/?#]/).filter((part) => part.trim() !== "").at(-1) ?? "") : typed;
  return lastSegment.replace(/[^A-Za-z0-9]/g, "").slice(0, INVITE_CODE_SYMBOLS);
}

/** "AE8C78A9K2QF" as its three pills; the last ones empty while it is being typed. */
export function inviteCodeParts(symbols: string): string[] {
  return Array.from({ length: INVITE_CODE_PARTS }, (_, index) =>
    symbols.slice(index * INVITE_CODE_PART_LENGTH, (index + 1) * INVITE_CODE_PART_LENGTH),
  );
}

/** Twelve symbols the instance reads as a code (O, I and L included, as it reads them). */
export function isCompleteInviteCode(symbols: string): boolean {
  const read = symbols.toUpperCase().replace(/O/g, "0").replace(/[IL]/g, "1");
  return read.length === INVITE_CODE_SYMBOLS && CROCKFORD_SYMBOLS.test(read);
}

/** Where the caret goes in the pills for a caret `offset` symbols into the code: a full pill's end
 * moves on to the next pill's start, so typing flows from one to the next. */
export function inviteCodeCaret(offset: number, symbolCount: number): { part: number; position: number } {
  const clamped = Math.max(0, Math.min(offset, symbolCount));
  const part = Math.min(Math.floor(clamped / INVITE_CODE_PART_LENGTH), INVITE_CODE_PARTS - 1);
  return { part, position: clamped - part * INVITE_CODE_PART_LENGTH };
}

/** The code once `part`'s pill holds `typed`: the other pills keep their symbols, and the whole
 * flows again into pills of four. `caret` is where the pill's caret was, in `typed`. */
export function editedInviteCode(
  symbols: string,
  part: number,
  typed: string,
  caret: number,
): { symbols: string; caret: number } {
  const parts = inviteCodeParts(symbols);
  const before = parts.slice(0, part).join("");
  const after = parts.slice(part + 1).join("");
  const kept = inviteCodeSymbols(typed);
  const keptBeforeCaret = inviteCodeSymbols(typed.slice(0, caret)).length;
  const edited = (before + kept + after).slice(0, INVITE_CODE_SYMBOLS);
  return { symbols: edited, caret: Math.min(before.length + keptBeforeCaret, edited.length) };
}

/** Where the panel's notch is centred, from the panel's leading edge: under the middle of the
 * open tab (`tab`, from the frame's leading edge, as the panel's `panelLeft`). */
export function notchCentre(tab: { left: number; width: number }, panelLeft: number): number {
  return tab.left + tab.width / 2 - panelLeft;
}

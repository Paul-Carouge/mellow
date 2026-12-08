// Reads design tokens (`--mw-*` in lib/tokens.css) where script needs a number: media queries,
// timers and scroll distances cannot take `var()`.

export function parseRemLength(value: string): number {
  // Browsers may serialise registered values without a leading zero (".5rem").
  const match = /^\s*(-?(?:\d+(?:\.\d+)?|\.\d+))rem\s*$/u.exec(value);
  if (!match?.[1]) {
    throw new Error(`expected a rem length, got "${value}"`);
  }
  return Number(match[1]);
}

export function parseDurationInMilliseconds(value: string): number {
  // Chrome serialises "300ms" as ".3s" in computed custom properties.
  const match = /^\s*(\d+(?:\.\d+)?|\.\d+)(ms|s)\s*$/u.exec(value);
  if (!match?.[1]) {
    throw new Error(`expected a duration, got "${value}"`);
  }
  return Number(match[1]) * (match[2] === "s" ? 1_000 : 1);
}

function tokenValue(name: string): string {
  return getComputedStyle(document.documentElement).getPropertyValue(`--mw-${name}`);
}

/** A length token in rem, for shapes drawn in rem units so they follow the reader's font size. */
export function lengthTokenInRem(name: string): number {
  return parseRemLength(tokenValue(name));
}

/** Media query matching windows at least as wide as the given panes side by side (DESIGN.md §4.2). */
export function minimumWidthQueryForPanes(paneWidthTokens: readonly string[]): string {
  const totalRem = paneWidthTokens.reduce((total, name) => total + parseRemLength(tokenValue(name)), 0);
  return `(min-width: ${totalRem}rem)`;
}

export function lengthTokenInPixels(name: string): number {
  const rootFontSize = Number.parseFloat(getComputedStyle(document.documentElement).fontSize);
  return parseRemLength(tokenValue(name)) * rootFontSize;
}

/** A colour token's value in the current theme, for example "color-surface-chat". */
export function colorTokenValue(name: string): string {
  return tokenValue(name).trim();
}

/** An easing token as CSS writes it, for example "cubic-bezier(0.2, 0, 0, 1)". */
export function easingTokenValue(name: string): string {
  return tokenValue(name).trim();
}

/** Reduced motion already maps these tokens to 0 ms. */
export function durationTokenInMilliseconds(name: string): number {
  return parseDurationInMilliseconds(tokenValue(name));
}

/** A unitless number token, for example "component-profile-hover-card-role-limit". */
export function numberTokenValue(name: string): number {
  const value = Number.parseFloat(tokenValue(name));
  if (!Number.isFinite(value)) {
    throw new Error(`expected a number token, got "${tokenValue(name)}" for --mw-${name}`);
  }
  return value;
}

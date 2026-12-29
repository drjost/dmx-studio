// How numbers and addresses read in the UI (FR-1472).

/** "80%": a whole percent, without a space. */
// @req FR-1472
export const percentText = (value: number): string => `${Math.round(value)}%`;

/** "U1 · 5", or "U1 · 5–12" where `last` is beyond `first`. */
// @req FR-1472
export function addressText(universe: number, first: number, last: number = first): string {
  return `U${universe} · ${first}${last > first ? `–${last}` : ""}`;
}

/** "U1 · 41–U2 · 12": a range that may run into a later universe. */
// @req FR-1472
export function rangeText(
  from: { universe: number; address: number },
  to: { universe: number; address: number },
): string {
  return from.universe === to.universe
    ? addressText(from.universe, from.address, to.address)
    : `${addressText(from.universe, from.address)}–${addressText(to.universe, to.address)}`;
}

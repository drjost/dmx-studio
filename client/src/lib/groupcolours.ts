// The colour of a group, the same on every board and device (Q-291, Q-296).

import type { State } from "../protocol/State";

/** Distinct group colours on the dark background (ADR-0042), 3:1 or more. */
export const GROUP_COLOURS = Array.from({ length: 12 }, (_, i) => `var(--group-${i + 1})`);

/** The colour of a group: one of its own by the order the groups were created (Q-291). */
// @req FR-533
export function groupColour(show: State, group: string | null): string {
  const index = show.groups.findIndex((g) => g.name === group);
  if (group === null || index < 0) return "var(--muted)";
  return GROUP_COLOURS[index % GROUP_COLOURS.length] ?? "var(--muted)";
}

/** The colour of the first group of a fixture; grey without a group (Q-296). */
// @req FR-331, FR-533
export function fixtureColour(show: State, fixture: number): string {
  const group = show.groups.find((g) => g.fixtures.includes(fixture));
  return groupColour(show, group?.name ?? null);
}

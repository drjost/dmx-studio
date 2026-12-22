// The stage plan: a two-dimensional preview of the show (US-020).
import type { Attribute } from "../protocol/Attribute";
import type { ClientMessage } from "../protocol/ClientMessage";
import type { FixtureId } from "../protocol/FixtureId";
import type { FixtureState } from "../protocol/FixtureState";
import type { State } from "../protocol/State";

/** Where a fixture stands on the stage plan, as parts (0 to 1) of its width and depth. */
export interface Placement {
  fixture: FixtureId;
  x: number;
  y: number;
}

/** What the stage plan shows of a placed fixture. */
export interface PlanFixture {
  fixture: FixtureId;
  name: string;
  x: number;
  y: number;
  /** Brightness from 0 (dark) to 1 (full). */
  intensity: number;
  /** Colour of the light as `#rrggbb`. */
  colour: string;
}

/** The computed output value (0 to 255) of a fixture's attribute, if it has one. */
function output(state: State, fixture: FixtureState, attribute: Attribute): number | undefined {
  const offset = fixture.channels.indexOf(attribute);
  if (offset < 0) return undefined;
  const universe = state.universes.find((u) => u.universe === fixture.universe);
  return universe?.values[fixture.address - 1 + offset] ?? 0;
}

function hex(value: number): string {
  return Math.min(255, Math.max(0, Math.round(value)))
    .toString(16)
    .padStart(2, "0");
}

/**
 * The placed fixtures with the intensity and colour of the computed output,
 * so the plan follows fades, blackout and freeze, whether DMX output is on
 * or off.
 */
// @req FR-034, FR-035
export function planFixtures(state: State, placements: Placement[]): PlanFixture[] {
  const plan: PlanFixture[] = [];
  for (const placement of placements) {
    const fixture = state.fixtures.find((f) => f.id === placement.fixture);
    if (!fixture) continue;
    const red = output(state, fixture, "Red");
    const green = output(state, fixture, "Green");
    const blue = output(state, fixture, "Blue");
    const white = output(state, fixture, "White") ?? 0;
    const coloured = red !== undefined || green !== undefined || blue !== undefined;
    const mix = (c: number | undefined) => (coloured ? (c ?? 0) + white : 255);
    const dimmer = output(state, fixture, "Intensity");
    const brightest = Math.max(red ?? 0, green ?? 0, blue ?? 0, white);
    const level = dimmer ?? (coloured || white > 0 ? brightest : 0);
    plan.push({
      fixture: fixture.id,
      name: fixture.name,
      x: placement.x,
      y: placement.y,
      intensity: level / 255,
      colour: `#${hex(mix(red))}${hex(mix(green))}${hex(mix(blue))}`,
    });
  }
  return plan;
}

/** The fixtures that are not on the plan yet. */
export function unplaced(state: State): FixtureState[] {
  const placed = new Set((state.placements ?? []).map((p) => p.fixture));
  return state.fixtures.filter((f) => !placed.has(f.id));
}

/** A place on a plan of `columns` × `rows` cells, snapped to the middle of a cell. */
export function snap(
  x: number,
  y: number,
  columns: number,
  rows: number,
): { x: number; y: number } {
  const cell = (v: number, n: number) =>
    (Math.min(n - 1, Math.max(0, Math.floor(v * n))) + 0.5) / n;
  return { x: cell(x, columns), y: cell(y, rows) };
}

/** The message that places `fixture` at `x`, `y`, or moves it there. */
// @req FR-034
export function placeMessage(fixture: FixtureId, x: number, y: number): ClientMessage {
  return { type: "SetPlacement", placement: { fixture, x, y } };
}

/** The message that takes `fixture` off the plan. */
// @req FR-034
export function removeMessage(fixture: FixtureId): ClientMessage {
  return { type: "RemovePlacement", fixture };
}

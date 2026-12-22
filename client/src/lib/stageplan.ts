// The stage plan: a two-dimensional preview of the show (US-020).
import type { FixtureId } from "../protocol/FixtureId";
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

/** The placed fixtures with the intensity and colour of the computed output. */
export function planFixtures(state: State, placements: Placement[]): PlanFixture[] {
  void [state, placements];
  return [];
}

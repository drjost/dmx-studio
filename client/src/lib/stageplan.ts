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

/** The light of a fixture: its colour as `#rrggbb` and its brightness from 0 to 1. */
export interface Light {
  colour: string;
  intensity: number;
}

type Rgb = [number, number, number];

/** The colour each emitter adds at full (Q-521); UV shows as a violet tint. */
const EMITTERS: [Attribute, Rgb][] = [
  ["Red", [255, 0, 0]],
  ["Green", [0, 255, 0]],
  ["Blue", [0, 0, 255]],
  ["White", [255, 255, 255]],
  ["Amber", [255, 191, 0]],
  ["Lime", [191, 255, 0]],
  ["UV", [96, 0, 255]],
];

/** The flags that take red, green and blue out of white light (FR-705). */
const FLAGS: Attribute[] = ["Cyan", "Magenta", "Yellow"];

/** The colours a colour wheel slot can be named after. */
const SLOTS: [RegExp, Rgb][] = [
  [/\bred\b/i, [255, 0, 0]],
  [/\bgreen\b/i, [0, 255, 0]],
  [/\bblue\b/i, [0, 0, 255]],
  [/\byellow\b/i, [255, 255, 0]],
  [/\borange\b/i, [255, 128, 0]],
  [/\bamber\b/i, [255, 191, 0]],
  [/\bmagenta\b/i, [255, 0, 255]],
  [/\bpink\b/i, [255, 128, 192]],
  [/\bcyan\b/i, [0, 255, 255]],
  [/\blime\b/i, [191, 255, 0]],
  [/\b(purple|violet|uv)\b/i, [128, 0, 255]],
];

/** The colour of the colour wheel slot at `value`, if the fixture file names one. */
function slotColour(
  state: State,
  fixture: FixtureState,
  offset: number,
  value: number,
): Rgb | undefined {
  const range = state.fixture_types
    .find((t) => t.name === fixture.type_name)
    ?.modes.find((m) => m.name === fixture.mode)
    ?.details[offset]?.ranges.find((r) => r.low <= value && value <= r.high);
  return range && SLOTS.find(([name]) => name.test(range.name))?.[1];
}

function hex(value: number): string {
  return Math.min(255, Math.max(0, Math.round(value)))
    .toString(16)
    .padStart(2, "0");
}

/**
 * The light that `fixture` gives with `values`, one DMX value per channel:
 * the same on the stage plan, in fader knobs and in displays.
 */
// @req FR-034, FR-900
export function fixtureLight(
  state: State,
  fixture: FixtureState,
  values: readonly number[],
): Light {
  const value = (attribute: Attribute) => {
    const offset = fixture.channels.indexOf(attribute);
    return offset < 0 ? undefined : (values[offset] ?? 0);
  };
  const dimmer = value("Intensity");
  let colour: Rgb = [0, 0, 0];
  let brightest: number | undefined;
  for (const [attribute, adds] of EMITTERS) {
    const v = value(attribute);
    if (v === undefined) continue;
    brightest = Math.max(brightest ?? 0, v);
    colour = [
      colour[0] + (adds[0] * v) / 255,
      colour[1] + (adds[1] * v) / 255,
      colour[2] + (adds[2] * v) / 255,
    ];
  }
  const wheel = fixture.channels.indexOf("ColorWheel");
  const flags = FLAGS.map(value);
  // A fixture without red, green, blue or white light starts from white.
  const lamp = brightest === undefined && (wheel >= 0 || flags.some((f) => f !== undefined));
  if (brightest === undefined) colour = [255, 255, 255];
  const slot = wheel < 0 ? undefined : slotColour(state, fixture, wheel, values[wheel] ?? 0);
  colour = colour.map(
    (c, i) => ((Math.min(255, c) * (255 - (flags[i] ?? 0))) / 255) * ((slot?.[i] ?? 255) / 255),
  ) as Rgb;
  const level = dimmer ?? brightest ?? (lamp ? 255 : 0);
  // Without an intensity channel the emitters give the brightness, so the
  // colour is shown at full to not count it twice.
  if (dimmer === undefined && brightest !== undefined) {
    const max = Math.max(...colour);
    if (max > 0) colour = colour.map((c) => (c * 255) / max) as Rgb;
  }
  return { colour: `#${colour.map(hex).join("")}`, intensity: level / 255 };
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
    const data = state.universes.find((u) => u.universe === fixture.universe)?.values ?? [];
    const values = fixture.channels.map((_, i) => data[fixture.address - 1 + i] ?? 0);
    plan.push({
      fixture: fixture.id,
      name: fixture.name,
      x: placement.x,
      y: placement.y,
      ...fixtureLight(state, fixture, values),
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

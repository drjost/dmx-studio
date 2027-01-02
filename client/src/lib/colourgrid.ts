// The Colour grid control (US-660): colours with fixed channel values, sent
// as they are to the channels the fixtures have. Free of the DOM.
import type { Attribute } from "../protocol/Attribute";
import type { ClientMessage } from "../protocol/ClientMessage";
import type { Control } from "../protocol/Control";
import type { GridColour } from "../protocol/GridColour";
import type { State } from "../protocol/State";
import { fixturesOf } from "./controls";
import { hasAttribute } from "./fixtureattributes";

export type GridValue = Exclude<keyof GridColour, "name">;

/** The channels a colour has a value for, with the key of the value. */
export const GRID_CHANNELS = [
  ["Red", "red"],
  ["Green", "green"],
  ["Blue", "blue"],
  ["Amber", "amber"],
  ["White", "white"],
  ["UV", "uv"],
] as const satisfies readonly (readonly [Attribute, GridValue])[];

const colour = (
  name: string,
  red: number,
  green: number,
  blue: number,
  amber = 0,
  white = 0,
): GridColour => ({ name, red, green, blue, amber, white, uv: 0 });

/** The colours of a new colour grid. */
// @req FR-1160
export const DEFAULT_GRID: GridColour[] = [
  colour("red", 255, 0, 0),
  colour("orange", 255, 90, 0, 140),
  colour("amber", 255, 140, 0, 255),
  colour("yellow", 255, 220, 0),
  colour("green", 0, 255, 0),
  colour("cyan", 0, 255, 255),
  colour("blue", 0, 0, 255),
  colour("magenta", 255, 0, 255),
  colour("pink", 255, 40, 120),
  colour("warm white", 255, 150, 60, 120, 255),
  colour("cold white", 180, 200, 255, 0, 255),
  colour("full white", 255, 255, 255, 0, 255),
];

/** A fresh copy of the default colours. */
export const defaultGrid = (): GridColour[] => DEFAULT_GRID.map((c) => ({ ...c }));

/** The colours of a grid: its own, else the default ones. */
export function gridColours(control: Control): GridColour[] {
  return control.grid ?? DEFAULT_GRID;
}

/**
 * What a press on a cell sends, as the control itself: each value to the
 * fixtures that have the channel, nothing for a channel a fixture lacks, and
 * the intensity where the control has one.
 */
// @req FR-1161, FR-1165
export function gridPressMessages(
  control: Control,
  show: State,
  selection: number[],
  pressed: GridColour,
): ClientMessage[] {
  const states = fixturesOf(control, show, selection).flatMap((id) =>
    show.fixtures.filter((f) => f.id === id),
  );
  const values: [Attribute, number][] = GRID_CHANNELS.map(([attribute, key]) => [
    attribute,
    (pressed[key] / 255) * 100,
  ]);
  if (control.grid_intensity !== undefined) values.push(["Intensity", control.grid_intensity]);
  return values.flatMap(([attribute, level]): ClientMessage[] => {
    const fixtures = states.filter((f) => hasAttribute(f, attribute)).map((f) => f.id);
    return fixtures.length === 0
      ? []
      : [{ type: "Set", fixtures, attribute, level, source: control.name }];
  });
}

/**
 * About what the values look like on a screen: white adds to all three,
 * amber is red with three quarters of green, UV is violet. A sum above full
 * is scaled down, so that the hue stays.
 */
// @req FR-1163
export function screenColour(c: GridColour): string {
  const sum = [
    c.red + c.amber + c.white + 0.4 * c.uv,
    c.green + 0.75 * c.amber + c.white,
    c.blue + c.white + 0.9 * c.uv,
  ];
  const scale = 255 / Math.max(255, ...sum);
  return `rgb(${sum.map((v) => Math.round(v * scale)).join(", ")})`;
}

/**
 * The columns and rows for `count` cells in a box of `width` by `height`: the
 * ones with the largest short side of a cell, then the fewest empty cells.
 */
// @req FR-1164
export function gridShape(
  count: number,
  width: number,
  height: number,
): { columns: number; rows: number } {
  let best = { columns: 1, rows: Math.max(1, count), size: -1, empty: 0 };
  for (let columns = 1; columns <= count; columns++) {
    const rows = Math.ceil(count / columns);
    const size = Math.min(width / columns, height / rows);
    const empty = columns * rows - count;
    if (size > best.size || (size === best.size && empty < best.empty)) {
      best = { columns, rows, size, empty };
    }
  }
  return { columns: best.columns, rows: best.rows };
}

// ---- Editing the colours (FR-1166) ----

const withColours = (control: Control, grid: GridColour[]): Control => ({ ...control, grid });

/** Adds a white colour under a free name. */
// @req FR-1166
export function addGridColour(control: Control): Control {
  const colours = gridColours(control);
  let n = colours.length + 1;
  while (colours.some((c) => c.name === `Colour ${String(n)}`)) n++;
  return withColours(control, [...colours, colour(`Colour ${String(n)}`, 0, 0, 0, 0, 255)]);
}

// @req FR-1166
export function removeGridColour(control: Control, name: string): Control {
  return withColours(
    control,
    gridColours(control).filter((c) => c.name !== name),
  );
}

/** Moves a colour `by` places; it stays inside the list. */
// @req FR-1166
export function moveGridColour(control: Control, name: string, by: number): Control {
  const colours = [...gridColours(control)];
  const from = colours.findIndex((c) => c.name === name);
  const to = Math.min(colours.length - 1, Math.max(0, from + by));
  if (from < 0) return control;
  colours.splice(to, 0, ...colours.splice(from, 1));
  return withColours(control, colours);
}

/** Renames a colour; an empty name or that of another colour changes nothing. */
// @req FR-1166
export function renameGridColour(control: Control, from: string, to: string): Control {
  const name = to.trim();
  const colours = gridColours(control);
  if (!name || colours.some((c) => c.name === name)) return control;
  return withColours(
    control,
    colours.map((c) => (c.name === from ? { ...c, name } : c)),
  );
}

/** Sets one value of a colour, a whole number from 0 to 255. */
// @req FR-1166
export function setGridValue(
  control: Control,
  name: string,
  key: GridValue,
  value: number,
): Control {
  const byte = Math.min(255, Math.max(0, Math.round(value) || 0));
  return withColours(
    control,
    gridColours(control).map((c) => (c.name === name ? { ...c, [key]: byte } : c)),
  );
}

/** Switches the intensity of a press on, at a percentage, or off. */
// @req FR-1165
export function setGridIntensity(control: Control, percent: number | undefined): Control {
  const { grid_intensity: _old, ...rest } = control;
  void _old;
  if (percent === undefined) return rest;
  return { ...rest, grid_intensity: Math.min(100, Math.max(0, Math.round(percent) || 0)) };
}

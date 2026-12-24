// A small show for the tests of control pages and controls.
import type { Animation } from "../../src/protocol/Animation";
import type { Attribute } from "../../src/protocol/Attribute";
import type { FixtureState } from "../../src/protocol/FixtureState";
import type { Layout } from "../../src/protocol/Layout";
import type { State } from "../../src/protocol/State";

export function fixture(
  id: number,
  name: string,
  channels: Attribute[],
  address: number,
  levels: FixtureState["levels"] = {},
): FixtureState {
  return {
    id,
    name,
    type_name: channels.includes("Pan") ? "Spot" : "Par",
    mode: "Standard",
    universe: 1,
    address,
    channels,
    levels,
    invert_pan: false,
    invert_tilt: false,
    swap: false,
  };
}

export function animation(name: string, cycle = 2): Animation {
  return {
    name,
    target: { Group: "Front" },
    pattern: { type: "Shape", shape: "Sine", attribute: "Intensity" },
    size: 100,
    cycle: { secs: cycle, nanos: 0 },
    offset: 0,
    spread: "Forward",
    layer: "Relative",
    fade_in: { secs: 0, nanos: 0 },
    fade_out: { secs: 0, nanos: 0 },
  };
}

/** Pars 1 and 2 (RGB + intensity, 2 with white), spots 3 and 4 (pan, tilt, zoom, gobo). */
export function show(patch: Partial<State> = {}): State {
  return {
    fixture_types: [
      {
        name: "Spot",
        modes: [
          {
            name: "Standard",
            channels: ["Intensity", "Pan", "Tilt", "Zoom", "Gobo"],
            details: [
              { default: 0, fine_of: null, ranges: [] },
              { default: 0, fine_of: null, ranges: [] },
              { default: 0, fine_of: null, ranges: [] },
              { default: 0, fine_of: null, ranges: [] },
              {
                default: 0,
                fine_of: null,
                ranges: [
                  { name: "Open", low: 0, high: 9 },
                  { name: "Star", low: 10, high: 19 },
                ],
              },
            ],
          },
        ],
      } as unknown as State["fixture_types"][number],
    ],
    fixtures: [
      fixture(1, "Par 1", ["Intensity", "Red", "Green", "Blue"], 1),
      fixture(2, "Par 2", ["Intensity", "Red", "Green", "Blue", "White"], 5),
      fixture(3, "Spot 1", ["Intensity", "Pan", "Tilt", "Zoom", "Gobo"], 10, { Pan: 25, Tilt: 75 }),
      fixture(4, "Spot 2", ["Intensity", "Pan", "Tilt", "Zoom", "Gobo"], 15, { Pan: 60, Tilt: 40 }),
    ],
    universes: [{ universe: 1, route: null, values: [], set_channels: [7, 9] }],
    scenes: [
      { name: "Intro", fade_ms: 0, values: [] },
      {
        name: "Chorus",
        fade_ms: 0,
        values: [],
        clips: { Pars: { type: "Clip", length_beats: 4, animations: [animation("Strobe", 1)] } },
      },
    ],
    groups: [
      { name: "Pars", fixtures: [2, 1] },
      { name: "Spots", fixtures: [3, 4] },
    ],
    palettes: [
      {
        name: "Brand",
        colours: [
          { name: "Gold", colour: { red: 100, green: 80, blue: 0 } },
          { name: "Blue", colour: { red: 0, green: 0, blue: 100 } },
        ],
      },
    ],
    fallback: null,
    hang_output: "Hold",
    output_enabled: true,
    blackout: false,
    frozen: false,
    master_timeout_s: 30,
    fallback_active: false,
    preparing_nodes: false,
    located: [],
    layouts: [],
    grand_master: 100,
    ...patch,
  };
}

/** A layout on the 8 × 6 grid; page "Show" with a button at 1,1 and a fader at 2,1 (1 × 3). */
export function layout(pages = 1): Layout {
  return {
    name: "Desk",
    columns: 8,
    rows: 6,
    pages: Array.from({ length: pages }, (_, i) =>
      i === 0
        ? {
            name: "Show",
            controls: [
              {
                name: "Go 1",
                kind: "Button",
                x: 1,
                y: 1,
                w: 1,
                h: 1,
                targets: [{ type: "Scene", name: "Intro" }],
              },
              { name: "Fader 1", kind: "Fader", x: 2, y: 1, w: 1, h: 3 },
            ],
          }
        : { name: `Page ${i + 1}`, controls: [] },
    ),
  };
}

/** The element at `index`; fails the test if there is none. */
export function at<T>(list: readonly T[] | undefined, index: number): T {
  const item = list?.[index];
  if (item === undefined) throw new Error(`no element ${index}`);
  return item;
}

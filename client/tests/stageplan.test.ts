import { describe, expect, it } from "vitest";
import type { State } from "../src/protocol/State";
import { planFixtures, type Placement } from "../src/lib/stageplan";

/** Universe 1 with the given values from channel 1, zero on the rest. */
function universe(values: number[]) {
  const all = new Array<number>(512).fill(0);
  values.forEach((v, i) => (all[i] = v));
  return { universe: 1, route: null, values: all, set_channels: [] };
}

/**
 * A dimmer at address 1 and a par with intensity, red, green and blue at
 * address 2 of universe 1, with the computed output `values`.
 */
function show(values: number[], changes: Partial<State> = {}): State {
  return {
    fixture_types: [],
    fixtures: [
      {
        id: 1,
        name: "Dimmer",
        type_name: "Dimmer",
        mode: "1 channel",
        universe: 1,
        address: 1,
        channels: ["Intensity"],
        levels: {},
        invert_pan: false,
        invert_tilt: false,
        swap: false,
      },
      {
        id: 2,
        name: "Par",
        type_name: "Par",
        mode: "4 channel",
        universe: 1,
        address: 2,
        channels: ["Intensity", "Red", "Green", "Blue"],
        levels: {},
        invert_pan: false,
        invert_tilt: false,
        swap: false,
      },
    ],
    universes: [universe(values)],
    scenes: [],
    fallback: null,
    hang_output: "Hold",
    output_enabled: true,
    frame_rate: 40,
    sparse_send: false,
    blackout: false,
    frozen: false,
    master_timeout_s: 30,
    fallback_active: false,
    preparing_nodes: false,
    layouts: [],
    located: [],
    groups: [],
    palettes: [],
    grand_master: 100,
    ...changes,
  };
}

const both: Placement[] = [
  { fixture: 1, x: 0.25, y: 0.5 },
  { fixture: 2, x: 0.75, y: 0.1 },
];

describe("stage plan", () => {
  // @req US-020, FR-034
  it("shows only the placed fixtures, each at its place", () => {
    const plan = planFixtures(show([255, 255, 255, 255, 255]), [{ fixture: 2, x: 0.75, y: 0.1 }]);

    expect(plan.map((f) => [f.fixture, f.name, f.x, f.y])).toEqual([[2, "Par", 0.75, 0.1]]);
  });

  // @req US-020, FR-034
  it("shows the intensity of each fixture from its intensity channel", () => {
    const plan = planFixtures(show([153, 51, 255, 255, 255]), both);

    expect(plan.find((f) => f.fixture === 1)?.intensity).toBeCloseTo(0.6, 2);
    expect(plan.find((f) => f.fixture === 2)?.intensity).toBeCloseTo(0.2, 2);
  });

  // @req US-020, FR-034
  it("shows the colour mixed from red, green and blue, and white without colour channels", () => {
    const plan = planFixtures(show([255, 255, 255, 0, 128]), both);

    expect(plan.find((f) => f.fixture === 2)?.colour).toBe("#ff0080");
    expect(plan.find((f) => f.fixture === 1)?.colour).toBe("#ffffff");
  });

  // @req US-020, FR-034
  it("follows the computed output, so a fixture is dark while its output is zero", () => {
    // The level set is 100 %, but the output (blackout, a fade) is zero.
    const dark = show([0, 0, 0, 0, 0], { blackout: true });
    const state = {
      ...dark,
      fixtures: dark.fixtures.map((f) => ({ ...f, levels: { Intensity: 100 } })),
    };

    const plan = planFixtures(state, both);

    expect(plan.find((f) => f.fixture === 1)?.intensity).toBe(0);
  });

  // @req US-020, FR-035
  it("shows the effect of a change while the DMX output is switched off", () => {
    const plan = planFixtures(show([204, 255, 0, 255, 0], { output_enabled: false }), both);

    expect(plan.find((f) => f.fixture === 1)?.intensity).toBeCloseTo(0.8, 2);
    expect(plan.find((f) => f.fixture === 2)?.colour).toBe("#00ff00");
  });
});

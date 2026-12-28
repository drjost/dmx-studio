// The colour stripe in a fader knob and what a fader shows there (US-600,
// US-601; FR-900, FR-904, FR-905,
// FR-1462, FR-1468).
import { describe, expect, it } from "vitest";
import type { Attribute } from "../src/protocol/Attribute";
import type { Control } from "../src/protocol/Control";
import type { FixtureState } from "../src/protocol/FixtureState";
import type { State } from "../src/protocol/State";
import type { ValuesReport } from "../src/protocol/ValuesReport";
import { indicatorText, indicatorTree, knobStripe, stripeQuery } from "../src/lib/knobstripe";
import { fixtureLight } from "../src/lib/stageplan";
import css from "../src/app.css?raw";

function fixture(
  id: number,
  address: number,
  channels: Attribute[],
  name = `F${id}`,
): FixtureState {
  return {
    id,
    name,
    type_name: "T",
    mode: "m",
    universe: 1,
    address,
    channels,
    levels: {},
    invert_pan: false,
    invert_tilt: false,
    swap: false,
  };
}

const RGB: Attribute[] = ["Red", "Green", "Blue"];

/** Wash 1 (RGB, patched second) and Wash 2 (RGB, patched first), a dimmer and a free channel. */
function show(changes: Partial<State> = {}): State {
  return {
    fixture_types: [],
    fixtures: [
      fixture(1, 11, RGB, "Wash 1"),
      fixture(2, 1, RGB, "Wash 2"),
      fixture(3, 21, ["Intensity"], "Dimmer"),
    ],
    universes: [],
    scenes: [],
    fallback: null,
    hang_output: "Hold",
    output_enabled: false,
    frame_rate: 40,
    sparse_send: false,
    blackout: false,
    frozen: false,
    master_timeout_s: 30,
    fallback_active: false,
    preparing_nodes: false,
    layouts: [],
    located: [],
    groups: [
      { name: "Wash", fixtures: [1, 2] },
      { name: "Dimmers", fixtures: [3] },
    ],
    palettes: [],
    grand_master: 100,
    group_channels: [
      {
        group: "Wash",
        channels: RGB.map((attribute) => ({
          name: attribute,
          kind: "Automatic",
          changed: false,
          attribute,
          routes: [1, 2].map((id) => ({ fixture: id, attribute, limit: 100, invert: false })),
          processing: { limit: 100, curve: "Linear", strength: 0, smooth_ms: 0 },
        })),
      },
    ],
    effects: {
      definitions: [
        {
          name: "Level",
          inputs: [],
          outputs: [{ name: "Level", lane: "Level" }],
        },
      ],
      instances: [
        { name: "Glow", definition: "Level", targets: [{ type: "Group", group: "Wash" }] },
      ],
    },
    ...changes,
  } as State;
}

function fader(changes: Partial<Control> = {}): Control {
  return {
    name: "f",
    kind: "Fader",
    x: 1,
    y: 1,
    w: 1,
    h: 3,
    targets: [{ type: "Group", name: "Wash" }],
    ...changes,
  };
}

function report(changes: Partial<ValuesReport> = {}): ValuesReport {
  return { fixtures: [], channels: [], group_channels: [], outputs: [], ...changes };
}

const lit = (id: number, values: number[]) => ({
  fixture: id,
  before: values,
  output: values,
  sources: [],
});

describe("the light of the first fixture", () => {
  const light = (changes: Partial<Control> = {}) =>
    fader({ indicator: { type: "FirstFixture" }, ...changes });

  // @req US-600, FR-1468
  it("shows the first fixture of the first target in patch order", () => {
    const both = report({ fixtures: [lit(1, [0, 0, 255]), lit(2, [255, 0, 0])] });

    expect(stripeQuery(light(), show(), []).fixtures).toEqual([2]);
    expect(knobStripe(light(), show(), [], both)).toBe("rgb(255, 0, 0)");
  });

  // @req US-600, FR-900, FR-1468
  it("is as dark as the output, and white without colour channels", () => {
    const half = report({ fixtures: [lit(2, [128, 0, 0])] });
    const dimmers = light({ targets: [{ type: "Group", name: "Dimmers" }] });
    const white = report({ fixtures: [lit(3, [153])] });

    expect(knobStripe(light(), show(), [], half)).toBe("rgb(128, 0, 0)");
    expect(knobStripe(dimmers, show(), [], white)).toBe("rgb(153, 153, 153)");
    expect(knobStripe(light(), show(), [], report({ fixtures: [lit(2, [0, 0, 0])] }))).toBe(
      "rgb(0, 0, 0)",
    );
  });

  // @req US-600, FR-1468
  it("is there for a fixture target and for a raw link to a fixture channel", () => {
    const one = light({ targets: [{ type: "Fixture", fixture: 1 }] });
    const raw = light({ targets: [{ type: "Channel", universe: 1, channel: 12 }] });

    expect(stripeQuery(one, show(), []).fixtures).toEqual([1]);
    expect(stripeQuery(raw, show(), []).fixtures).toEqual([1]);
  });

  // @req US-600, FR-1468
  it("is missing where the fader reaches no fixture", () => {
    for (const none of [
      light({ targets: [] }),
      light({ targets: [{ type: "Channel", universe: 1, channel: 500 }] }),
      light({ behaviour: "Speed" }),
      light({ behaviour: "Size" }),
    ]) {
      expect(stripeQuery(none, show(), []).fixtures).toEqual([]);
      expect(
        knobStripe(none, show(), [], report({ fixtures: [lit(2, [1, 1, 1])] })),
      ).toBeUndefined();
    }
  });

  // @req FR-1462, FR-1468
  it("is on faders only", () => {
    const knob = fader({ kind: "Knob", indicator: { type: "FirstFixture" } });
    const cross = fader({
      targets: [{ type: "Crossfader", number: 1 }],
      indicator: { type: "FirstFixture" },
    });

    expect(stripeQuery(knob, show(), []).fixtures).toEqual([]);
    expect(stripeQuery(cross, show(), []).fixtures).toEqual([]);
  });
});

describe("a chosen indicator", () => {
  // @req US-601, FR-905
  it("turns the stripe off with None", () => {
    const off = fader({ indicator: { type: "Off" } });

    expect(stripeQuery(off, show(), []).fixtures).toEqual([]);
    expect(knobStripe(off, show(), [], report({ fixtures: [lit(2, [1, 1, 1])] }))).toBeUndefined();
  });

  // @req US-601, FR-904
  it("shows the colour of a group, scaled by the grand master and dark at blackout", () => {
    const colour = fader({ targets: [], indicator: { type: "GroupColour", group: "Wash" } });
    const values = report({ fixtures: [lit(1, [255, 0, 0]), lit(2, [0, 0, 255])] });

    expect(stripeQuery(colour, show(), []).fixtures).toEqual([1, 2]);
    expect(knobStripe(colour, show(), [], values)).toBe("rgb(128, 0, 128)");
    expect(knobStripe(colour, show({ grand_master: 50 }), [], values)).toBe("rgb(64, 0, 64)");
    expect(knobStripe(colour, show({ blackout: true }), [], values)).toBe("rgb(0, 0, 0)");
  });

  // @req US-601, FR-904
  it("shows a group channel and an effect output in white at their level", () => {
    const channel = fader({ indicator: { type: "GroupChannel", group: "Wash", channel: "Red" } });
    const output = fader({ indicator: { type: "Output", instance: "Glow", output: "Level" } });
    const values = report({
      group_channels: [{ group: "Wash", channel: "Red", before: 102, output: 51 }],
      outputs: [{ instance: "Glow", output: "Level", level: 30 }],
    });

    expect(stripeQuery(channel, show(), []).group_channels).toEqual([
      { group: "Wash", channel: "Red" },
    ]);
    expect(stripeQuery(output, show(), []).outputs).toEqual([
      { instance: "Glow", output: "Level" },
    ]);
    expect(knobStripe(channel, show(), [], values)).toBe("rgb(102, 102, 102)");
    expect(knobStripe(output, show(), [], values)).toBe("rgb(77, 77, 77)");
    expect(knobStripe(output, show({ grand_master: 50 }), [], values)).toBe("rgb(38, 38, 38)");
  });

  // @req US-601, FR-904
  it("shows a fixture or a fixture channel after the masters", () => {
    const one = fader({ indicator: { type: "Fixture", fixture: 3 } });
    const channel = fader({ indicator: { type: "Channel", universe: 1, channel: 2 } });
    const values = report({
      fixtures: [lit(3, [51])],
      channels: [{ universe: 1, channel: 2, before: 255, output: 51, source: null }],
    });

    expect(knobStripe(one, show({ grand_master: 50 }), [], values)).toBe("rgb(51, 51, 51)");
    expect(knobStripe(channel, show(), [], values)).toBe("rgb(51, 51, 51)");
  });

  // @req US-601, FR-904, FR-1462
  it("is Automatic again where the source is gone", () => {
    const gone = fader({ indicator: { type: "Fixture", fixture: 99 } });

    expect(stripeQuery(gone, show(), [])).toEqual(stripeQuery(fader(), show(), []));
    expect(knobStripe(gone, show(), [], report({}))).toBe(
      knobStripe(fader(), show(), [], report({})),
    );
  });

  // @req US-601, FR-904
  it("is picked from groups with Colour, fixtures, channels, group channels and outputs", () => {
    const tree = indicatorTree(show());
    const all: string[] = [];
    const walk = (nodes: (typeof tree)[number]["nodes"]) => {
      for (const n of nodes) {
        if (n.indicator) all.push(indicatorText(n.indicator, show()));
        walk(n.children);
      }
    };
    for (const section of tree) walk(section.nodes);

    expect(all).toContain("Wash · Colour");
    expect(all).toContain("Wash · Red");
    expect(all).toContain("Wash 1");
    expect(all).toContain("Wash 1 · Red");
    expect(all).toContain("Glow · Level");
    expect(all).not.toContain("Wash");
  });
});

describe("the light of a fixture", () => {
  const light = (channels: Attribute[], values: number[]) =>
    fixtureLight(show(), fixture(9, 1, channels), values);

  // @req FR-900, FR-034
  it("adds amber and lime, subtracts cyan, magenta and yellow, and tints UV violet", () => {
    expect(light(["Amber"], [255])).toEqual({ colour: "#ffbf00", intensity: 1 });
    expect(light(["Lime"], [255])).toEqual({ colour: "#bfff00", intensity: 1 });
    expect(light(["Intensity", "Cyan", "Magenta", "Yellow"], [255, 255, 0, 0]).colour).toBe(
      "#00ffff",
    );
    const uv = light(["UV"], [255]);
    expect(uv.colour).toMatch(/^#[0-9a-f]{2}00ff$/);
  });

  // @req FR-900
  it("takes the colour of a named colour wheel slot", () => {
    const state = show({
      fixture_types: [
        {
          name: "T",
          modes: [
            {
              name: "m",
              channels: ["Intensity", "ColorWheel"],
              details: [
                { default: 0, fine_of: null, ranges: [] },
                {
                  default: 0,
                  fine_of: null,
                  ranges: [
                    { name: "Open", low: 0, high: 9 },
                    { name: "Red", low: 10, high: 19 },
                  ],
                },
              ],
            },
          ],
        },
      ],
    } as unknown as Partial<State>);
    const spot = fixture(9, 1, ["Intensity", "ColorWheel"]);

    expect(fixtureLight(state, spot, [255, 0]).colour).toBe("#ffffff");
    expect(fixtureLight(state, spot, [255, 15]).colour).toBe("#ff0000");
  });
});

describe("the knob", () => {
  // @req FR-1462
  it("carries the stripe inside its own size", () => {
    const thumb =
      /input\[type="range"\]\.fader-vertical::-webkit-slider-thumb \{([^}]*)\}/.exec(css)?.[1] ??
      "";

    expect(thumb).toContain("var(--knob-stripe");
    expect(thumb).not.toMatch(/(?:width|height|inline-size|block-size|border):/);
  });
});

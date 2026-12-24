// The expression device in the device chain view and script clips in the
// Session grid (US-196 to US-200, ADR-0062): the helpers that build the
// messages, the live plot and the grid cells.
import { describe, expect, it } from "vitest";
import type { Device } from "../src/protocol/Device";
import type { Scene } from "../src/protocol/Scene";
import type { State } from "../src/protocol/State";
import {
  BROWSER,
  STARTING_FORMULA,
  chainResult,
  formulaMessage,
  formulaPlot,
  kindLabel,
  newDevice,
  parameters,
  runningFormula,
  withFormula,
} from "../src/lib/chains";
import { cellOf, launchable, lengthLabel, scriptCell, setClipMessage } from "../src/lib/session";

function item() {
  const found = BROWSER.flatMap((s) => s.items).find((i) => i.label === "Expression");
  if (!found?.kind) throw new Error("no expression device");
  return found;
}

function state(patch: Partial<State> = {}): State {
  const fixture = (id: number) => ({
    id,
    name: `Par ${id}`,
    type_name: "Par",
    mode: "Standard",
    universe: 1,
    address: id,
    channels: ["Intensity"] as State["fixtures"][number]["channels"],
    invert_pan: false,
    invert_tilt: false,
    swap: false,
    levels: { Intensity: 50 },
  });
  return {
    fixture_types: [],
    fixtures: [fixture(1), fixture(2)],
    universes: [],
    scenes: [],
    groups: [{ name: "Front", fixtures: [1, 2] }],
    palettes: [],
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
    show_tempo: 120,
    group_channels: [
      {
        group: "Front",
        channels: [
          {
            name: "Intensity",
            attribute: "Intensity",
            kind: "Attribute",
            routes: [1, 2].map((fixture) => ({ fixture, attribute: "Intensity" })),
          },
        ],
      },
    ],
    ...patch,
  } as unknown as State;
}

function expression(patch: Partial<Device> = {}): Device {
  const kind = item().kind;
  if (!kind) throw new Error("no kind");
  return {
    ...newDevice("Expression", kind, state(), "Front"),
    id: 1,
    acts_on: [{ type: "GroupChannel", channel: "Intensity" }],
    ...patch,
  };
}

describe("Expression device", () => {
  // @req US-196, FR-490
  it("is in the device browser under Scripts with a valid starting formula", () => {
    expect(item().available).toBe(true);
    expect(BROWSER.find((s) => s.items.includes(item()))?.section).toBe("Scripts");
    const device = expression();
    expect(kindLabel(device)).toBe("script");
    expect(formulaMessage(device)).toBe("");
    expect(device.kind).toEqual({
      type: "Expression",
      formula: STARTING_FORMULA,
      last_valid: STARTING_FORMULA,
    });
  });

  // @req US-196, FR-463
  it("starts absolute, where other devices start relative", () => {
    expect(expression().layer).toBe("Absolute");
    const sine = BROWSER[0]?.items[0]?.kind;
    expect(sine && newDevice("Sine", sine, state(), "Front").layer).toBe("Relative");
  });

  // @req US-197, FR-473
  it("has only fade times as parameters", () => {
    expect(parameters(expression()).map((p) => p.param)).toEqual(["FadeIn", "FadeOut"]);
  });

  // @req US-197, FR-494, FR-495, FR-551
  it("keeps the refused text beside the last valid formula, which keeps running", () => {
    const refused = withFormula(expression(), "0.5 +");
    expect(refused.kind).toEqual({
      type: "Expression",
      formula: "0.5 +",
      last_valid: STARTING_FORMULA,
    });
    expect(formulaMessage(refused)).toBe("The formula ends too early.");
    if (refused.kind.type !== "Expression") throw new Error("kind");
    expect(runningFormula(refused.kind)).toBe(STARTING_FORMULA);
    const valid = withFormula(refused, "0.25");
    expect(valid.kind).toEqual({ type: "Expression", formula: "0.25", last_valid: "0.25" });
  });

  // @req US-197, FR-494
  it("names the first unknown word in plain words", () => {
    expect(formulaMessage(withFormula(expression(), "foo + 1"))).toBe('"foo" is not known here.');
  });

  // @req US-198, FR-497
  it("plots the result over 2 bars, one line per fixture, with gaps where no number comes", () => {
    const plot = formulaPlot("i/n", 2, 120, 9);
    expect(plot.lines).toHaveLength(2);
    expect(plot.beats[0]).toBe(0);
    expect(plot.beats.at(-1)).toBe(8);
    expect(plot.lines[0]?.every((v) => v === 0)).toBe(true);
    expect(plot.lines[1]?.every((v) => v === 0.5)).toBe(true);
    const gaps = formulaPlot("1/(beat-4)", 1, 120, 9);
    expect(gaps.lines[0]?.[4]).toBeNull();
    expect(formulaPlot("1 +", 2, 120).lines).toEqual([]);
  });

  // @req US-198, FR-488, FR-498
  it("shows in the result of the chain what an absolute expression sends", () => {
    const device = expression({ layer: "Absolute" });
    const c = withFormula(device, "i/n");
    const result = chainResult(
      state({
        session: {
          quantise: "Bar",
          beat: 0,
          at_ms: 0,
          columns: [],
          chains: { Front: { devices: [c], macros: [] } },
        } as never,
      }),
      "Front",
      "Intensity",
      0,
      9,
    );
    expect(result.fixtures[0]?.now).toBe(0);
    expect(result.fixtures[1]?.now).toBe(50);
  });
});

describe("Script clip", () => {
  const scene = (clips: Scene["clips"]): Scene => ({ name: "Verse", values: [], clips }) as never;
  const column = { name: "Front", group: true, playing: null, started_beat: null, queued: null };

  // @req US-199, FR-442
  it("is a launchable cell of its own kind in the session grid", () => {
    const cell = scriptCell(undefined, "t/4", "Intensity", "Absolute");
    const grid = cellOf(state(), scene({ Front: cell }), column);
    expect(grid.kind).toBe("script");
    expect(launchable(grid)).toBe(true);
    expect(lengthLabel(grid)).toBe("Script · holds");
  });

  // @req US-199, FR-442, FR-551
  it("keeps the last valid formula when the text is refused", () => {
    const first = scriptCell(undefined, "t/4", "Intensity", "Absolute");
    if (first.type !== "Clip") throw new Error("not a clip");
    const refused = scriptCell(first.script, "t/", "Intensity", "Absolute");
    expect(refused).toMatchObject({ script: { formula: "t/", last_valid: "t/4" } });
    expect(setClipMessage("Verse", "Front", refused)).toEqual({
      type: "SetClip",
      scene: "Verse",
      column: "Front",
      cell: refused,
    });
    expect(setClipMessage("Verse", "Front", null)).toMatchObject({ cell: null });
  });
});

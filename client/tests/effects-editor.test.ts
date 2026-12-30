// The logic of the effect definition editor (docs/prototypes/effects):
// lanes, sources, outputs, the collapsed summaries, the Map curve and the
// instances of a definition. Free of the DOM.
import { describe, expect, it } from "vitest";
import stepsRaw from "../../tests/data/effect-steps.json?raw";
import mapRaw from "../../tests/data/effect-map-cases.json?raw";
import scriptRaw from "../../tests/data/effect-script-cases.json?raw";
import { compile } from "../src/lib/expression";
import { MORE_ITEMS, WIDE_SCREENS } from "../src/lib/shell";
import {
  withFade,
  STEPS,
  addBuiltin,
  addInput,
  addStep,
  bareBoard,
  connectionText,
  dropSettings,
  instancesOf,
  laneGrid,
  lanesAt,
  lineEnds,
  mapCurve,
  moveDropLanes,
  newDefinition,
  promoteSetting,
  publishLane,
  renameOutput,
  response,
  rowSize,
  setCollapsed,
  setFixed,
  setSource,
  sourceOptions,
  stepWarnings,
  summaries,
  toggleBypass,
  unpublish,
  usesOf,
  type LaneRow,
} from "../src/lib/effects";
import type { EffectDefinition } from "../src/protocol/EffectDefinition";
import type { EffectStep } from "../src/protocol/EffectStep";
import type { State } from "../src/protocol/State";
import gridRaw from "../src/effects/LaneGrid.svelte?raw";

function ok<T>(result: { value: T } | { error: string }): T {
  if ("error" in result) throw new Error(result.error);
  return result.value;
}

/** Speed steers the cycle of a Clock that feeds a Wave. */
function chase(): EffectDefinition {
  let d = newDefinition("Chase");
  d = ok(addInput(d, "Speed", { type: "Dmx8" }));
  d = addStep(d, "Clock");
  d = addStep(d, "Wave");
  d = setSource(d, 0, "cycle", "Speed");
  d = setSource(d, 1, "phase", "Phase");
  d = ok(publishLane(d, "Wave", "Intensity"));
  return d;
}

describe("inputs, steps and outputs", () => {
  // @req FR-800, FR-801
  it("adds inputs under distinct names and steps with their own lanes", () => {
    const d = chase();
    expect(d.inputs.map((i) => i.name)).toEqual(["Value", "Speed"]);
    expect(d.steps?.map((s) => s.kind)).toEqual(["Clock", "Wave"]);
    expect(lanesAt(d, 0).map((l) => l.name)).toEqual(["Value", "Speed"]);
    expect(lanesAt(d, 2).map((l) => l.name)).toEqual(["Value", "Speed", "Phase", "Wave"]);
    expect("error" in addInput(d, "Speed", { type: "Switch" })).toBe(true);
    expect("error" in addInput(d, "Phase", { type: "Switch" })).toBe(true);
    expect("error" in addInput(d, "beat", { type: "Switch" })).toBe(true);
    // A second Clock adds a lane under another name.
    expect(lanesAt(addStep(d, "Clock"), 3).map((l) => l.name)).toContain("Phase 2");
  });

  // @req FR-800
  it("refuses a 17th step", () => {
    let d = newDefinition("Long");
    for (let k = 0; k < 17; k++) d = addStep(d, "Value");
    expect(d.steps).toHaveLength(16);
  });

  // @req FR-805
  it("offers a fixed value, every lane at the step and a new input, and keeps the value", () => {
    let d = chase();
    expect(sourceOptions(d, 0, "cycle").map((o) => o.lane)).toEqual(["Value", "Speed"]);
    expect(sourceOptions(d, 1, "phase").map((o) => o.lane)).toEqual(["Value", "Speed", "Phase"]);
    d = setFixed(d, 0, "cycle", 8);
    d = setSource(d, 0, "cycle", "Speed");
    expect(d.steps?.[0]?.settings?.cycle).toMatchObject({ value: 8, lane: "Speed" });
    d = setSource(d, 0, "cycle", null);
    expect(d.steps?.[0]?.settings?.cycle).toEqual({ value: 8 });
    d = promoteSetting(d, 1, "duty");
    expect(d.inputs.at(-1)?.name).toBe("Duty");
    expect(d.steps?.[1]?.settings?.duty?.lane).toBe("Duty");
  });

  // @req FR-807
  it("highlights every setting that can read a dragged lane at its place", () => {
    const d = chase();
    const phase = dropSettings(d, "Phase");
    expect(phase.some((t) => t.step === 1 && t.setting === "phase")).toBe(true);
    // Phase does not exist before the Clock adds it.
    expect(phase.some((t) => t.step === 0)).toBe(false);
    expect(dropSettings(d, "Speed").some((t) => t.step === 0 && t.setting === "offset")).toBe(true);
    // A setting's port moves only to lanes that exist at its step.
    expect(moveDropLanes(d, 0, "cycle")).toEqual(["Value"]);
  });

  // @req FR-808
  it("lists every use and warns on each unset place", () => {
    const d = chase();
    expect(usesOf(d, "Speed")).toEqual(["setting cycle of step 1"]);
    expect(usesOf(d, "Wave")).toEqual(["output Intensity"]);
    const unset: EffectDefinition = {
      ...d,
      inputs: d.inputs.filter((i) => i.name !== "Speed"),
      steps: d.steps?.map((s, k) =>
        k === 0 ? { ...s, settings: { cycle: { value: 4, unset: true } } } : s,
      ),
    };
    expect(stepWarnings(unset, 0)).toEqual(["Cycle unset"]);
    expect(summaries(unset)[1]?.warn).toBe("Cycle unset");
    const show = {
      effects: {
        definitions: [unset],
        instances: [
          { name: "Left", definition: "Chase", targets: [{ type: "Group", group: "Front" }] },
        ],
      },
    } as unknown as State;
    expect(instancesOf(show, "Chase")[0]?.warn).toBe(1);
  });

  // @req FR-809
  it("publishes and renames outputs and refuses a name that is taken", () => {
    let d = chase();
    d = ok(publishLane(d, "Phase", "Phase"));
    const refused = renameOutput(d, "Phase", "Intensity");
    expect("error" in refused && refused.error).toContain("Wave");
    d = ok(renameOutput(d, "Phase", "Ramp"));
    expect(d.outputs.map((o) => o.name)).toEqual(["Value", "Intensity", "Ramp"]);
    d = unpublish(d, "Value");
    expect(d.outputs.map((o) => o.lane)).toEqual(["Wave", "Phase"]);
  });

  // @req FR-810
  it("switches a step off and on", () => {
    const d = toggleBypass(chase(), 1);
    expect(d.steps?.[1]?.bypass).toBe(true);
    expect(toggleBypass(d, 1).steps?.[1]?.bypass).toBeFalsy();
  });

  // @req FR-979
  it("adds the built-in inputs by hand", () => {
    const d = ok(addBuiltin(newDefinition("B"), "Tempo"));
    expect(d.inputs.at(-1)).toMatchObject({ name: "Tempo", builtin: "Tempo" });
    const f = ok(addBuiltin(d, "Fixture"));
    expect(f.inputs.slice(-2).map((i) => i.builtin)).toEqual(["Fixture", "Count"]);
    expect("error" in addBuiltin(f, "Tempo")).toBe(true);
  });
});

describe("the lanes area", () => {
  // @req FR-800, FR-809
  it("draws one row per lane with a cell per column", () => {
    const rows = laneGrid(chase());
    expect(rows.map((r) => r.lane)).toEqual(["Value", "Speed", "Phase", "Wave"]);
    // Input, two steps, output.
    expect(rows.every((r) => r.cells.length === 4)).toBe(true);
    const [, speed, phase, wave] = rows;
    expect(speed?.cells.map((c) => c.kind)).toEqual(["in", "read", "pass", "out"]);
    expect(speed?.cells[1]?.ports).toEqual([{ step: 0, setting: "cycle", label: "Cycle" }]);
    expect(phase?.cells.map((c) => c.kind)).toEqual(["none", "new", "read", "out"]);
    expect(wave?.cells[3]?.output).toBe("Intensity");
    expect(wave?.cells[2]?.kind).toBe("new");
  });

  // @req FR-811
  it("shows one line per column when collapsed and keeps the choice per definition", () => {
    const lines = summaries(chase());
    expect(lines.map((l) => [l.first, l.second])).toEqual([
      ["Value, Speed", "sliders on"],
      ["Speed", "Phase"],
      ["Phase", "Wave"],
      ["", "Value, Intensity"],
    ]);
    // The choice is part of the definition, so it survives a rename.
    const collapsed = setCollapsed(chase(), true);
    expect(collapsed.collapsed).toBe(true);
    expect(setCollapsed(chase(), false).collapsed).toBeUndefined();
    expect(setCollapsed({ ...collapsed, name: "Other" }, false).collapsed).toBeUndefined();
  });
});

describe("where used", () => {
  // @req FR-990, FR-960, FR-961
  it("lists the instances with their targets and connections", () => {
    const show = {
      groups: [{ name: "Left", fixtures: [] }],
      effects: {
        definitions: [chase()],
        instances: [
          {
            name: "Chase · Left",
            definition: "Chase",
            targets: [{ type: "Group", group: "Left" }],
            inputs: { Speed: { from: "Control", control: "FX speed" } },
            channels: { Intensity: [{ channels: [{ to: "Attribute", attribute: "Intensity" }] }] },
          },
          { name: "Other", definition: "Else", targets: [{ type: "Group", group: "Left" }] },
        ],
      },
    } as unknown as State;
    const used = instancesOf(show, "Chase");
    expect(used).toHaveLength(1);
    expect(used[0]?.name).toBe("Chase · Left");
    expect(used[0]?.inputs).toBe("Value ← default 0 · Speed ← control FX speed");
    expect(used[0]?.outputs).toBe("Intensity → Left");
    expect(connectionText({ from: "Fixed", value: 180 }, 0)).toBe("180");
  });
});

describe("the fade time of an instance", () => {
  // @req FR-818
  it("saves the typed milliseconds and keeps the rest of the instance", () => {
    const instance = {
      name: "Left",
      definition: "Chase",
      targets: [{ type: "Group" as const, group: "Front" }],
    };
    expect(withFade(instance, "1500")).toEqual({ ...instance, fade_ms: 1500 });
    expect(withFade(instance, "250.6").fade_ms).toBe(251);
    expect(withFade(instance, "-5").fade_ms).toBe(0);
    expect(withFade(instance, "").fade_ms).toBe(0);
  });
});

describe("the curves", () => {
  // @req FR-827
  it("follows the cases shared with the engine", () => {
    const cases = JSON.parse(mapRaw) as {
      points: [number, number][];
      mode: "Smooth" | "Linear" | "Steps";
      x: number;
      y: number;
    }[];
    for (const c of cases) expect(mapCurve(c.points, c.mode, c.x)).toBeCloseTo(c.y, 4);
  });

  // @req FR-834
  it("draws the response of Map, Curve, Range and Wave steps and no other", () => {
    const d = addStep(addStep(addStep(newDefinition("T"), "Range"), "Clock"), "Map");
    const at = (of: EffectDefinition, place: number) => of.steps?.[place] as EffectStep;
    expect(response(at(d, 0), 0.25)).toBeCloseTo(0.25);
    expect(response(at(setFixed(d, 0, "low", 1), 0), 1)).toBeCloseTo(1);
    expect(response(at(d, 1), 0.5)).toBeNull();
    expect(response(at(d, 2), 0.5)).toBeCloseTo(0.5);
    expect(response(at(addStep(d, "Wave"), 3), 0.5)).toBeCloseTo(1);
    expect(response(at(addStep(d, "Curve"), 3), 0.5)).toBeLessThan(0.5);
  });
});

describe("the catalogue and the language", () => {
  // @req FR-805, FR-827
  it("lists the settings the engine knows", () => {
    const table = JSON.parse(stepsRaw) as Record<
      string,
      { writes: number | null; settings: Record<string, unknown>[] }
    >;
    expect(Object.keys(STEPS).sort()).toEqual(Object.keys(table).sort());
    for (const [kind, entry] of Object.entries(table)) {
      const step = STEPS[kind as keyof typeof STEPS];
      expect(step.writes, kind).toBe(entry.writes);
      expect(
        step.settings.map((s) => [s.name, s.range, s.default, s.low, s.high, s.choices]),
      ).toEqual(entry.settings.map((s) => [s.name, s.range, s.default, s.low, s.high, s.choices]));
    }
  });

  // @req FR-833
  it("reads lanes, pi, comparisons and if in a Script formula as the engine does", () => {
    const table = JSON.parse(scriptRaw) as {
      lanes: string[];
      values: number[];
      valid: [string, number, number][];
      invalid: string[];
    };
    for (const [text, expected, beat] of table.valid) {
      const result = compile(text, table.lanes);
      if (!result.ok) throw new Error(`${text}: ${result.error}`);
      const got = result.formula.eval({ t: 0, beat, i: 0, n: 1, value: 0 }, table.values);
      expect(got, text).toBeCloseTo(expected, 9);
    }
    for (const text of table.invalid) expect(compile(text, table.lanes).ok, text).toBe(false);
    // The expression device has none of them.
    expect(compile("pi").ok).toBe(false);
  });
});

describe("the way in", () => {
  // @req FR-800
  it("reaches the effects from the top bar and from More", () => {
    expect(WIDE_SCREENS).toContain("Effects");
    expect(MORE_ITEMS).toContain("Effects");
  });
});

describe("the lanes area without inputs", () => {
  const without = (): EffectDefinition => ({ ...newDefinition("Empty"), inputs: [], outputs: [] });

  // @req FR-801, FR-811
  it("closes the header cards when no lane is left to show", () => {
    expect(laneGrid(without())).toEqual([]);
    expect(bareBoard(without())).toBe(true);
    // Collapsed, the summaries close the cards.
    expect(bareBoard(setCollapsed(without(), true))).toBe(false);
    expect(bareBoard(newDefinition("New"))).toBe(false);
    expect(bareBoard(addStep(without(), "Random"))).toBe(false);
    expect(summaries(setCollapsed(without(), true)).map((l) => l.first)).toEqual(["none", ""]);
  });

  // @req FR-804, FR-811
  it("draws no line of a folded lane before the step that adds it", () => {
    const d = addStep(addStep(without(), "Value"), "Random");
    const row = laneGrid(d)[1] as LaneRow;
    expect(rowSize(row)).toBe("fold");
    expect(row.cells.map((c) => lineEnds(c.kind))).toEqual([
      { left: false, right: false },
      { left: false, right: false },
      { left: false, right: true },
      { left: true, right: false },
    ]);
  });

  // @req FR-801, FR-999
  it("sizes a row by what it holds", () => {
    const d = ok(addInput(chase(), "Spare", { type: "Switch" }));
    // Value is published, Speed is read, nothing uses Spare.
    expect(laneGrid(d).map(rowSize)).toEqual(["slider", "slider", "fold", "ports", "ports"]);
  });

  // @req FR-811
  it("keeps the text of a folded lane inside the input column", () => {
    expect(gridRaw).toMatch(/\.folded \{[^}]*right: 4px;/);
    expect(gridRaw).toMatch(/\.folded span \{[^}]*text-overflow: ellipsis;/);
  });
});

describe("the connections of the instances of a definition", () => {
  /** The inputs line of the one instance, its input fed by a fader with this label. */
  function inputsLine(label: string, ...others: { name: string; label: string }[]) {
    const show = {
      layouts: [
        {
          name: "Live",
          pages: [{ name: "A", controls: [{ name: "Speed", label, kind: "Fader" }, ...others] }],
        },
      ],
      effects: {
        definitions: [
          { name: "Move", inputs: [{ name: "Rate", default: 0 }], steps: [], outputs: [] },
        ],
        instances: [
          {
            name: "Circle",
            definition: "Move",
            targets: [],
            inputs: { Rate: { from: "Control", control: "Speed" } },
          },
        ],
      },
    } as unknown as State;
    return instancesOf(show, "Move")[0]?.inputs;
  }

  // @req FR-990, FR-396
  it("names the control of an input by its Live label", () => {
    expect(inputsLine("Chase speed")).toBe("Rate ← control Chase speed");
  });

  // @req FR-990, FR-396
  it("names it by its internal name where the label is blank", () => {
    expect(inputsLine("   ")).toBe("Rate ← control Speed");
  });

  // @req FR-990, FR-396
  it("adds the internal name where another control shows the same label", () => {
    const other = { name: "Wash Speed", label: "Tempo", kind: "Fader" };
    expect(inputsLine("Tempo", other)).toBe("Rate ← control Tempo (Speed)");
  });
});

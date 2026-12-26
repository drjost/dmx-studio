// The Spread, Pattern and time steps in the editor, the value before the
// effect and the list of running instances (US-506, US-507, US-509, US-510).
import { describe, expect, it } from "vitest";
import {
  STEPS,
  addBuiltin,
  addStep,
  laneGrid,
  lanesAt,
  newDefinition,
  runningInstances,
  setSource,
  type Result,
} from "../src/lib/effects";
import type { State } from "../src/protocol/State";
import type { StepKind } from "../src/protocol/StepKind";

function ok<T>(result: Result<T>): T {
  if ("error" in result) throw new Error(result.error);
  return result.value;
}

const added = (kind: StepKind) => {
  const d = addStep(newDefinition("A"), kind);
  return lanesAt(d, 1).at(-1);
};

describe("the steps per fixture and over time", () => {
  // @req FR-978
  it("adds a Switch lane for a Pattern", () => {
    expect(STEPS.Pattern.group).toBe("Distribute");
    expect(added("Pattern")).toEqual({ name: "Mask", kind: { type: "Switch" } });
  });

  // @req FR-977
  it("draws the lane a Spread adds as one value per fixture", () => {
    expect(STEPS.Spread.group).toBe("Distribute");
    const d = setSource(
      addStep(addStep(newDefinition("A"), "Clock"), "Spread"),
      1,
      "phase",
      "Phase",
    );
    expect(laneGrid(d).find((r) => r.lane === "Spread")?.spreadFrom).toBe(2);
    expect(laneGrid(d).find((r) => r.lane === "Phase")?.spreadFrom).toBeNull();
  });

  // @req FR-831
  it("offers Hold, Delay, Trigger and Envelope", () => {
    for (const kind of ["Hold", "Delay", "Trigger", "Envelope"] as const) {
      expect(STEPS[kind].group, kind).toBe("Time");
    }
    expect(added("Trigger")?.kind).toEqual({ type: "Switch" });
    expect(added("Envelope")?.name).toBe("Envelope");
  });

  // @req FR-816, FR-979
  it("adds the value before the effect as an input once", () => {
    const d = ok(addBuiltin(newDefinition("B"), "Before"));
    expect(d.inputs.at(-1)).toEqual({
      name: "Before",
      kind: { type: "Dmx8" },
      default: 0,
      builtin: "Before",
    });
    expect("error" in addBuiltin(d, "Before")).toBe(true);
  });

  // @req FR-979
  it("adds the position along the order as an input from 0 to 1", () => {
    const d = ok(addBuiltin(newDefinition("B"), "Position"));
    expect(d.inputs.at(-1)).toEqual({
      name: "Position",
      kind: { type: "Number", low: 0, high: 1 },
      default: 0,
      builtin: "Position",
    });
    // Its value differs from fixture to fixture.
    expect(laneGrid(d).find((r) => r.lane === "Position")?.spreadFrom).toBe(0);
  });
});

describe("the running instances", () => {
  // @req FR-835
  it("lists them with their group in the order they started", () => {
    const instance = (name: string, group: string) => ({
      name,
      definition: "A",
      targets: [{ type: "Group", group }],
    });
    const show = {
      effects: { instances: [instance("Chase", "Front"), instance("Wave", "Back")] },
      running_effects: ["Wave", "Chase"],
    } as unknown as State;
    expect(runningInstances(show)).toEqual([
      { name: "Wave", group: "Back" },
      { name: "Chase", group: "Front" },
    ]);
    expect(runningInstances({} as State)).toEqual([]);
  });
});

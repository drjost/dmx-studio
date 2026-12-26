// The lanes a Random step writes (US-624).
import { describe, expect, it } from "vitest";
import {
  addStep,
  addWrite,
  chooseWrite,
  laneGrid,
  lanesAt,
  newDefinition,
  publishLane,
  removeWrite,
  setSource,
  writeOptions,
} from "../src/lib/effects";
import type { EffectDefinition } from "../src/protocol/EffectDefinition";

function random(): EffectDefinition {
  return addStep(newDefinition("Sparkle"), "Random");
}

const written = (d: EffectDefinition, place = 0) => d.steps?.[place]?.writes;

/** A Random step whose lane a Wave reads and an output publishes. */
function used(): EffectDefinition {
  let d = addStep(random(), "Wave");
  d = setSource(d, 1, "phase", "Random");
  const published = publishLane(d, "Random", "Intensity");
  if ("error" in published) throw new Error(published.error);
  return published.value;
}

// @req FR-918, US-624
describe("the lanes of a Random step", () => {
  it("adds further new lanes up to eight", () => {
    let d = addWrite(random(), 0);
    expect(written(d)).toEqual([
      { lane: "Random", new: true },
      { lane: "Random 2", new: true },
    ]);
    for (let k = 0; k < 10; k++) d = addWrite(d, 0);
    expect(written(d)).toHaveLength(8);
    expect(lanesAt(d, 1).map((l) => l.name)).toContain("Random 8");
  });

  it("offers the lanes at its place that it does not write yet", () => {
    let d = addStep(addWrite(random(), 0), "Wave");
    expect(writeOptions(d, 0, 0)).toEqual(["Value"]);
    d = chooseWrite(d, 0, 1, "Value");
    expect(writeOptions(d, 0, 0)).toEqual([]);
    expect(writeOptions(d, 0, 1)).toEqual(["Value"]);
  });

  it("overwrites an existing lane and can go back to a new one", () => {
    let d = chooseWrite(random(), 0, 0, "Value");
    expect(written(d)).toEqual([{ lane: "Value" }]);
    d = chooseWrite(d, 0, 0, "+new");
    expect(written(d)).toEqual([{ lane: "Random", new: true }]);
    expect(chooseWrite(d, 0, 0, "+new")).toEqual(d);
  });

  it("marks the uses of a new lane that is no longer written as unset", () => {
    for (const next of [
      chooseWrite(used(), 0, 0, "Value"),
      removeWrite(addWrite(used(), 0), 0, 0),
    ]) {
      expect(next.steps?.[1]?.settings?.phase).toMatchObject({ unset: true });
      expect(next.outputs.find((o) => o.name === "Intensity")?.lane).toBeNull();
    }
  });

  it("removes a written lane but keeps the last one", () => {
    const two = chooseWrite(addWrite(random(), 0), 0, 0, "Value");
    const one = removeWrite(two, 0, 0);
    expect(written(one)).toEqual([{ lane: "Random 2", new: true }]);
    expect(removeWrite(one, 0, 0)).toEqual(one);
  });

  it("shows every written lane in the lanes area", () => {
    const d = addWrite(chooseWrite(random(), 0, 0, "Value"), 0);
    const cells = Object.fromEntries(laneGrid(d).map((r) => [r.lane, r.cells[1]?.kind]));
    expect(cells).toEqual({ Value: "mod", Random: "new" });
  });
});

// Starting and stopping effect instances like clips (US-510): Live buttons and
// Session cells.
import { describe, expect, it } from "vitest";
import { behaviourOf, buttonState, pressMessages, releaseMessages } from "../src/lib/controls";
import { drawerItems, linkOf, targetName } from "../src/lib/pages";
import { cellOf, clipName, clipSub, instanceCell, launchable } from "../src/lib/session";
import type { Control } from "../src/protocol/Control";
import type { ColumnState } from "../src/protocol/ColumnState";
import type { Scene } from "../src/protocol/Scene";
import type { State } from "../src/protocol/State";

function button(behaviour?: Control["behaviour"]): Control {
  return {
    name: "C",
    kind: "Button",
    x: 1,
    y: 1,
    w: 1,
    h: 1,
    targets: [{ type: "Effect", name: "Chase" }],
    behaviour,
  };
}

function show(patch: Partial<State> = {}): State {
  return {
    scenes: [],
    groups: [],
    effects: {
      instances: [
        { name: "Chase", definition: "Level", targets: [{ type: "Group", group: "Front" }] },
      ],
    },
    ...patch,
  } as State;
}

const launch = { type: "LaunchEffect", name: "Chase" };
const release = { type: "ReleaseEffect", name: "Chase" };

describe("Live buttons of effect instances (US-510)", () => {
  // @req FR-818
  it("start the instance, or toggle it", () => {
    expect(behaviourOf(button())).toBe("Toggle");
    expect(pressMessages(button("Go"), show(), [])).toEqual([launch]);
    expect(pressMessages(button(), show(), [])).toEqual([launch]);
    expect(pressMessages(button(), show({ running_effects: ["Chase"] }), [])).toEqual([release]);
    const waiting = show({ queued_effects: [{ name: "Chase", start: true, beat: 4 }] });
    expect(pressMessages(button(), waiting, [])).toEqual([release]);
  });

  // @req FR-818
  it("run it while a flash button is held", () => {
    expect(pressMessages(button("Flash"), show(), [])).toEqual([launch]);
    expect(releaseMessages(button("Flash"), show(), [])).toEqual([release]);
  });

  // @req FR-818
  it("show whether the instance runs", () => {
    expect(buttonState(button(), show(), false)).toBe("Off");
    expect(buttonState(button(), show({ running_effects: ["Chase"] }), false)).toBe("Running");
  });

  // @req FR-818
  it("are linked from the list of targets", () => {
    expect(drawerItems(show(), "Effects")).toEqual([
      { name: "Chase", item: { type: "Effect", name: "Chase" } },
    ]);
    expect(linkOf({ type: "Effect", name: "Chase" })).toEqual({ type: "Effect", name: "Chase" });
    expect(targetName({ type: "Effect", name: "Chase" })).toBe("Chase");
  });
});

describe("Session cells with an instance (US-510)", () => {
  const scene: Scene = {
    name: "Verse",
    fade_ms: 0,
    values: [],
    clips: { FX: instanceCell("Chase") },
  };
  const column = { name: "FX", group: false, playing: null, started_beat: null, queued: null };

  // @req FR-837
  it("hold the instance as their clip", () => {
    expect(instanceCell("Chase")).toEqual({ type: "Effect", instance: "Chase" });
    const cell = cellOf(show(), scene, column as ColumnState);
    expect(cell.kind).toBe("effect");
    expect(launchable(cell)).toBe(true);
    expect(clipName(cell, scene.name)).toBe("Chase");
    expect(clipSub(cell)).toBe("effect · holds");
  });
});

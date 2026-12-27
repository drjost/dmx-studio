import { flushSync, mount, unmount } from "svelte";
import { describe, expect, it } from "vitest";
import type { State } from "../src/protocol/State";
import StagePlan from "../src/StagePlan.svelte";
import { placeMessage, removeMessage, snap, unplaced } from "../src/lib/stageplan";

function show(changes: Partial<State> = {}): State {
  const fixture = (id: number) => ({
    id,
    name: `Dimmer ${id}`,
    type_name: "Dimmer",
    mode: "1 channel",
    universe: 1,
    address: id,
    channels: ["Intensity" as const],
    levels: {},
    invert_pan: false,
    invert_tilt: false,
    swap: false,
  });
  return {
    fixture_types: [],
    fixtures: [fixture(1), fixture(2)],
    universes: [],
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

describe("placing fixtures on the stage plan", () => {
  // @req US-020, FR-034
  it("snaps a place to the middle of its grid cell and keeps it on the plan", () => {
    expect(snap(0.3, 0.1, 10, 5)).toEqual({ x: 0.35, y: 0.1 });
    expect(snap(1.4, -0.2, 10, 5)).toEqual({ x: 0.95, y: 0.1 });
  });

  // @req US-020, FR-034
  it("lists the fixtures that are not on the plan yet", () => {
    expect(unplaced(show()).map((f) => f.id)).toEqual([1, 2]);
    const placed = show({ placements: [{ fixture: 1, x: 0.5, y: 0.5 }] });
    expect(unplaced(placed).map((f) => f.id)).toEqual([2]);
  });

  // @req US-020, FR-034
  it("places, moves and removes a fixture with one message each", () => {
    expect(placeMessage(2, 0.25, 0.75)).toEqual({
      type: "SetPlacement",
      placement: { fixture: 2, x: 0.25, y: 0.75 },
    });
    expect(removeMessage(2)).toEqual({ type: "RemovePlacement", fixture: 2 });
  });
});

describe("the hint of an empty stage plan", () => {
  // Setup has the sub-view Fixtures with "+ Add fixtures", no place Patch.
  // @req FR-034, FR-1091
  it("sends the operator to where fixtures are added", () => {
    const target = document.body.appendChild(document.createElement("div"));
    const props = { show: show({ fixtures: [] }), send: () => {} };
    const mounted = mount(StagePlan, { target, props });
    flushSync();
    expect(target.textContent).toContain("“+ Add fixtures”");
    expect(target.textContent).not.toContain("Patch");
    void unmount(mounted);
    target.remove();
  });
});

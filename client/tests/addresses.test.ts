import { describe, expect, it } from "vitest";
import type { State } from "../src/protocol/State";
import { highestStart, overlapping, planAdd } from "../src/lib/addresses";

/** "Front left" on universe 1, addresses 1 to 8. */
function show(): State {
  return {
    fixture_types: [],
    fixtures: [
      {
        id: 1,
        name: "Front left",
        type_name: "Bar 8",
        mode: "8 channels",
        universe: 1,
        address: 1,
        channels: ["Intensity", "Red", "Green", "Blue", "White", "Zoom", "Focus", "Iris"],
        invert_pan: false,
        invert_tilt: false,
        swap: false,
        levels: {},
      },
    ],
    universes: [],
    scenes: [],
    groups: [],
    palettes: [],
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
    located: [],
    layouts: [],
    grand_master: 100,
  };
}

const bar = { name: "Front right", typeName: "Bar 8", mode: "8 channels", count: 8 };

describe("overlapping addresses", () => {
  // @req US-002, FR-002
  it("names the fixtures a new range overlaps", () => {
    expect(overlapping(show(), 1, 5, 8)).toEqual(["Front left"]);
    expect(overlapping(show(), 1, 8, 1)).toEqual(["Front left"]);
    expect(overlapping(show(), 1, 9, 8)).toEqual([]);
    expect(overlapping(show(), 2, 1, 8)).toEqual([]);
  });

  // @req US-002, FR-002
  it("asks to confirm an overlap, leaves the show unchanged until then and sends the add as confirmed", () => {
    const before = show();
    const plan = planAdd(before, bar, 1, 5);

    expect(before).toEqual(show());
    expect(plan.error).toBeNull();
    expect(plan.overlaps).toEqual(["Front left"]);
    expect(plan.message).toEqual({
      type: "AddFixture",
      name: "Front right",
      type_name: "Bar 8",
      mode: "8 channels",
      universe: 1,
      address: 5,
      confirmed: true,
    });
  });

  // @req US-002, FR-002
  it("sends a fixture on free addresses without a confirmation", () => {
    const plan = planAdd(show(), bar, 1, 9);

    expect(plan.overlaps).toEqual([]);
    expect(plan.message).toEqual({
      type: "AddFixture",
      name: "Front right",
      type_name: "Bar 8",
      mode: "8 channels",
      universe: 1,
      address: 9,
    });
  });
});

describe("addresses beyond the universe", () => {
  // @req US-002, FR-003
  it("states 497 as the highest start address of a 16-channel mode", () => {
    expect(highestStart(16)).toBe(497);
    expect(highestStart(1)).toBe(512);
  });

  // @req US-002, FR-003
  it("refuses a start address whose range ends beyond channel 512", () => {
    const plan = planAdd(show(), { ...bar, count: 16 }, 1, 500);

    expect(plan.message).toBeNull();
    expect(plan.error).toContain("497");
    expect(planAdd(show(), { ...bar, count: 16 }, 1, 497).error).toBeNull();
  });
});

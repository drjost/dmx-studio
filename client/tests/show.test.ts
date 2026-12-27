import { describe, expect, it } from "vitest";
import type { State } from "../src/protocol/State";
import {
  addFixtureMessage,
  attributesOf,
  levelOf,
  locatedFixtures,
  positionMessages,
  setMessage,
  toggle,
} from "../src/lib/show";

const state: State = {
  fixture_types: [
    {
      manufacturer: "",
      name: "Generic dimmer",
      version: null,
      modes: [{ name: "1 channel", channels: ["Intensity"], details: [] }],
      source: { kind: "Created" },
      changed: false,
    },
  ],
  fixtures: [
    {
      id: 1,
      name: "Spot",
      type_name: "Spot",
      mode: "Standard",
      universe: 1,
      address: 1,
      channels: ["Intensity", "Zoom"],
      invert_pan: false,
      invert_tilt: false,
      swap: false,
      levels: { Intensity: 40 },
    },
    {
      id: 2,
      name: "Dimmer",
      type_name: "Generic dimmer",
      mode: "1 channel",
      universe: 1,
      address: 10,
      channels: ["Intensity"],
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

describe("selection", () => {
  // @req FR-004
  it("adds an unselected fixture and removes a selected one", () => {
    expect(toggle([1], 2)).toEqual([1, 2]);
    expect(toggle([1, 2], 1)).toEqual([2]);
  });
});

describe("attributesOf", () => {
  // @req FR-004
  it("offers every attribute that at least one selected fixture has", () => {
    expect(attributesOf(state, [1, 2])).toEqual(["Intensity", "Zoom"]);
    expect(attributesOf(state, [2])).toEqual(["Intensity"]);
    expect(attributesOf(state, [])).toEqual([]);
  });
});

describe("levelOf", () => {
  // @req FR-004
  it("shows the level of the first selected fixture that has the attribute", () => {
    expect(levelOf(state, [2, 1], "Intensity")).toBe(0);
    expect(levelOf(state, [1, 2], "Intensity")).toBe(40);
    expect(levelOf(state, [2, 1], "Zoom")).toBe(0);
  });
});

describe("messages", () => {
  // @req FR-001
  it("builds the message that adds a fixture", () => {
    expect(addFixtureMessage("Front", "Generic dimmer", "1 channel", 1, 10)).toEqual({
      type: "AddFixture",
      name: "Front",
      type_name: "Generic dimmer",
      mode: "1 channel",
      universe: 1,
      address: 10,
    });
  });

  // @req FR-004
  it("builds the message that sets an attribute on the selection", () => {
    expect(setMessage([1, 2], "Zoom", 50)).toEqual({
      type: "Set",
      fixtures: [1, 2],
      attribute: "Zoom",
      level: 50,
    });
  });
});

describe("locate", () => {
  // @req US-093, FR-217
  it("shows name, fixture type, mode, universe and start address of each located fixture", () => {
    expect(locatedFixtures({ ...state, located: [1] })).toEqual([
      { name: "Spot", type_name: "Spot", mode: "Standard", universe: 1, address: 1 },
    ]);
  });
});

describe("position pad", () => {
  // @req US-009, FR-036
  it("sets pan and tilt of the selected fixtures", () => {
    expect(positionMessages([1, 2], 25, 70)).toEqual([
      { type: "Set", fixtures: [1, 2], attribute: "Pan", level: 25 },
      { type: "Set", fixtures: [1, 2], attribute: "Tilt", level: 70 },
    ]);
  });
});

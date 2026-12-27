import { describe, expect, it } from "vitest";
import type { FixtureEdit } from "../src/protocol/FixtureEdit";
import type { FixtureState } from "../src/protocol/FixtureState";
import type { State } from "../src/protocol/State";
import { editMessage, planEdit, sharedOrientation, sharedSettings } from "../src/lib/patch";

const spotType = {
  manufacturer: "",
  version: null,
  source: { kind: "Created" as const },
  changed: false,
  name: "Spot",
  modes: [8, 16].map((n) => ({
    name: `${n}ch`,
    channels: Array<"Intensity">(n).fill("Intensity"),
    details: [],
  })),
};
const dimmerType = {
  manufacturer: "",
  version: null,
  source: { kind: "Created" as const },
  changed: false,
  name: "Dimmer",
  modes: [{ name: "Standard", channels: ["Intensity" as const], details: [] }],
};

function spot(
  id: number,
  name: string,
  mode: string,
  universe: number,
  address: number,
): FixtureState {
  const channels = mode === "16ch" ? 16 : 8;
  return {
    id,
    name,
    type_name: "Spot",
    mode,
    universe,
    address,
    channels: Array<"Intensity">(channels).fill("Intensity"),
    levels: {},
    invert_pan: false,
    invert_tilt: false,
    swap: false,
  };
}

function dimmer(id: number, address: number): FixtureState {
  return {
    id,
    name: "Dim",
    type_name: "Dimmer",
    mode: "Standard",
    universe: 1,
    address,
    channels: ["Intensity"],
    levels: {},
    invert_pan: false,
    invert_tilt: false,
    swap: false,
  };
}

function show(fixtures: FixtureState[]): State {
  return {
    fixture_types: [spotType, dimmerType],
    fixtures,
    universes: [],
    layouts: [],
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
    located: [],
    groups: [],
    palettes: [],
    grand_master: 100,
  };
}

/** Six 16-channel spots on universes 1 and 2. */
const six = show([
  spot(1, "S1", "16ch", 1, 1),
  spot(2, "S2", "16ch", 1, 17),
  spot(3, "S3", "16ch", 1, 33),
  spot(4, "S4", "16ch", 2, 1),
  spot(5, "S5", "16ch", 2, 17),
  spot(6, "S6", "16ch", 2, 33),
]);

/** Four 16-channel spots A (id 14), B (13), C (12), D (11), listed in the show as D, C, B, A. */
const rowFixtures = [
  spot(11, "D", "16ch", 1, 400),
  spot(12, "C", "16ch", 1, 300),
  spot(13, "B", "16ch", 1, 200),
  spot(14, "A", "16ch", 1, 100),
];
const row = show(rowFixtures);
const abcd = [14, 13, 12, 11];

function edit(change: Partial<FixtureEdit>): FixtureEdit {
  return { name: null, mode: null, universe: null, addresses: null, ...change };
}

describe("settings of a selection", () => {
  // @req US-094, FR-219
  it("shows the mode the six fixtures share and marks the universe as differing", () => {
    const settings = sharedSettings(six, [1, 2, 3, 4, 5, 6]);

    expect(settings.mode).toEqual({ same: true, value: "16ch" });
    expect(settings.typeName).toEqual({ same: true, value: "Spot" });
    expect(settings.universe).toEqual({ same: false });
    expect(settings.name).toEqual({ same: false });
    expect(settings.modeLocked).toBeNull();
  });

  // @req FR-219
  it("shows every value of a single selected fixture", () => {
    const settings = sharedSettings(six, [5]);

    expect(settings).toEqual({
      name: { same: true, value: "S5" },
      typeName: { same: true, value: "Spot" },
      mode: { same: true, value: "16ch" },
      universe: { same: true, value: 2 },
      address: { same: true, value: 17 },
      modeLocked: null,
    });
  });

  // @req US-094, FR-221
  it("shows the mode of a moving head and a dimmer as not changeable, with the reason", () => {
    const settings = sharedSettings(show([spot(1, "Head", "8ch", 1, 1), dimmer(2, 20)]), [1, 2]);

    expect(settings.typeName).toEqual({ same: false });
    expect(settings.modeLocked).toBe("different fixture types");
  });
});

describe("pan and tilt of a selection", () => {
  function head(id: number, invert_pan: boolean, swap: boolean): FixtureState {
    return {
      ...spot(id, `H${id}`, "8ch", 1, id * 10),
      channels: ["Pan", "Tilt", "Intensity"],
      invert_pan,
      swap,
    };
  }

  // @req US-094, FR-219
  it("shows a shared swap and marks a differing pan inversion, ignoring fixtures without pan or tilt", () => {
    const rig = show([head(1, true, true), head(2, false, true), dimmer(3, 100)]);

    expect(sharedOrientation(rig, [1, 2, 3])).toEqual({
      invertPan: { same: false },
      invertTilt: { same: true, value: false },
      swap: { same: true, value: true },
    });
  });

  // @req FR-219
  it("shows no pan and tilt settings for a selection without pan or tilt", () => {
    expect(sharedOrientation(six, [1, 2])).toBeNull();
  });

  // @req FR-037
  it("sends a changed pan inversion with the other settings left out", () => {
    const message = editMessage([1, 2], { ...edit({}), invert_pan: true }, false);

    expect(message).toEqual({
      type: "EditFixtures",
      fixtures: [1, 2],
      edit: { name: null, mode: null, universe: null, addresses: null, invert_pan: true },
      confirmed: false,
    });
  });
});

describe("planning a change of a selection", () => {
  // @req US-095, FR-529
  it("gives start address 1 with gap 0 back-to-back ranges in the order of selection", () => {
    const plan = planEdit(row, abcd, edit({ addresses: { start: 1, gap: 0 } }));

    expect(plan.fixtures.map((f) => [f.id, f.address])).toEqual([
      [14, 1],
      [13, 17],
      [12, 33],
      [11, 49],
    ]);
    expect(plan.beyondLastChannel).toEqual([]);
    expect(plan.overlaps).toEqual([]);
  });

  // @req US-095, FR-529
  it("leaves 4 channels between the fixtures for start address 101 with gap 4", () => {
    const plan = planEdit(row, abcd, edit({ addresses: { start: 101, gap: 4 } }));

    expect(plan.fixtures.map((f) => f.address)).toEqual([101, 121, 141, 161]);
  });

  // @req US-095, FR-530
  it("numbers the name Spot 1 up in the order of selection", () => {
    const plan = planEdit(row, abcd, edit({ name: "Spot 1" }));

    expect(plan.fixtures.map((f) => f.name)).toEqual(["Spot 1", "Spot 2", "Spot 3", "Spot 4"]);
    expect(plan.fixtures.map((f) => f.address)).toEqual([100, 200, 300, 400]);
  });

  // @req US-095, FR-222
  it("names the fixtures that would extend beyond channel 512", () => {
    const plan = planEdit(row, abcd, edit({ addresses: { start: 470, gap: 0 } }));

    expect(plan.beyondLastChannel).toEqual([12, 11]);
  });

  // @req US-094, FR-222
  it("names the fixture at address 500 when the mode changes to 16 channels", () => {
    const eight = show([
      spot(1, "S1", "8ch", 1, 1),
      spot(2, "S2", "8ch", 1, 17),
      spot(3, "S3", "8ch", 1, 500),
    ]);

    const plan = planEdit(eight, [1, 2, 3], edit({ mode: "16ch" }));

    expect(plan.beyondLastChannel).toEqual([3]);
    expect(plan.fixtures.map((f) => f.channels)).toEqual([16, 16, 16]);
  });

  // @req US-095, FR-002
  it("names the selected and the other fixture whose ranges would overlap", () => {
    const withDimmer = show([...rowFixtures, dimmer(20, 20)]);

    const plan = planEdit(withDimmer, abcd, edit({ addresses: { start: 1, gap: 0 } }));

    expect([...plan.overlaps].sort((a, b) => a - b)).toEqual([13, 20]);
  });

  // @req FR-002, FR-529
  it("does not count the old addresses of the selected fixtures as an overlap", () => {
    const packed = show([
      spot(1, "S1", "16ch", 1, 1),
      spot(2, "S2", "16ch", 1, 17),
      spot(3, "S3", "16ch", 1, 33),
    ]);

    const plan = planEdit(packed, [1, 2, 3], edit({ addresses: { start: 17, gap: 0 } }));

    expect(plan.fixtures.map((f) => f.address)).toEqual([17, 33, 49]);
    expect(plan.overlaps).toEqual([]);
  });
});

describe("applying a change of a selection", () => {
  // @req US-095, FR-002, FR-529
  it("sends the selection in its order with the change and the confirmation", () => {
    const change = edit({ addresses: { start: 1, gap: 0 } });

    expect(editMessage(abcd, change, true)).toEqual({
      type: "EditFixtures",
      fixtures: abcd,
      edit: change,
      confirmed: true,
    });
  });
});

import { describe, expect, it } from "vitest";
import type { FixtureState } from "../src/protocol/FixtureState";
import type { State } from "../src/protocol/State";
import { fixturesByGroup, locateMessage, quickFixMessages } from "../src/lib/phonesetup";

function fixture(id: number, name: string, type_name: string): FixtureState {
  return {
    id,
    name,
    type_name,
    mode: "8ch",
    universe: 1,
    address: id * 10,
    channels: ["Intensity"],
    levels: {},
    invert_pan: false,
    invert_tilt: false,
    swap: false,
  };
}

function show(): State {
  return {
    fixture_types: [],
    fixtures: [
      fixture(1, "Front left", "LED PAR 64"),
      fixture(2, "Front right", "LED PAR 64"),
      fixture(3, "Back spot", "Spot 60"),
      fixture(4, "Haze", "Hazer"),
    ],
    universes: [],
    scenes: [],
    groups: [
      { name: "Front", fixtures: [1, 2] },
      { name: "Back", fixtures: [3] },
      { name: "Empty", fixtures: [] },
    ],
    palettes: [],
    fallback: null,
    hang_output: "Hold",
    output_enabled: true,
    frame_rate: 40,
    sparse_send: false,
    blackout: false,
    frozen: false,
    located: [],
    layouts: [],
    grand_master: 100,
    master_timeout_s: 30,
    fallback_active: false,
    preparing_nodes: false,
  };
}

const names = (list: ReturnType<typeof fixturesByGroup>) =>
  list.map((g) => [g.group, g.fixtures.map((f) => f.name)]);

describe("fixture list by group on the phone", () => {
  // @req US-107, FR-510
  it("lists the fixtures under their groups and the fixtures in no group last", () => {
    expect(names(fixturesByGroup(show(), ""))).toEqual([
      ["Front", ["Front left", "Front right"]],
      ["Back", ["Back spot"]],
      ["Empty", []],
      [null, ["Haze"]],
    ]);
  });

  // @req US-107, FR-510
  it("shows only fixtures whose name or fixture type contains the search text, any case", () => {
    expect(names(fixturesByGroup(show(), "par"))).toEqual([
      ["Front", ["Front left", "Front right"]],
    ]);
    expect(names(fixturesByGroup(show(), "SPOT"))).toEqual([["Back", ["Back spot"]]]);
    expect(names(fixturesByGroup(show(), "haze"))).toEqual([[null, ["Haze"]]]);
    expect(fixturesByGroup(show(), "nothing")).toEqual([]);
  });
});

describe("quick fixes to a fixture on the phone", () => {
  // @req US-107, FR-508
  it("changes name, universe and start address of the fixture", () => {
    const messages = quickFixMessages(show(), 3, {
      name: "Back centre",
      universe: 2,
      address: 101,
      group: "Back",
    });

    expect(messages).toEqual([
      {
        type: "EditFixtures",
        fixtures: [3],
        edit: {
          name: "Back centre",
          mode: null,
          universe: 2,
          addresses: { start: 101, gap: 0 },
        },
        confirmed: false,
      },
    ]);
  });

  // @req US-107, FR-508
  it("sends nothing for settings that stay as they are", () => {
    expect(
      quickFixMessages(show(), 3, { name: "Back spot", universe: 1, address: 30, group: "Back" }),
    ).toEqual([]);
  });

  // @req US-107, FR-508
  it("moves the fixture into the chosen group only (Q-276)", () => {
    const messages = quickFixMessages(show(), 1, {
      name: "Front left",
      universe: 1,
      address: 10,
      group: "Back",
    });

    expect(messages).toEqual([
      { type: "SetGroupFixtures", name: "Front", fixtures: [2] },
      { type: "SetGroupFixtures", name: "Back", fixtures: [3, 1] },
    ]);
  });

  // @req US-107, FR-508
  it("takes the fixture out of every group when no group is chosen", () => {
    expect(
      quickFixMessages(show(), 3, { name: "Back spot", universe: 1, address: 30, group: null }),
    ).toEqual([{ type: "SetGroupFixtures", name: "Back", fixtures: [] }]);
  });

  // @req US-107, FR-508
  it("locates the fixture", () => {
    expect(locateMessage(3)).toEqual({ type: "Locate", fixtures: [3] });
  });
});

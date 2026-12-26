// Live displays: the drawer group, the properties and what each display shows
// (US-602 to US-605).
import { describe, expect, it } from "vitest";
import {
  DISPLAY_KINDS,
  displayItems,
  displayOf,
  isDisplay,
  meterBars,
  planOf,
  setDisplay,
  standardControlsHint,
  statusView,
  tileColumns,
  tilesOf,
  toggleTile,
  tileDetails,
  phoneStatus,
  displayMinHeight,
  type LightReading,
} from "../src/lib/displays";
import { dropItem, kindInfo, labelOf, targetsOf } from "../src/lib/pages";
import { matrixRows } from "../src/lib/linking";
import { phoneGrid } from "../src/lib/controlpages";
import type { Control } from "../src/protocol/Control";
import type { ControlKind } from "../src/protocol/ControlKind";
import type { Layout } from "../src/protocol/Layout";
import type { State } from "../src/protocol/State";
import { at, layout, show } from "./fixtures/show";

function display(kind: ControlKind, patch: Partial<Control> = {}): Control {
  return { name: "D", kind, x: 1, y: 1, w: 4, h: 1, ...patch };
}

function withControls(controls: Control[]): Layout {
  return { name: "Desk", columns: 8, rows: 6, pages: [{ name: "Front", controls }] };
}

const wash = () => show({ groups: [{ name: "Wash", fixtures: [2, 1] }] });

describe("the drawer group Displays", () => {
  // @req US-602, FR-906
  it("offers the four kinds with a line each and their default sizes", () => {
    expect(DISPLAY_KINDS.map((k) => [k.name, k.w, k.h])).toEqual([
      ["Fixture colours", 4, 1],
      ["Fixture plan", 3, 2],
      ["Level meter", 2, 2],
      ["Status", 2, 2],
    ]);
    expect(DISPLAY_KINDS.every((k) => k.description.length > 0)).toBe(true);
    expect(displayItems().map((i) => i.item)).toEqual(
      DISPLAY_KINDS.map((k) => ({ type: "Kind", kind: k.kind })),
    );
  });

  // @req FR-906
  it("names the displays in the hint about the standard controls", () => {
    for (const k of DISPLAY_KINDS) expect(standardControlsHint()).toContain(k.name.toLowerCase());
  });

  // @req FR-906
  it("creates a display of the default size on an empty cell", () => {
    const edit = dropItem(withControls([]), 0, 1, 1, { type: "Kind", kind: "FixtureColours" });
    const made = at(at(edit.layout.pages, 0).controls, 0);
    expect([made.kind, made.w, made.h]).toEqual(["FixtureColours", 4, 1]);
    expect(kindInfo("FixturePlan").name).toBe("Fixture plan");
    expect(labelOf(made)).toBe("Fixture colours");
  });

  // @req FR-907
  it("takes no target that is dropped on it", () => {
    const page = withControls([display("FixtureColours")]);
    const edit = dropItem(page, 0, 1, 1, { type: "Scene", name: "Intro" });
    expect(edit.error).toContain("no targets");
    expect(targetsOf(at(at(edit.layout.pages, 0).controls, 0))).toEqual([]);
  });

  // @req FR-907
  it("is left out of the connection matrix", () => {
    const page = withControls([display("FixtureColours"), display("Status", { y: 2 })]);
    expect(matrixRows(page, show({ layouts: [page] }), "all").rows).toEqual([]);
    expect(isDisplay(display("LevelMeter"))).toBe(true);
    expect(isDisplay(at(at(layout().pages, 0).controls, 0))).toBe(false);
  });
});

describe("properties of a display", () => {
  // @req FR-901, FR-908
  it("shows the output as a row with intensity bar and tap until set otherwise", () => {
    expect(displayOf(display("FixtureColours"))).toEqual({
      group: null,
      meters: [],
      shown: "Output",
      layout: "Row",
      intensity_bar: true,
      tap_values: true,
      names: false,
    });
  });

  // @req FR-908, FR-915
  it("stores the source, the value shown, the layout and the options", () => {
    const edit = setDisplay(withControls([display("FixtureColours")]), 0, 0, {
      group: "Wash",
      shown: "BeforeMasters",
      layout: "Grid",
      names: true,
    });
    const kept = at(at(edit.layout.pages, 0).controls, 0);
    expect(kept.display).toMatchObject({
      group: "Wash",
      shown: "BeforeMasters",
      layout: "Grid",
      names: true,
      intensity_bar: true,
    });
  });
});

describe("the tiles of a group", () => {
  // @req US-602, FR-909
  it("has one tile per fixture in the order of the group", () => {
    expect(tilesOf(wash(), "Wash").map((t) => [t.fixture, t.name, t.number])).toEqual([
      [2, "Par 2", 1],
      [1, "Par 1", 2],
    ]);
    expect(tilesOf(wash(), "Gone")).toEqual([]);
  });

  // @req FR-909, FR-914
  it("stands in one row, in rows of 6 as a grid, and 6 wide on a phone", () => {
    expect(tileColumns("Row", 12, false)).toBe(12);
    expect(tileColumns("Grid", 12, false)).toBe(6);
    expect(tileColumns("Row", 12, true)).toBe(6);
  });

  // @req US-602, FR-910
  it("opens the values of a tile and closes them on a second tap", () => {
    expect(toggleTile(null, 2, true)).toBe(2);
    expect(toggleTile(2, 2, true)).toBeNull();
    expect(toggleTile(2, 1, true)).toBe(1);
    expect(toggleTile(null, 2, false)).toBeNull();
  });

  // @req US-602, FR-910
  it("names the fixture, its values from 0 to 255 and the source of its colour", () => {
    const reading: LightReading = {
      colour: "#ff8000",
      intensity: 0.5,
      red: 255,
      green: 128,
      blue: 0,
      dimmer: 128,
      source: "effect Rainbow chase",
    };
    expect(tileDetails(wash(), 2, reading)).toEqual({
      name: "Par 2",
      values: "R 255 · G 128 · B 0 · Dim 128",
      source: "from effect Rainbow chase",
    });
    expect(tileDetails(wash(), 2, { ...reading, source: null }).source).toBe("");
  });
});

describe("the fixture plan", () => {
  const placed = (): State =>
    show({
      groups: [{ name: "Spots", fixtures: [3, 4, 1] }],
      placements: [
        { fixture: 3, x: 0.25, y: 0.5 },
        { fixture: 4, x: 0.75, y: 0.5 },
      ],
    });

  // @req US-603, FR-911
  it("places each tile where its fixture stands, the area around them with a tile of margin", () => {
    const plan = planOf(placed(), "Spots");
    const [left, right] = [at(plan.placed, 0), at(plan.placed, 1)];
    expect(left.fixture).toBe(3);
    expect(left.x).toBeGreaterThan(0);
    expect(right.x).toBeLessThan(100);
    expect(left.x).toBeLessThan(right.x);
    expect(left.x + right.x).toBeCloseTo(100);
    expect(left.y).toBeCloseTo(50);
  });

  // @req US-603, FR-911
  it("shows fixtures that are not on the stage plan in a row below, and says so when none is", () => {
    expect(planOf(placed(), "Spots").unplaced.map((t) => t.fixture)).toEqual([1]);
    const none = planOf(show({ groups: [{ name: "Spots", fixtures: [3] }] }), "Spots");
    expect(none.placed).toEqual([]);
    expect(none.unplaced.map((t) => t.fixture)).toEqual([3]);
    expect(none.nonePlaced).toBe(true);
    expect(planOf(placed(), "Spots").nonePlaced).toBe(false);
  });
});

describe("the level meter", () => {
  // @req US-604, FR-912
  it("shows a bar per channel, group channel and effect output with its value in percent", () => {
    const control = display("LevelMeter", {
      display: {
        meters: [
          { type: "Channel", universe: 1, channel: 1 },
          { type: "GroupChannel", group: "Pars", channel: "Dimmer" },
          { type: "Output", instance: "Chase", output: "Level" },
        ],
      } as Control["display"],
    });
    const bars = meterBars(show(), control, [30, 100, undefined]);
    expect(bars.map((b) => [b.name, b.percent])).toEqual([
      ["Par 1 · Intensity", 30],
      ["Pars · Dimmer", 100],
      ["Chase · Level", null],
    ]);
  });
});

describe("the status display", () => {
  const now = 1_000_000;
  const session = { quantise: "Bar", beat: 6, at_ms: now, columns: [] } as State["session"];

  // @req US-604, FR-913
  it("shows tempo, beat, bar, scene, running effects with their groups and the masters", () => {
    const view = statusView(
      show({
        show_tempo: 124,
        session,
        status_scene: "Verse 2",
        raised_scenes: ["A", "B"],
        speed_master: 150,
        grand_master: 80,
        running_effects: ["Rainbow chase"],
        effects: {
          instances: [
            {
              name: "Rainbow chase",
              definition: "Rainbow",
              targets: [{ type: "Group", group: "Wash" }],
            },
            { name: "Ballyhoo", definition: "Bally", targets: [{ type: "Group", group: "Spots" }] },
          ],
        },
      }),
      now,
    );
    expect(view).toEqual({
      bpm: 124,
      beat: 3,
      beats: 4,
      bar: 2,
      scene: "Verse 2 +2",
      effects: [{ name: "Rainbow chase", group: "Wash" }],
      speed: 150,
      grandMaster: 80,
    });
  });

  // @req FR-913
  it("shows None without a scene or a running effect", () => {
    const view = statusView(show({ session }), now);
    expect(view.scene).toBe("None");
    expect(view.effects).toEqual([]);
    expect([view.speed, view.bpm]).toEqual([100, 120]);
  });
});

describe("displays on a phone", () => {
  // @req US-605, FR-914
  it("lays colours and plan across the full width and meters in the grid", () => {
    const placedControls = phoneGrid(
      [
        display("FixtureColours", { name: "C", w: 2 }),
        display("FixturePlan", { name: "P", y: 2, w: 3, h: 2 }),
        display("LevelMeter", { name: "M", y: 4, w: 2, h: 2 }),
      ],
      (c) => displayMinHeight(c, wash()),
    );
    expect(placedControls.map((c) => c.w)).toEqual([4, 4, 2]);
  });

  // @req US-605, FR-914
  it("makes a colour grid tall enough for its rows of 6", () => {
    const many = show({
      groups: [{ name: "Wash", fixtures: Array.from({ length: 24 }, () => 1) }],
    });
    const control = display("FixtureColours", { display: { group: "Wash" } as Control["display"] });
    expect(displayMinHeight(control, many)).toBeGreaterThan(displayMinHeight(control, wash()));
  });

  // @req US-605, FR-914
  it("makes a status card no higher than what it shows", () => {
    const one = show({ running_effects: ["Glow"] });
    const placedControls = phoneGrid([display("Status", { w: 2, h: 4 })], (c) =>
      displayMinHeight(c, one),
    );
    expect(at(placedControls, 0).h).toBe(2);
    expect(displayMinHeight(display("Status"), show({ running_effects: ["A", "B"] }))).toBe(3);
  });

  // @req US-605, FR-914
  it("takes tempo and beat of the first status display of the page into the top bar", () => {
    const controls = [display("Fader", { name: "F" }), display("Status", { name: "S" })];
    expect(phoneStatus(controls)?.name).toBe("S");
    expect(phoneStatus([at(controls, 0)])).toBeUndefined();
  });
});

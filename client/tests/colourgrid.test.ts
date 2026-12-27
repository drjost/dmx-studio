// @vitest-environment node
// The Colour grid control: fixed channel values as coloured buttons (US-660).
import { describe, expect, it } from "vitest";
import { render } from "svelte/server";
import LiveControl from "../src/components/LiveControl.svelte";
import ColourGridProperties from "../src/components/ColourGridProperties.svelte";
import {
  addGridColour,
  DEFAULT_GRID,
  gridColours,
  gridPressMessages,
  gridShape,
  moveGridColour,
  removeGridColour,
  renameGridColour,
  screenColour,
  setGridIntensity,
  setGridValue,
} from "../src/lib/colourgrid";
import { drivenAttributes, fixedAttribute } from "../src/lib/linking";
import { drawerItems, dropItem, targetsOf } from "../src/lib/pages";
import { cardMinHeight } from "../src/lib/phone";
import type { Control } from "../src/protocol/Control";
import type { GridColour } from "../src/protocol/GridColour";
import type { Layout } from "../src/protocol/Layout";
import type { Link } from "../src/protocol/Link";
import { at, fixture, show } from "./fixtures/show";

const amber: GridColour = {
  name: "amber",
  red: 255,
  green: 128,
  blue: 0,
  amber: 255,
  white: 40,
  uv: 10,
};

function grid(targets: Link[], extra: Partial<Control> = {}): Control {
  return { name: "Grid", kind: "ColourGrid", x: 1, y: 1, w: 3, h: 2, targets, ...extra };
}

const pars: Link[] = [{ type: "Group", name: "Pars" }];
const percent = (v: number) => (v / 255) * 100;

/** Par 1 is RGB, Par 2 is RGBAW+UV. */
const rig = () =>
  show({
    fixtures: [
      fixture(1, "Par 1", ["Intensity", "Red", "Green", "Blue"], 1),
      fixture(2, "Par 2", ["Intensity", "Red", "Green", "Blue", "Amber", "White", "UV"], 5),
      fixture(3, "Dimmer", ["Intensity"], 12),
    ],
  });

describe("creating a colour grid", () => {
  // @req US-660, FR-1160
  it("is created from the drawer, 3 x 2, without targets, with the twelve colours", () => {
    expect(drawerItems(show(), "Controls").map((i) => i.name)).toContain("Colour grid");
    const layout: Layout = {
      name: "Desk",
      columns: 8,
      rows: 6,
      pages: [{ name: "Main", controls: [] }],
    };
    const edit = dropItem(layout, 0, 1, 1, { type: "Kind", kind: "ColourGrid" });
    const made = at(at(edit.layout.pages, 0).controls, 0);
    expect(made).toMatchObject({ kind: "ColourGrid", w: 3, h: 2 });
    expect(targetsOf(made)).toEqual([]);
    expect(made.grid).toEqual(DEFAULT_GRID);
    expect(DEFAULT_GRID.map((c) => c.name)).toEqual([
      "red",
      "orange",
      "amber",
      "yellow",
      "green",
      "cyan",
      "blue",
      "magenta",
      "pink",
      "warm white",
      "cold white",
      "full white",
    ]);
  });
});

describe("pressing a cell", () => {
  // @req US-660, FR-1161
  it("sends exactly the values to the channels the fixtures have, as the control", () => {
    const messages = gridPressMessages(grid(pars), rig(), [], amber);
    const set = (attribute: string, fixtures: number[], value: number) => ({
      type: "Set",
      fixtures,
      attribute,
      level: percent(value),
      source: "Grid",
    });
    expect(messages).toEqual([
      set("Red", [2, 1], 255),
      set("Green", [2, 1], 128),
      set("Blue", [2, 1], 0),
      set("Amber", [2], 255),
      set("White", [2], 40),
      set("UV", [2], 10),
    ]);
  });

  // @req US-660, FR-1161
  it("works on the selection without targets and sends nothing where no channel is", () => {
    expect(gridPressMessages(grid([]), rig(), [3], amber)).toEqual([]);
    expect(gridPressMessages(grid([]), rig(), [1], amber).map((m) => m.type)).toEqual([
      "Set",
      "Set",
      "Set",
    ]);
  });

  // @req US-660, FR-1165
  it("sends the intensity only where the property is on", () => {
    const intensity = (control: Control) =>
      gridPressMessages(control, rig(), [], amber).filter(
        (m) => m.type === "Set" && m.attribute === "Intensity",
      );
    const control = grid([...pars, { type: "Fixture", fixture: 3 }]);
    expect(intensity(control)).toEqual([]);
    const on = setGridIntensity(control, 80);
    expect(intensity(on)).toEqual([
      { type: "Set", fixtures: [2, 1, 3], attribute: "Intensity", level: 80, source: "Grid" },
    ]);
    expect(setGridIntensity(on, undefined)).not.toHaveProperty("grid_intensity");
    expect(setGridIntensity(control, 130).grid_intensity).toBe(100);
  });

  // @req US-660, FR-1162
  it("names the channels it drives, for the matrix and the properties", () => {
    expect(drivenAttributes(grid(pars))).toEqual(["Red", "Green", "Blue", "Amber", "White", "UV"]);
    expect(drivenAttributes(grid(pars, { grid_intensity: 50 }))).toContain("Intensity");
    expect(fixedAttribute(grid(pars))).toBe("Colour channels");
  });
});

describe("cells", () => {
  const of = (v: Partial<GridColour>): GridColour => ({
    name: "c",
    red: 0,
    green: 0,
    blue: 0,
    amber: 0,
    white: 0,
    uv: 0,
    ...v,
  });

  // @req US-660, FR-1163
  it("approximates the values as a screen colour", () => {
    expect(screenColour(of({ red: 255 }))).toBe("rgb(255, 0, 0)");
    expect(screenColour(of({ white: 255 }))).toBe("rgb(255, 255, 255)");
    expect(screenColour(of({ amber: 255 }))).toBe("rgb(255, 191, 0)");
    expect(screenColour(of({ uv: 255 }))).toBe("rgb(102, 0, 230)");
    expect(screenColour(of({}))).toBe("rgb(0, 0, 0)");
    // Sums above full keep their hue.
    expect(screenColour(of({ red: 255, green: 255, white: 255 }))).toBe("rgb(255, 255, 128)");
  });

  // @req US-660, FR-1164
  it("takes the columns and rows that make the cells largest", () => {
    expect(gridShape(12, 300, 200)).toEqual({ columns: 4, rows: 3 });
    expect(gridShape(12, 800, 80)).toEqual({ columns: 12, rows: 1 });
    expect(gridShape(12, 80, 800)).toEqual({ columns: 1, rows: 12 });
    expect(gridShape(0, 100, 100)).toEqual({ columns: 1, rows: 1 });
  });

  // @req US-660, FR-1163, FR-1164
  it("draws one button per colour in its colour, none lit before a press", () => {
    const html = render(LiveControl, {
      props: { control: grid(pars, { grid: [amber] }), show: rig(), selection: [], send: () => {} },
    }).body;
    expect(html).toContain('aria-label="amber"');
    expect(html).toContain(screenColour(amber));
    expect(html).toContain('aria-pressed="false"');
    expect(html).not.toContain('aria-pressed="true"');
  });

  // @req US-660, FR-1160
  it("needs the height of a palette on the phone", () => {
    expect(cardMinHeight(grid([]))).toBe(3);
  });
});

describe("editing the colours", () => {
  const two = grid([], { grid: [amber, { ...amber, name: "blue" }] });
  const names = (c: Control) => gridColours(c).map((g) => g.name);

  // @req US-660, FR-1166
  it("adds, removes, reorders, renames and sets values", () => {
    expect(names(addGridColour(two))).toEqual(["amber", "blue", "Colour 3"]);
    expect(names(removeGridColour(two, "amber"))).toEqual(["blue"]);
    expect(names(moveGridColour(two, "blue", -1))).toEqual(["blue", "amber"]);
    expect(names(moveGridColour(two, "amber", -1))).toEqual(["amber", "blue"]);
    expect(names(renameGridColour(two, "amber", " gold "))).toEqual(["gold", "blue"]);
    // Names stay unique and not empty.
    expect(names(renameGridColour(two, "amber", "blue"))).toEqual(["amber", "blue"]);
    expect(names(renameGridColour(two, "amber", " "))).toEqual(["amber", "blue"]);
    expect(at(gridColours(setGridValue(two, "amber", "white", 300)), 0).white).toBe(255);
    expect(at(gridColours(setGridValue(two, "amber", "red", 12.6)), 0).red).toBe(13);
    expect(gridColours(two)[0]).toEqual(amber);
    expect(names(removeGridColour(removeGridColour(two, "amber"), "blue"))).toEqual([]);
  });

  // @req US-660, FR-1166, FR-1165
  it("offers the values and the intensity in the properties", () => {
    const html = render(ColourGridProperties, {
      props: { control: two, onchange: () => {} },
    }).body;
    for (const text of [
      "Red of amber",
      "UV of blue",
      "Move blue up",
      "Remove amber",
      "Add colour",
    ]) {
      expect(html).toContain(text);
    }
    expect(html).toContain("Also set intensity to");
  });
});

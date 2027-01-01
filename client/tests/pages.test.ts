import { describe, expect, it } from "vitest";
import {
  COLUMNS,
  DRAWER_TABS,
  ROWS,
  addPage,
  canDeletePage,
  colourOf,
  deleteControl,
  deleteNeedsConfirmation,
  deletePage,
  drawerItems,
  dropItem,
  duplicateControl,
  duplicatePage,
  fits,
  labelOf,
  leftOutText,
  moveControlTo,
  movePage,
  renamePage,
  resizeControlBy,
  setColour,
  setLabel,
  targetsOf,
  updateControl,
} from "../src/lib/pages";
import type { Layout } from "../src/protocol/Layout";
import { at, layout, show } from "./fixtures/show";

const controls = (l: Layout, page = 0) => at(l.pages, page).controls;

describe("the 8 × 6 grid", () => {
  // @req US-156, FR-1622
  it("places controls on 8 columns and 6 rows, each cell held by one control at most", () => {
    const page = at(layout().pages, 0);
    expect([COLUMNS, ROWS]).toEqual([8, 6]);
    expect(fits(page, { x: 8, y: 6, w: 1, h: 1 })).toBe(true);
    expect(fits(page, { x: 8, y: 1, w: 2, h: 1 })).toBe(false);
    expect(fits(page, { x: 1, y: 6, w: 1, h: 2 })).toBe(false);
    expect(fits(page, { x: 2, y: 3, w: 1, h: 1 })).toBe(false);
  });

  // @req US-156, FR-544
  it("names the controls that did not fit when the page was converted", () => {
    expect(leftOutText({ name: "Show", controls: [], left_out: ["Extra", "Wide"] })).toBe(
      "Did not fit the 8 × 6 grid: Extra, Wide. Place them again.",
    );
    expect(leftOutText({ name: "Show", controls: [] })).toBeNull();
  });
});

describe("control pages", () => {
  // @req US-157, FR-383
  it("adds an empty page after the last one and shows it", () => {
    const edit = addPage(layout(2));
    expect(edit.layout.pages.map((p) => p.name)).toEqual(["Show", "Page 2", "Page 3"]);
    expect(edit.page).toBe(2);
    const taken: Layout = {
      ...layout(),
      pages: [...layout().pages, { name: "Page 2", controls: [] }],
    };
    taken.pages[0] = { ...at(taken.pages, 0), name: "Page 3" };
    expect(addPage(taken).layout.pages[2]?.name).toBe("Page 3 2");
  });

  // @req US-157, FR-384
  it("duplicates a page with every control directly after it as 'name copy'", () => {
    const edit = duplicatePage(layout(2), 0);
    expect(edit.layout.pages.map((p) => p.name)).toEqual(["Show", "Show copy", "Page 2"]);
    expect(edit.page).toBe(1);
    const copy = controls(edit.layout, 1);
    expect(copy.map((c) => [c.x, c.y, c.w, c.h, c.kind])).toEqual(
      controls(layout()).map((c) => [c.x, c.y, c.w, c.h, c.kind]),
    );
    expect(copy[0]?.targets).toEqual([{ type: "Scene", name: "Intro" }]);
    expect(duplicatePage(edit.layout, 0).layout.pages[1]?.name).toBe("Show copy 2");
  });

  // @req US-157, FR-385
  it("renames a page and keeps the old name of an empty or taken name with the reason", () => {
    expect(renamePage(layout(2), 1, "Encore").layout.pages[1]?.name).toBe("Encore");
    const empty = renamePage(layout(2), 1, "  ");
    const taken = renamePage(layout(2), 1, "Show");
    expect(empty.error).toContain("name");
    expect(taken.error).toContain("Show");
    expect(taken.layout).toEqual(layout(2));
  });

  // @req US-157, FR-386
  it("moves a page one place to the left or right", () => {
    const right = movePage(layout(3), 0, 1);
    expect(right.layout.pages.map((p) => p.name)).toEqual(["Page 2", "Show", "Page 3"]);
    expect(right.page).toBe(1);
    expect(movePage(layout(3), 0, -1).error).not.toBeNull();
  });

  // @req US-157, FR-387
  it("asks before deleting a page with controls, shows the page to its left and keeps the last page", () => {
    expect(deleteNeedsConfirmation(layout(2), 0)).toBe(true);
    expect(deleteNeedsConfirmation(layout(2), 1)).toBe(false);
    const edit = deletePage(layout(3), 2);
    expect(edit.layout.pages).toHaveLength(2);
    expect(edit.page).toBe(1);
    expect(canDeletePage(layout(1))).toBe(false);
    expect(deletePage(layout(1), 0).error).not.toBeNull();
  });
});

describe("the drawer of the edit mode", () => {
  // @req US-158, FR-1620
  it("has the tabs Controls, Scenes, Effects, Groups, Palettes and Functions", () => {
    expect(DRAWER_TABS).toEqual([
      "Controls",
      "Scenes",
      "Effects",
      "Groups",
      "Palettes",
      "Functions",
    ]);
    const s = show({
      effects: {
        instances: [
          { name: "Strobe", definition: "Ramp", targets: [{ type: "Group", group: "Pars" }] },
        ],
      },
    });
    expect(drawerItems(s, "Controls").map((i) => i.name)).toEqual([
      "Fader",
      "Button",
      "Colour picker",
      "XY pad",
      "Knob",
      "Crossfader",
      "Scene list",
      "Gobo wheel",
      "Label",
      "Colour mixer",
      "Positions",
      "Colour grid",
    ]);
    expect(drawerItems(s, "Scenes").map((i) => i.name)).toEqual(["Intro", "Chorus"]);
    expect(drawerItems(s, "Effects").map((i) => i.name)).toEqual(["Strobe"]);
    expect(drawerItems(s, "Groups").map((i) => i.name)).toEqual(["Pars", "Spots"]);
    expect(drawerItems(s, "Palettes").map((i) => i.name)).toEqual(["Brand"]);
    expect(drawerItems(s, "Functions").map((i) => i.name)).toEqual([
      "Next scene",
      "Release all channels",
      "Stop all effects",
    ]);
  });
});

describe("dropping items on the page", () => {
  // @req US-158, FR-390
  it("creates a linked control on an empty cell and selects it", () => {
    const scene = dropItem(layout(), 0, 4, 1, { type: "Scene", name: "Chorus" });
    expect(controls(scene.layout)[2]).toMatchObject({
      kind: "Button",
      behaviour: "Go",
      x: 4,
      y: 1,
      w: 1,
      h: 1,
      targets: [{ type: "Scene", name: "Chorus" }],
    });
    expect(scene.selected).toBe(2);
    const group = dropItem(layout(), 0, 4, 1, { type: "Group", name: "Pars" });
    expect(controls(group.layout)[2]).toMatchObject({
      kind: "Fader",
      behaviour: "Level",
      w: 1,
      h: 3,
    });
    const palette = dropItem(layout(), 0, 4, 1, { type: "Palette", name: "Brand" });
    expect(controls(palette.layout)[2]).toMatchObject({ kind: "ColourRow", w: 3, h: 1 });
    const anim = dropItem(layout(), 0, 4, 1, { type: "Effect", name: "Strobe" });
    expect(controls(anim.layout)[2]).toMatchObject({ kind: "Button", behaviour: "Toggle" });
    const fn = dropItem(layout(), 0, 4, 1, { type: "Function", function: "NextScene" });
    expect(controls(fn.layout)[2]).toMatchObject({ kind: "Button", behaviour: "Go" });
  });

  // @req US-158, FR-390
  it("makes a control lower and then narrower until it fits the free cells", () => {
    // a palette row of 3 × 1 dropped at column 7 becomes 2 × 1
    const row = dropItem(layout(), 0, 7, 1, { type: "Palette", name: "Brand" });
    expect(controls(row.layout)[2]).toMatchObject({ x: 7, w: 2, h: 1 });
    // a group fader of 1 × 3 dropped at row 5 becomes 1 × 2
    const fader = dropItem(layout(), 0, 5, 5, { type: "Group", name: "Pars" });
    expect(controls(fader.layout)[2]).toMatchObject({ w: 1, h: 2 });
  });

  // @req US-158, FR-391
  it("creates an unlinked control of a kind in its default size", () => {
    const sizes = [
      ["ColourPicker", 2, 2],
      ["PositionPad", 2, 2],
      ["Knob", 1, 1],
      ["Crossfader", 3, 1],
      ["GoboWheel", 3, 1],
      ["Label", 2, 1],
      ["ColourMixer", 3, 2],
      ["Positions", 4, 1],
      ["Fader", 1, 3],
      ["Button", 1, 1],
    ] as const;
    for (const [kind, w, h] of sizes) {
      const edit = dropItem(layout(), 0, 3, 1, { type: "Kind", kind });
      const made = at(controls(edit.layout), 2);
      expect(made).toMatchObject({ kind, x: 3, y: 1, w, h });
      expect(targetsOf(made)).toEqual([]);
      expect(edit.selected).toBe(2);
    }
  });

  // @req US-158, FR-392
  it("adds a dropped item to the targets of a control unless it has it", () => {
    const edit = dropItem(layout(), 0, 1, 1, { type: "Effect", name: "Strobe" });
    expect(controls(edit.layout)[0]?.targets).toEqual([
      { type: "Scene", name: "Intro" },
      { type: "Effect", name: "Strobe" },
    ]);
    expect(edit.selected).toBe(0);
    const again = dropItem(edit.layout, 0, 1, 1, { type: "Effect", name: "Strobe" });
    expect(again.layout).toEqual(edit.layout);
    expect(dropItem(layout(), 0, 2, 2, { type: "Kind", kind: "Knob" }).error).not.toBeNull();
  });
});

describe("selecting a control in edit mode", () => {
  // @req US-158, FR-389
  it("changes label, targets, behaviour and colour of the selected control without moving it", () => {
    const edit = updateControl(layout(), 0, 1, {
      behaviour: "Attribute",
      attribute: "Zoom",
      targets: [{ type: "Group", name: "Spots" }],
    });
    expect(at(controls(edit.layout), 1)).toMatchObject({
      x: 2,
      y: 1,
      w: 1,
      h: 3,
      behaviour: "Attribute",
      attribute: "Zoom",
      targets: [{ type: "Group", name: "Spots" }],
    });
    expect(edit.selected).toBe(1);
    expect(updateControl(layout(), 0, 5, { label: "x" }).error).not.toBeNull();
  });
});

describe("moving and resizing controls", () => {
  // @req US-158, FR-394
  it("moves a control to a cell where it fits whole and otherwise leaves it", () => {
    expect(controls(moveControlTo(layout(), 0, 1, 5, 4).layout)[1]).toMatchObject({ x: 5, y: 4 });
    for (const [x, y] of [
      [1, 1],
      [2, 5],
      [9, 1],
    ]) {
      const edit = moveControlTo(layout(), 0, 1, x ?? 0, y ?? 0);
      expect(edit.error).not.toBeNull();
      expect(edit.layout).toEqual(layout());
    }
  });

  // @req US-158, FR-1622
  it("resizes a control by one cell only if it stays at least 1 × 1, inside and off other controls", () => {
    expect(controls(resizeControlBy(layout(), 0, 1, 1, 0).layout)[1]).toMatchObject({ w: 2, h: 3 });
    expect(controls(resizeControlBy(layout(), 0, 1, 0, -1).layout)[1]).toMatchObject({
      w: 1,
      h: 2,
    });
    expect(resizeControlBy(layout(), 0, 0, -1, 0).error).not.toBeNull();
    expect(resizeControlBy(layout(), 0, 0, 1, 0).error).not.toBeNull();
    const tall = moveControlTo(layout(), 0, 1, 2, 4).layout;
    expect(resizeControlBy(tall, 0, 1, 0, 1).error).not.toBeNull();
  });
});

describe("styling, copying and deleting controls", () => {
  // @req US-159, FR-396
  it("shows the label and colour set, else the first target's name and type colour", () => {
    const go = at(controls(layout()), 0);
    expect(labelOf(go)).toBe("Intro");
    expect(colourOf(go)).toBe("var(--kind-scene)");
    const styled = setColour(setLabel(layout(), 0, 0, "Start").layout, 0, 0, "Purple").layout;
    expect(labelOf(at(controls(styled), 0))).toBe("Start");
    expect(colourOf(at(controls(styled), 0))).toBe("var(--control-purple)");
    const reset = setColour(setLabel(styled, 0, 0, "").layout, 0, 0, null).layout;
    expect(labelOf(at(controls(reset), 0))).toBe("Intro");
    expect(colourOf(at(controls(reset), 0))).toBe("var(--kind-scene)");
    expect(labelOf(at(controls(layout()), 1))).toBe("Fader");
  });

  // @req US-159, FR-397
  it("places a copy on the first free place row by row and selects it", () => {
    const edit = duplicateControl(layout(), 0, 1);
    const copy = at(controls(edit.layout), 2);
    expect(copy).toMatchObject({ kind: "Fader", x: 3, y: 1, w: 1, h: 3 });
    expect(copy.name).not.toBe(at(controls(layout()), 1).name);
    expect(edit.selected).toBe(2);
    const go = duplicateControl(layout(), 0, 0);
    expect(controls(go.layout)[2]).toMatchObject({
      x: 3,
      y: 1,
      targets: [{ type: "Scene", name: "Intro" }],
    });
  });

  // @req US-159, FR-398
  it("deletes a control at once and frees its cells", () => {
    const edit = deleteControl(layout(), 0, 1);
    expect(edit.error).toBeNull();
    expect(controls(edit.layout)).toHaveLength(1);
    expect(fits(at(edit.layout.pages, 0), { x: 2, y: 1, w: 1, h: 3 })).toBe(true);
  });
});

describe("page-specific grid sizes", () => {
  // @req US-903, FR-1622
  it("copies the size, gives a new page 8 × 6 and edits inside the correct grid", () => {
    const desk = layout(2);
    Object.assign(at(desk.pages, 0), { columns: 12, rows: 8 });
    const copied = duplicatePage(desk, 0).layout;
    expect(at(copied.pages, 1)).toMatchObject({ columns: 12, rows: 8 });
    const added = addPage(copied);
    expect(added.page).toBe(3);
    for (const index of [2, 3]) {
      const page = at(added.layout.pages, index);
      expect(fits(page, { x: 8, y: 6, w: 1, h: 1 })).toBe(true);
      expect(fits(page, { x: 9, y: 6, w: 1, h: 1 })).toBe(false);
      expect(fits(page, { x: 8, y: 7, w: 1, h: 1 })).toBe(false);
    }
    const moved = moveControlTo(copied, 1, 0, 12, 8);
    expect(moved.error).toBeNull();
    expect(controls(moved.layout, 1)[0]).toMatchObject({ x: 12, y: 8 });
    expect(controls(moved.layout, 0)[0]).toMatchObject({ x: 1, y: 1 });
  });

  // @req US-903, FR-1622
  it("keeps a control at the edge of a small page when dragged or widened past it", () => {
    const desk = layout();
    Object.assign(at(desk.pages, 0), { columns: 3, rows: 3 });
    Object.assign(at(controls(desk), 0), { x: 3, y: 3 });
    for (const edit of [
      moveControlTo(desk, 0, 0, 4, 3),
      moveControlTo(desk, 0, 0, 3, 4),
      resizeControlBy(desk, 0, 0, 1, 0),
      resizeControlBy(desk, 0, 0, 0, 1),
    ]) {
      expect(edit.error).not.toBeNull();
      expect(controls(edit.layout)[0]).toMatchObject({ x: 3, y: 3, w: 1, h: 1 });
    }
  });
});

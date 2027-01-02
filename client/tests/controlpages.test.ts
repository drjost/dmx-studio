import { describe, expect, it } from "vitest";
import type { Control } from "../src/protocol/Control";
import type { Layout } from "../src/protocol/Layout";
import type { State } from "../src/protocol/State";
import {
  DEFAULT_SIZE,
  ROWS,
  addControl,
  chooseLayout,
  chosenLayout,
  editMessage,
  emptyCells,
  faderMessage,
  linkControl,
  linkMissing,
  moveControl,
  pageTabs,
  phoneGrid,
  pressMessage,
  releaseMessage,
  removeControl,
  resizeControl,
  visiblePages,
  type DeviceStorage,
} from "../src/lib/controlpages";

function show(patch: Partial<State> = {}): State {
  return {
    fixture_types: [],
    fixtures: [],
    universes: [],
    scenes: [{ name: "Warm wash", fade_ms: 0, values: [] }],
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
    ...patch,
  };
}

const button: Control = {
  name: "Warm wash",
  kind: "Button",
  x: 1,
  y: 1,
  w: 1,
  h: 1,
  link: { type: "Scene", name: "Warm wash" },
};
const fader: Control = { name: "Front", kind: "Fader", x: 2, y: 1, w: 1, h: 4 };

/** "Phone" on the 8 × 6 grid, the page "Show" with a button at 1,1 and a fader at 2,1. */
function phone(pages = 1): Layout {
  return {
    name: "Phone",
    columns: 8,
    rows: 6,
    pages: Array.from({ length: pages }, (_, i) =>
      i === 0
        ? { name: "Show", controls: [button, fader] }
        : { name: `Page ${i + 1}`, controls: [] },
    ),
  };
}

function memory(): DeviceStorage {
  const items = new Map<string, string>();
  return {
    getItem: (key) => items.get(key) ?? null,
    setItem: (key, value) => void items.set(key, value),
  };
}

describe("editing a control page", () => {
  // @req US-014, FR-039
  it("adds a control in its default size on an empty cell", () => {
    const { layout, error } = addControl(phone(), 0, "PositionPad", 3, 1);

    expect(error).toBeNull();
    const added = layout.pages[0]?.controls[2];
    expect(added).toMatchObject({ kind: "PositionPad", x: 3, y: 1, w: 2, h: 2 });
    expect(added?.name).not.toBe("");
    expect(DEFAULT_SIZE.Fader).toEqual({ w: 1, h: 3 });
  });

  // @req US-014, FR-039
  it("moves and resizes a control by cells", () => {
    const moved = moveControl(phone(), 0, 1, 1, 1);
    const resized = resizeControl(moved.layout, 0, 1, 1, 1);

    expect(moved.error).toBeNull();
    expect(resized.error).toBeNull();
    expect(resized.layout.pages[0]?.controls[1]).toMatchObject({ x: 3, y: 2, w: 2, h: 5 });
  });

  // @req US-014, FR-039
  it("refuses to move a control off the page or onto another and keeps the layout", () => {
    const off = moveControl(phone(), 0, 1, 0, ROWS);
    const onto = moveControl(phone(), 0, 1, -1, 0);
    const tooWide = resizeControl(phone(), 0, 1, 7, 0);
    const tooSmall = resizeControl(phone(), 0, 0, -1, 0);

    for (const change of [off, onto, tooWide, tooSmall]) {
      expect(change.error).not.toBeNull();
      expect(change.layout).toEqual(phone());
    }
    expect(onto.error).toContain("Warm wash");
  });

  // @req US-014, FR-039
  it("refuses to add a control where it would overlap or leave the page", () => {
    expect(addControl(phone(), 0, "Button", 2, 3).error).toContain("Front");
    expect(addControl(phone(), 0, "ColourPicker", 8, 1).error).not.toBeNull();
  });

  // @req US-014, FR-039
  it("removes a control and frees its cells", () => {
    const { layout, error } = removeControl(phone(), 0, 1);

    expect(error).toBeNull();
    expect(layout.pages[0]?.controls).toEqual([button]);
    expect(emptyCells(layout, 0)).toContainEqual({ x: 2, y: 4 });
  });

  // @req US-014, FR-039
  it("offers every cell that no control covers", () => {
    const cells = emptyCells(phone(), 0);

    expect(cells).toHaveLength(8 * ROWS - 1 - 4);
    expect(cells).not.toContainEqual({ x: 1, y: 1 });
    expect(cells).not.toContainEqual({ x: 2, y: 4 });
    expect(cells).toContainEqual({ x: 2, y: 5 });
  });

  // @req US-014, FR-039
  it("saves an edit for every device using the layout", () => {
    const change = moveControl(phone(), 0, 1, 1, 0);

    expect(editMessage(true, change)).toEqual({ type: "SetLayout", layout: change.layout });
    expect(editMessage(true, moveControl(phone(), 0, 1, -1, 0))).toBeNull();
  });
});

describe("protecting a layout during the event", () => {
  // @req US-014, FR-041
  it("sends no change of position, size or link outside edit mode", () => {
    expect(editMessage(true, moveControl(phone(), 0, 1, 1, 0))).not.toBeNull();
    expect(editMessage(false, moveControl(phone(), 0, 1, 1, 0))).toBeNull();
    expect(editMessage(false, resizeControl(phone(), 0, 1, 1, 0))).toBeNull();
    expect(editMessage(false, linkControl(phone(), 0, 1, null))).toBeNull();
    expect(editMessage(false, removeControl(phone(), 0, 0))).toBeNull();
  });
});

describe("linked controls", () => {
  // @req US-014, FR-040
  it("recalls the linked scene when its button is pressed", () => {
    expect(pressMessage(button, show())).toEqual({ type: "RecallScene", name: "Warm wash" });
  });

  // @req US-014, FR-040
  it("links a control to a scene, an attribute, blackout or freeze", () => {
    const { layout, error } = linkControl(phone(), 0, 1, {
      type: "Attribute",
      attribute: "Intensity",
    });

    expect(error).toBeNull();
    expect(layout.pages[0]?.controls[1]?.targets).toEqual([
      {
        type: "Attribute",
        attribute: "Intensity",
      },
    ]);
    const blackout: Control = { ...button, link: { type: "Blackout" } };
    const freeze: Control = { ...button, link: { type: "Freeze" } };
    expect(pressMessage(blackout, show())).toEqual({ type: "SetBlackout", active: true });
    expect(pressMessage(blackout, show({ blackout: true }))).toEqual({
      type: "SetBlackout",
      active: false,
    });
    expect(pressMessage(freeze, show())).toEqual({ type: "SetFreeze", active: true });
  });

  // @req US-014, FR-040, FR-378
  it("sends nothing for a scene, which has no fader, and sets the linked attribute of the selection with a fader", () => {
    const scene: Control = { ...fader, link: { type: "Scene", name: "Warm wash" } };
    const intensity: Control = { ...fader, link: { type: "Attribute", attribute: "Intensity" } };

    // ADR-0127: scene faders are dropped.
    expect(faderMessage(scene, show(), [], 50)).toBeNull();
    expect(faderMessage(intensity, show(), [1, 2], 30)).toEqual({
      type: "Set",
      fixtures: [1, 2],
      attribute: "Intensity",
      level: 30,
      source: "Front",
    });
    expect(faderMessage(intensity, show(), [], 30)).toBeNull();
  });

  // @req US-014, FR-040
  it("changes nothing and shows the missing target when the linked scene was deleted", () => {
    const deleted = show({ scenes: [] });

    expect(pressMessage(button, deleted)).toBeNull();
    expect(linkMissing(button, deleted)).toBe(true);
    expect(linkMissing(button, show())).toBe(false);
    expect(linkMissing(fader, deleted)).toBe(false);
  });
});

describe("a phone held sideways", () => {
  // @req US-103, NFR-012, FR-552
  it("shows one page at a time, upright and sideways", () => {
    expect(visiblePages(phone(3), 0, 640, 360)).toEqual([0]);
    expect(visiblePages(phone(3), 2, 844, 390)).toEqual([2]);
    expect(visiblePages(phone(3), 1, 360, 640)).toEqual([1]);
    expect(visiblePages(phone(1), 0, 640, 360)).toEqual([0]);
    expect(visiblePages(phone(3), 0, 1280, 800)).toEqual([0]);
  });
});

describe("control pages on the phone", () => {
  const control = (name: string, x: number, y: number, w: number, h: number): Control => ({
    name,
    kind: "Button",
    x,
    y,
    w,
    h,
  });

  // @req US-105, FR-504
  it("places the controls in 4 columns in page order, row by row and left to right", () => {
    const placed = phoneGrid([
      control("C", 7, 1, 1, 2),
      control("D", 1, 3, 1, 2),
      control("A", 1, 1, 1, 2),
      control("B", 3, 1, 1, 2),
    ]);

    expect(placed.map((c) => [c.name, c.x, c.y])).toEqual([
      ["A", 1, 1],
      ["B", 2, 1],
      ["C", 3, 1],
      ["D", 4, 1],
    ]);
  });

  // @req US-105, FR-504
  it("makes every control at least 2 cells high and at most 4 cells wide", () => {
    const placed = phoneGrid([
      { ...control("Small", 1, 1, 1, 1), kind: "Fader" },
      { ...control("Wide", 2, 1, 6, 1), kind: "Fader" },
    ]);

    expect(placed).toEqual([
      expect.objectContaining({ name: "Small", x: 1, y: 1, w: 1, h: 2 }),
      expect.objectContaining({ name: "Wide", x: 1, y: 3, w: 4, h: 2 }),
    ]);
  });

  // @req US-105, FR-504
  it("never lets two controls share a cell", () => {
    const placed = phoneGrid([
      control("Fader", 1, 1, 1, 4),
      control("A", 2, 1, 2, 2),
      control("B", 4, 1, 2, 2),
      control("C", 2, 3, 1, 2),
    ]);
    const cells = placed.flatMap((c) =>
      Array.from(
        { length: c.w * c.h },
        (_, i) => `${c.x + (i % c.w)}:${c.y + Math.floor(i / c.w)}`,
      ),
    );

    expect(new Set(cells).size).toBe(cells.length);
    expect(placed.every((c) => c.x + c.w - 1 <= 4)).toBe(true);
  });

  // @req US-105, FR-505
  it("offers one page tab for every page in page order", () => {
    expect(pageTabs(phone(3))).toEqual([
      { index: 0, name: "Show" },
      { index: 1, name: "Page 2" },
      { index: 2, name: "Page 3" },
    ]);
  });
});

describe("the layout of a device", () => {
  const laptop: Layout = { ...phone(), name: "Laptop" };

  // @req US-015, FR-042
  it("shows the layout chosen on this device until another is chosen there", () => {
    const tablet = memory();
    const mobile = memory();

    chooseLayout(tablet, "Laptop");

    expect(chosenLayout(tablet, [phone(), laptop])?.name).toBe("Laptop");
    expect(chosenLayout(mobile, [phone(), laptop])?.name).toBe("Phone");
    chooseLayout(tablet, "Phone");
    expect(chosenLayout(tablet, [phone(), laptop])?.name).toBe("Phone");
  });

  // @req US-015, FR-042
  it("falls back to the first layout when the chosen one is gone, and to none without layouts", () => {
    const tablet = memory();
    chooseLayout(tablet, "Laptop");

    expect(chosenLayout(tablet, [phone()])?.name).toBe("Phone");
    expect(chosenLayout(tablet, [])).toBeUndefined();
  });
});

describe("flash buttons", () => {
  const strobe: Control = {
    ...button,
    name: "Strobe",
    link: { type: "Flash", target: { type: "Scene", name: "Warm wash" } },
  };
  const front: Control = {
    ...button,
    name: "Front",
    link: { type: "Flash", target: { type: "Fixtures", fixtures: [1, 2] } },
  };

  // @req US-091, FR-206, FR-208
  it("flashes the scene while the button is held and ends the flash on release", () => {
    expect(pressMessage(strobe, show())).toEqual({
      type: "PressFlash",
      target: { type: "Scene", name: "Warm wash" },
    });
    expect(releaseMessage(strobe, show())).toEqual({
      type: "ReleaseFlash",
      target: { type: "Scene", name: "Warm wash" },
    });
    expect(releaseMessage(button, show())).toBeNull();
  });

  // @req US-091, FR-207, FR-208
  it("flashes the fixtures while the button is held and ends the flash on release", () => {
    expect(pressMessage(front, show())).toEqual({
      type: "PressFlash",
      target: { type: "Fixtures", fixtures: [1, 2] },
    });
    expect(releaseMessage(front, show())).toEqual({
      type: "ReleaseFlash",
      target: { type: "Fixtures", fixtures: [1, 2] },
    });
  });

  // @req US-091, FR-206
  it("shows the missing target of a flash button whose scene was deleted", () => {
    expect(linkMissing(strobe, show({ scenes: [] }))).toBe(true);
    expect(pressMessage(strobe, show({ scenes: [] }))).toBeNull();
  });
});

// @req US-903, FR-1622, FR-504
it("offers the extra wide cells on a 12 × 8 page and packs its controls into four phone columns", () => {
  const desk = phone();
  const page = {
    name: "Show",
    columns: 12,
    rows: 8,
    controls: [1, 2, 3, 4, 12].map((x) => ({ ...button, name: String(x), x, y: 8 })),
  };
  desk.pages[0] = page;
  expect(phoneGrid(page.controls).map(({ x, y }) => [x, y])).toEqual([
    [1, 1],
    [2, 1],
    [3, 1],
    [4, 1],
    [1, 2],
  ]);
  expect(emptyCells(desk, 0)).toHaveLength(12 * 8 - 5);
  expect(addControl(desk, 0, "Button", 11, 8).error).toBeNull();
});

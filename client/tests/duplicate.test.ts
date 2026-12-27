import { describe, expect, it } from "vitest";
import type { FixtureState } from "../src/protocol/FixtureState";
import type { State } from "../src/protocol/State";
import { duplicateMessage, duplicateShortcut, placeDuplicates } from "../src/lib/setup";

function fixture(
  id: number,
  name: string,
  universe: number,
  address: number,
  count: number,
  extra: Partial<FixtureState> = {},
): FixtureState {
  return {
    id,
    name,
    type_name: "Par",
    mode: `${count}ch`,
    universe,
    address,
    channels: Array.from({ length: count }, () => "Intensity" as const),
    levels: {},
    invert_pan: false,
    invert_tilt: false,
    swap: false,
    ...extra,
  };
}

function show(fixtures: FixtureState[] = []): State {
  return {
    fixture_types: [],
    fixtures,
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
    located: [],
    layouts: [],
    grand_master: 100,
    master_timeout_s: 30,
    fallback_active: false,
    preparing_nodes: false,
  };
}

describe("duplicating fixtures", () => {
  // @req FR-712, FR-306, FR-308, FR-311
  it("places a copy in the first free range after its original, named as an added fixture", () => {
    const patch = show([
      fixture(1, "Par 1", 1, 1, 16),
      fixture(2, "Par 2", 1, 17, 8),
      fixture(3, "Par 3", 1, 30, 10),
    ]);

    const copies = placeDuplicates(patch, [1]);

    // 25 to 29 is too small for 16 channels, so after Par 3 (ends at 39).
    expect(copies.error).toBeNull();
    expect(copies.fixtures.map((f) => [f.of, f.universe, f.address, f.name])).toEqual([
      [1, 1, 40, "Par 4"],
    ]);
    expect(copies.fixtures[0]?.mode).toBe("16ch");
  });

  // @req FR-712, FR-306, FR-308
  it("duplicates several fixtures in patch order, each after its original, without overlapping", () => {
    const patch = show([
      fixture(1, "Par 1", 1, 1, 4),
      fixture(2, "Par 2", 1, 5, 4),
      fixture(3, "Wash 1", 1, 100, 4, { type_name: "Wash" }),
    ]);

    const copies = placeDuplicates(patch, [3, 2, 1]);

    expect(copies.fixtures.map((f) => [f.of, f.universe, f.address, f.name])).toEqual([
      [1, 1, 9, "Par 3"],
      [2, 1, 13, "Par 4"],
      [3, 1, 104, "Wash 2"],
    ]);
  });

  // @req FR-712, FR-306
  it("goes on in the next universe when nothing is free after the original", () => {
    const patch = show([fixture(1, "Par 1", 1, 1, 500), fixture(2, "Par 2", 2, 1, 4)]);

    const copies = placeDuplicates(patch, [2, 1]);

    expect(copies.fixtures.map((f) => [f.of, f.universe, f.address])).toEqual([
      [1, 2, 5],
      [2, 2, 505],
    ]);
  });

  // @req FR-712, FR-309
  it("places none and names the fixture whose copy finds no free range", () => {
    const patch = show([fixture(1, "Par 1", 1, 1, 4), fixture(2, "Big", 1, 5, 500)]);

    const copies = placeDuplicates(patch, [1, 2], 1);

    expect(copies.fixtures).toEqual([]);
    expect(copies.error).toContain("Big");
  });

  // @req FR-712
  it("sends all copies in one message with their originals", () => {
    const copies = placeDuplicates(show([fixture(7, "Par 1", 1, 1, 4)]), [7]);

    expect(duplicateMessage(copies)).toEqual({
      type: "DuplicateFixtures",
      fixtures: [{ of: 7, name: "Par 2", universe: 1, address: 5 }],
    });
  });
});

describe("the duplicate shortcut", () => {
  const key = (extra: Partial<KeyboardEvent> & { target?: EventTarget | null }) => ({
    key: "d",
    ctrlKey: false,
    metaKey: false,
    shiftKey: false,
    altKey: false,
    target: document.body,
    ...extra,
  });

  // @req FR-713
  it("is Ctrl+D, or Cmd+D on macOS, with fixtures selected", () => {
    expect(duplicateShortcut(key({ ctrlKey: true }), 2, false)).toBe(true);
    expect(duplicateShortcut(key({ key: "D", ctrlKey: true }), 1, false)).toBe(true);
    expect(duplicateShortcut(key({ metaKey: true }), 1, true)).toBe(true);
    expect(duplicateShortcut(key({ ctrlKey: true }), 1, true)).toBe(false);
    expect(duplicateShortcut(key({ metaKey: true }), 1, false)).toBe(false);
    expect(duplicateShortcut(key({}), 1, false)).toBe(false);
    expect(duplicateShortcut(key({ ctrlKey: true, shiftKey: true }), 1, false)).toBe(false);
    expect(duplicateShortcut(key({ key: "e", ctrlKey: true }), 1, false)).toBe(false);
  });

  // @req FR-713
  it("does nothing without a selection", () => {
    expect(duplicateShortcut(key({ ctrlKey: true }), 0, false)).toBe(false);
  });

  // @req FR-713
  it("leaves text fields alone but works while a row checkbox has the focus", () => {
    const text = document.createElement("input");
    const area = document.createElement("textarea");
    const box = document.createElement("input");
    box.type = "checkbox";
    const editable = document.createElement("div");
    editable.setAttribute("contenteditable", "true");

    expect(duplicateShortcut(key({ ctrlKey: true, target: text }), 1, false)).toBe(false);
    expect(duplicateShortcut(key({ ctrlKey: true, target: area }), 1, false)).toBe(false);
    expect(duplicateShortcut(key({ ctrlKey: true, target: editable }), 1, false)).toBe(false);
    expect(duplicateShortcut(key({ ctrlKey: true, target: box }), 1, false)).toBe(true);
  });
});

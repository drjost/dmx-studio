import { describe, expect, it } from "vitest";
import { controlCards } from "../src/lib/bycontrol";
import { matrixRows } from "../src/lib/linking";
import { deleteControl, duplicateControl } from "../src/lib/pages";
import { linkedCopy, pageNames, placementCount, shareEdit } from "../src/lib/placements";
import type { Control } from "../src/protocol/Control";
import type { Layout } from "../src/protocol/Layout";
import { show } from "./fixtures/show";

const fader = (patch: Partial<Control> = {}): Control => ({
  name: "Fader 1",
  kind: "Fader",
  x: 1,
  y: 1,
  w: 1,
  h: 3,
  targets: [{ type: "Group", name: "Front" }],
  ...patch,
});

const layout = (name: string, ...pages: Control[][]): Layout => ({
  name,
  columns: 8,
  rows: 6,
  pages: pages.map((controls, i) => ({ name: `${name} ${i + 1}`, controls })),
});

/** Control `c` of page `p` of the layout `name`. */
function at(layouts: Layout[], name: string, p = 0, c = 0): Control {
  const found = layouts.find((l) => l.name === name)?.pages[p]?.controls[c];
  if (!found) throw new Error(`no control ${c} on page ${p} of ${name}`);
  return found;
}

function merged(layouts: Layout[], changed: Layout[]): Layout[] {
  return layouts.map((l) => changed.find((c) => c.name === l.name) ?? l);
}

describe("linked copies", () => {
  // @req US-412, FR-717
  it("places the same control on the first free place of a page of any layout", () => {
    const layouts = [layout("Desk", [fader()]), layout("Phone", [fader({ name: "Other" })])];
    const result = linkedCopy(layouts, "Desk", 0, 0, "Phone", 0);
    expect(result.error).toBeNull();
    const all = merged(layouts, result.layouts);
    const copy = at(all, "Phone", 0, 1);
    expect(copy).toMatchObject({ name: "Fader 1", x: 2, y: 1, w: 1, h: 3, linked: true });
    expect(at(all, "Desk")).toMatchObject({ linked: true, x: 1 });
    expect(placementCount(all, copy)).toBe(2);
    expect(pageNames(all, "Fader 1")).toEqual(["Desk 1", "Phone 1"]);
  });

  // @req US-412, FR-717
  it("renames the control when an unrelated one has its name, and refuses a full page", () => {
    const layouts = [layout("Desk", [fader()], []), layout("Phone", [fader()])];
    const result = linkedCopy(layouts, "Desk", 0, 0, "Desk", 1);
    const all = merged(layouts, result.layouts);
    const [a, b] = [0, 1].map((p) => at(all, "Desk", p, 0));
    expect(a?.name).toBe(b?.name);
    expect(a?.name).not.toBe("Fader 1");
    const full = layout("Full", [fader({ name: "Big", w: 8, h: 6 })]);
    const refused = linkedCopy([...layouts, full], "Desk", 0, 0, "Full", 0);
    expect(refused.error).toContain("no free place");
    expect(refused.layouts).toEqual([]);
  });

  // @req US-412, FR-718
  it("applies a change at one placement to all, but not its position", () => {
    const layouts = [
      layout("Desk", [fader({ linked: true })]),
      layout("Phone", [fader({ linked: true, x: 5 })]),
    ];
    const after = layout("Desk", [fader({ linked: true, x: 3, label: "Wash", colour: "Pink" })]);
    const all = merged(layouts, shareEdit(layouts, after));
    expect(at(all, "Phone")).toMatchObject({
      x: 5,
      label: "Wash",
      colour: "Pink",
    });
    expect(at(all, "Desk", 0, 0).x).toBe(3);
    const moved = layout("Desk", [fader({ linked: true, x: 2 })]);
    expect(shareEdit(layouts, moved)).toEqual([moved]);
  });

  // @req US-412, FR-719
  it("deletes only the placement, and a duplicate is not linked", () => {
    const desk = layout("Desk", [fader({ linked: true })], [fader({ linked: true })]);
    const after = deleteControl(desk, 0, 0).layout;
    expect(shareEdit([desk], after)).toEqual([after]);
    expect(after.pages[1]?.controls).toHaveLength(1);
    const copy = at([duplicateControl(desk, 0, 0).layout], "Desk", 0, 1);
    expect(copy.linked).toBeUndefined();
    expect(copy.name).not.toBe("Fader 1");
  });

  // @req US-412, FR-718
  it("gives a new control a name that no linked control of another layout has", () => {
    const layouts = [layout("Desk", [fader({ linked: true })]), layout("Phone", [])];
    const after = layout("Phone", [fader()]);
    const [changed] = shareEdit(layouts, after);
    expect(at(changed ? [changed] : [], "Phone").name).not.toBe("Fader 1");
  });

  // @req US-412, FR-720
  it("is one source in Signal flow and one row in the matrix, naming its pages", () => {
    const desk = layout("Desk", [fader({ linked: true })], [fader({ linked: true })]);
    const state = show({ layouts: [desk] });
    const sent = { kind: "Control", name: "Fader 1", group: null, channel: null } as const;
    const channel = {
      attribute: "Intensity",
      rule: "OneSource",
      sources: [{ ...sent, sent: 50, level: 50, counts: true, state: "Counts" }],
      processing: null,
      masters: [],
      level: 50,
      universe: 1,
      addresses: [1],
      dmx: [128],
    } as const;
    const cards = controlCards(state, [
      {
        fixture: 1,
        name: "Par 1",
        channels: [
          { ...channel, sources: [...channel.sources], addresses: [1], dmx: [128], masters: [] },
        ],
      },
    ]);
    expect(cards.map((c) => [c.name, c.where])).toEqual([["Fader 1", "fader · Desk 1, Desk 2"]]);
    const matrix = matrixRows(desk, state, "all");
    expect(matrix.rows).toHaveLength(1);
    expect(matrix.rows[0]?.page).toBe("Desk 1, Desk 2");
    expect(matrixRows(desk, state, 1).rows[0]?.page).toBe("Desk 1, Desk 2");
  });
});

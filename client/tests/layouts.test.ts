import { describe, expect, it } from "vitest";
import { columnChoices, gridColumns, setColumns, type Layout } from "../src/lib/layouts";

function laptop(columns: number, faderColumn = 2): Layout {
  return {
    name: "Laptop",
    columns,
    pages: [
      {
        name: "Show",
        controls: [
          { name: "Warm wash", x: 1, y: 1, w: 1, h: 1 },
          { name: "Front", x: faderColumn, y: 2, w: 1, h: 4 },
        ],
      },
      { name: "Colours", controls: [{ name: "Palette", x: 1, y: 1, w: 4, h: 1 }] },
    ],
  };
}

describe("column count of a layout", () => {
  // @req US-052, FR-131
  it("puts every page on a grid with the chosen number of columns and keeps the cells", () => {
    const { layout, notFitting } = setColumns(laptop(4), 12);

    expect(notFitting).toEqual([]);
    expect(layout.columns).toBe(12);
    expect(gridColumns(layout)).toBe("repeat(12, minmax(0, 1fr))");
    expect(layout.pages).toEqual(laptop(4).pages);
  });

  // @req US-052, FR-131
  it("changes only the layout it is set for", () => {
    const phone: Layout = { ...laptop(4), name: "Phone" };
    const before = structuredClone(phone);

    setColumns(laptop(4), 8);

    expect(phone).toEqual(before);
    expect(gridColumns(phone)).toBe("repeat(4, minmax(0, 1fr))");
  });

  // @req US-052, FR-131
  it("offers only 4, 8 and 12 columns", () => {
    expect(columnChoices()).toEqual([4, 8, 12]);
  });

  // @req US-052, FR-140
  it("keeps the columns and names the controls that would not fit", () => {
    const { layout, notFitting } = setColumns(laptop(12, 10), 8);

    expect(layout.columns).toBe(12);
    expect(notFitting).toEqual(["Front"]);
  });
});

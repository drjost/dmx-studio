import { describe, expect, it } from "vitest";
import { paletteButtons, paletteMessage } from "../src/lib/palettes";
import type { Control } from "../src/protocol/Control";
import type { Palette } from "../src/protocol/Palette";

const blue = { name: "Blue", colour: { red: 0, green: 0, blue: 100 } };
const gold = { name: "Gold", colour: { red: 100, green: 84, blue: 0 } };

/** A palette control for "Brand", linked to `group` if one is given. */
function brandControl(group?: string): Control {
  return {
    name: "Brand colours",
    kind: "Button",
    x: 1,
    y: 1,
    w: 2,
    h: 1,
    link:
      group === undefined
        ? { type: "Palette", palette: "Brand" }
        : { type: "Palette", palette: "Brand", group },
  };
}

describe("palettes", () => {
  // @req US-026, FR-057, FR-059
  it("shows one button per colour with its name and colour, in the order of the palette", () => {
    const brand: Palette = { name: "Brand", colours: [blue, gold] };

    expect(paletteButtons(brand)).toEqual([
      { name: "Blue", css: "#0000ff" },
      { name: "Gold", css: "#ffd600" },
    ]);
  });

  // @req US-026, FR-063
  it("shows a colour moved to the front as the first button", () => {
    const brand: Palette = { name: "Brand", colours: [gold, blue] };

    expect(paletteButtons(brand).map((b) => b.name)).toEqual(["Gold", "Blue"]);
  });

  // @req US-026, FR-059
  it("sends a colour touched on a control linked to a group for the group, not for its fixtures", () => {
    expect(paletteMessage(brandControl("Front"), "Blue", [7])).toEqual({
      type: "ApplyPaletteColourToGroup",
      group: "Front",
      palette: "Brand",
      colour: "Blue",
    });
  });

  // @req FR-058
  it("sends a colour touched on a control without a group for the selection, and nothing without one", () => {
    expect(paletteMessage(brandControl(), "Gold", [1, 4])).toEqual({
      type: "ApplyPaletteColour",
      fixtures: [1, 4],
      palette: "Brand",
      colour: "Gold",
    });
    expect(paletteMessage(brandControl(), "Gold", [])).toBeNull();
  });
});

import { describe, expect, it } from "vitest";
import { paletteButtons } from "../src/lib/palettes";
import type { Palette } from "../src/protocol/Palette";

const blue = { name: "Blue", colour: { red: 0, green: 0, blue: 100 } };
const gold = { name: "Gold", colour: { red: 100, green: 84, blue: 0 } };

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
});

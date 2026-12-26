import { describe, expect, it } from "vitest";
import {
  addedName,
  applyMessage,
  applyTargets,
  changeLabel,
  changeOf,
  checkName,
  dropIndex,
  footerText,
  gapText,
  hsvToRgb,
  missingOf,
  nameRemoval,
  nextColourName,
  paletteButtonLabel,
  paletteDeletion,
  paletteModes,
  rgbToHsv,
  stripOf,
  swatchesOf,
  switchMessage,
} from "../src/lib/palettes";
import { LIVE_PANELS } from "../src/lib/session";
import type { State } from "../src/protocol/State";

const red = { red: 100, green: 0, blue: 0 };
const blue = { red: 0, green: 0, blue: 100 };

const warm = {
  name: "Warm show",
  colours: [
    { name: "Primary 1", colour: red },
    { name: "Accent", colour: blue },
  ],
};
const festival = { name: "Festival", colours: [{ name: "Primary 1", colour: blue }] };

/** Two palettes; "Festival" lacks "Accent", which keeps the colour it showed. */
function show(extra: Partial<State> = {}): State {
  return {
    palettes: [warm, festival],
    colour_names: ["Primary 1", "Accent"],
    master_palette: "Warm show",
    palette_change: { fade: true, fade_ms: 2000 },
    shown_colours: [
      { name: "Primary 1", colour: red },
      { name: "Accent", colour: blue },
    ],
    missing_colours: { Festival: ["Accent"] },
    groups: [
      { name: "Wash", fixtures: [1, 2, 3] },
      { name: "Movers", fixtures: [4] },
    ],
    scenes: [],
    layouts: [],
    ...extra,
  } as unknown as State;
}

describe("Palettes panel on Live", () => {
  // @req US-620, FR-937
  it("names the master palette on its button and leaves the position pad to a panel of its own", () => {
    expect(paletteButtonLabel(show())).toBe("Palettes · Warm show");
    expect(paletteButtonLabel(show({ palettes: [], master_palette: undefined }))).toBe("Palettes");
    expect(LIVE_PANELS).toEqual(["Scenes", "Palettes", "Position"]);
  });

  // @req US-620, US-623, FR-938, FR-935
  it("lists for each palette the strip in name order and the colour names it lacks", () => {
    expect(stripOf(show(), warm)).toEqual(["#ff0000", "#0000ff"]);
    expect(stripOf(show(), festival)).toEqual(["#0000ff", null]);
    expect(missingOf(show(), "Festival")).toEqual(["Accent"]);
    expect(gapText(missingOf(show(), "Festival"))).toBe(
      "No Accent: it keeps its colour from the palette before.",
    );
    expect(gapText(missingOf(show(), "Warm show"))).toBeNull();
    expect(switchMessage("Festival")).toEqual({
      type: "SwitchMasterPalette",
      palette: "Festival",
    });
  });

  // @req US-620, FR-935
  it("marks a missing colour name in the swatches of both modes", () => {
    expect(swatchesOf(show(), festival)).toEqual([
      { name: "Primary 1", label: "Primary 1", css: "#0000ff" },
      { name: "Accent", label: "Accent · missing", css: null },
    ]);
  });

  // @req US-620, FR-934
  it("offers Cut or Fade and keeps the fade time from 0.1 to 30 seconds", () => {
    expect(changeLabel({ fade: false, fade_ms: 2000 })).toBe("Cut");
    expect(changeLabel({ fade: true, fade_ms: 2000 })).toBe("Fade 2 s");
    expect(changeOf(true, 1.5)).toEqual({ fade: true, fade_ms: 1500 });
    expect(changeOf(true, 0)).toEqual({ fade: true, fade_ms: 100 });
    expect(changeOf(true, 99)).toEqual({ fade: true, fade_ms: 30000 });
    expect(footerText("Apply", { fade: true, fade_ms: 2000 })).toContain("fading over 2 s");
    expect(footerText("Apply", { fade: false, fade_ms: 2000 })).toContain("at once");
    expect(footerText("Edit", { fade: false, fade_ms: 2000 })).toContain("drag ⋮⋮ to reorder");
  });

  // @req US-621, US-623, FR-939
  it("offers the selection and every group with its number of fixtures as targets", () => {
    expect(applyTargets(show(), [7, 8]).map((t) => t.label)).toEqual([
      "Selection · 2",
      "Wash (3)",
      "Movers (1)",
    ]);
    expect(applyMessage(null, [7, 8], "Accent")).toEqual({
      type: "ApplyColourName",
      fixtures: [7, 8],
      colour: "Accent",
    });
    expect(applyMessage("Wash", [], "Accent")).toEqual({
      type: "ApplyColourNameToGroup",
      group: "Wash",
      colour: "Accent",
    });
    expect(applyMessage(null, [], "Accent")).toBeNull();
  });

  // @req US-623, FR-949
  it("offers on a phone only Apply", () => {
    expect(paletteModes(false)).toEqual(["Apply", "Edit"]);
    expect(paletteModes(true)).toEqual(["Apply"]);
    expect(footerText("Apply", { fade: true, fade_ms: 2000 }, true)).toContain(
      "Palettes are edited on a tablet or computer.",
    );
  });

  // @req US-622, FR-940
  it("takes a typed name, or keeps the old one and states why", () => {
    const names = ["Warm show", "Cold show"];
    expect(checkName("palette", " Gala ", "Warm show", names)).toEqual({ name: "Gala" });
    expect(checkName("palette", "Warm show", "Warm show", names)).toEqual({});
    expect(checkName("palette", "Cold show", "Warm show", names)).toEqual({
      error: "a palette named 'Cold show' already exists",
    });
    expect(checkName("colour", "  ", "Accent", ["Accent"])).toEqual({
      error: "a colour needs a name",
    });
  });

  // @req US-622, FR-943
  it("moves a dragged colour to the tile it is dropped on", () => {
    const boxes = [0, 1, 2, 3].map((i) => ({
      left: (i % 3) * 100,
      top: Math.floor(i / 3) * 80,
      width: 90,
      height: 70,
    }));
    expect(dropIndex(boxes, 210, 10)).toBe(2);
    expect(dropIndex(boxes, 10, 90)).toBe(3);
    expect(dropIndex(boxes, 900, 900)).toBeNull();
  });

  // @req US-622, FR-944, FR-946
  it("finds the colour or palette the server added, and predicts a new colour name", () => {
    expect(addedName(["A", "B"], ["A", "B", "Colour 3"])).toBe("Colour 3");
    expect(addedName(["A"], ["A"])).toBeUndefined();
    expect(nextColourName(["A", "B"])).toBe("Colour 3");
    expect(nextColourName(["A", "Colour 3"])).toBe("Colour 4");
  });

  // @req US-622, FR-942
  it("turns hue, saturation and brightness into red, green and blue and back", () => {
    expect(hsvToRgb({ h: 0, s: 1, v: 1 })).toEqual(red);
    expect(hsvToRgb({ h: 240, s: 1, v: 1 })).toEqual(blue);
    expect(hsvToRgb({ h: 120, s: 0, v: 0.5 })).toEqual({ red: 50, green: 50, blue: 50 });
    expect(rgbToHsv(blue)).toEqual({ h: 240, s: 1, v: 1 });
  });

  // @req US-622, FR-948
  it("names the uses of a palette and deletes it in use only after a confirmation", () => {
    const used = show({
      layouts: [
        {
          name: "Desk",
          pages: [
            {
              name: "Main",
              controls: [
                {
                  name: "Cold",
                  targets: [
                    {
                      type: "MasterPalette",
                      palette: "Festival",
                      change: { fade: false, fade_ms: 2000 },
                    },
                  ],
                },
              ],
            },
          ],
        },
      ],
      scenes: [
        {
          name: "Night",
          clips: {
            Wash: { type: "Palette", palette: "Festival", change: { fade: false, fade_ms: 2000 } },
          },
        },
      ],
    } as unknown as Partial<State>);

    const festivalGone = paletteDeletion(used, "Festival");
    expect(festivalGone.question).toBe(
      "Palette 'Festival' is used by the control 'Cold', the Session cell of 'Night' in 'Wash'.",
    );
    expect(festivalGone.message).toEqual({
      type: "DeletePalette",
      name: "Festival",
      confirmed: true,
    });
    expect(paletteDeletion(show(), "Warm show").question).toContain("its master palette");
    expect(paletteDeletion(show(), "Festival")).toEqual({
      question: null,
      message: { type: "DeletePalette", name: "Festival", confirmed: false },
    });
  });

  // @req US-622, FR-953
  it("names the scenes and effects that use a colour name before it is removed everywhere", () => {
    const used = show({
      scenes: [{ name: "Walk-in", colours: [{ fixture: 1, colour: "Accent" }] }],
      effects: {
        definitions: [{ name: "Chase", steps: [{ colours: [{ Name: "Accent" }] }] }],
      },
    } as unknown as Partial<State>);

    expect(nameRemoval(used, "Accent")).toEqual({
      question: "Colour name 'Accent' is used by the scene 'Walk-in', the effect 'Chase'.",
      message: { type: "RemoveColourName", name: "Accent", confirmed: true },
    });
    expect(nameRemoval(show(), "Accent")).toEqual({
      question: null,
      message: { type: "RemoveColourName", name: "Accent", confirmed: false },
    });
  });
});

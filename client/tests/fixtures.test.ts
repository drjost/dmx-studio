import { describe, expect, it } from "vitest";
import type { FixtureType } from "../src/protocol/FixtureType";
import type { Mode } from "../src/protocol/Mode";
import {
  addChannel,
  canDelete,
  modeChoices,
  moveChannel,
  noMatchText,
  rangeLevel,
  rangesOf,
  removeChannel,
  setDefault,
  setFine,
  sourceText,
  typeLabel,
} from "../src/lib/fixtures";

function spot(version: string | null, modes: Mode[] = []): FixtureType {
  return {
    manufacturer: "Lumo",
    name: "Spot 60",
    version,
    modes,
    source: { kind: "Created" },
    changed: false,
  };
}

/** A mode whose channels have the default details. */
function mode(name: string, channels: Mode["channels"]): Mode {
  return {
    name,
    channels,
    details: channels.map(() => ({ default: 0, fine_of: null, ranges: [] })),
  };
}

describe("listing fixture types", () => {
  // @req US-080, FR-173
  it("shows the version of each type that shares manufacturer and name with another", () => {
    const v1 = spot("v1");
    const v2 = spot("v2");

    const labels = [typeLabel(v1, [v1, v2]), typeLabel(v2, [v1, v2])];

    expect(labels[0]).toContain("Spot 60");
    expect(labels[0]).toContain("v1");
    expect(labels[1]).toContain("v2");
    expect(labels[0]).not.toBe(labels[1]);
  });

  // @req US-084, FR-184
  it("marks an own version with (own) beside its unchanged original", () => {
    const original = spot("v1");
    const own = { ...original, changed: true };

    const labels = [typeLabel(original, [original, own]), typeLabel(own, [original, own])];

    expect(labels[1]).toContain("Spot 60");
    expect(labels[1]).toContain("(own)");
    expect(labels[0]).not.toContain("(own)");
  });

  // @req US-080, FR-171
  it("says that no fixture type matches when the search finds nothing", () => {
    expect(noMatchText([])).toMatch(/no fixture type matches/i);
    expect(noMatchText([spot(null)])).toBeNull();
  });
});

describe("choosing a mode", () => {
  // @req US-081, FR-174
  it("shows each mode with its number of channels and the function of each channel", () => {
    const fine = mode("14ch", [
      "Intensity",
      "Intensity",
      "Red",
      "Green",
      "Blue",
      "White",
      "Zoom",
      "Focus",
      "Iris",
      "Gobo",
      "Red",
      "Green",
      "Blue",
      "White",
    ]);
    fine.details[1] = { default: 0, fine_of: 0, ranges: [] };
    const lumo = spot(null, [
      mode("8ch", ["Intensity", "Red", "Green", "Blue", "White", "Zoom", "Focus", "Gobo"]),
      fine,
    ]);

    const choices = modeChoices(lumo);

    expect(choices.map((c) => [c.name, c.channels])).toEqual([
      ["8ch", 8],
      ["14ch", 14],
    ]);
    expect(choices[0]?.functions).toEqual([
      "Intensity",
      "Red",
      "Green",
      "Blue",
      "White",
      "Zoom",
      "Focus",
      "Gobo",
    ]);
    expect(choices[1]?.functions.slice(0, 3)).toEqual(["Intensity", "Intensity fine", "Red"]);
  });
});

describe("the source of a fixture type", () => {
  // @req US-081, FR-175
  it("shows a built-in type with its source and that source's licence", () => {
    const builtin = {
      ...spot(null),
      source: { kind: "Builtin" as const, library: "Open Fixture Library", licence: "MIT" },
    };

    const text = sourceText(builtin);

    expect(text).toMatch(/built-in/i);
    expect(text).toContain("Open Fixture Library");
    expect(text).toContain("MIT");
  });

  // @req US-081, FR-175
  it("shows an imported type with its file name and a created one as created in dmx-studio", () => {
    const imported = {
      ...spot(null),
      source: { kind: "Imported" as const, file: "lumo-spot-60.qxf" },
    };

    expect(sourceText(imported)).toMatch(/imported/i);
    expect(sourceText(imported)).toContain("lumo-spot-60.qxf");
    expect(sourceText(spot(null))).toMatch(/created in dmx-studio/i);
  });

  // @req US-081, FR-175
  it("marks a type that was changed in dmx-studio", () => {
    expect(sourceText({ ...spot(null), changed: true })).toMatch(/changed/i);
    expect(sourceText(spot(null))).not.toMatch(/changed/i);
  });
});

describe("editing the channels of a mode", () => {
  // @req US-083, FR-178
  it("adds a channel at the end with the default value 0", () => {
    const edited = addChannel(mode("3ch", ["Red", "Green", "Blue"]), "White");

    expect(edited.channels).toEqual(["Red", "Green", "Blue", "White"]);
    expect(edited.details[3]).toEqual({ default: 0, fine_of: null, ranges: [] });
  });

  // @req US-083, FR-178
  it("removes a channel and keeps fine channels with their coarse channel", () => {
    const pan = mode("4ch", ["Red", "Intensity", "Intensity", "Blue"]);
    pan.details[2] = { default: 0, fine_of: 1, ranges: [] };

    const edited = removeChannel(pan, 0);

    expect(edited.channels).toEqual(["Intensity", "Intensity", "Blue"]);
    expect(edited.details[1]?.fine_of).toBe(0);
  });

  // @req US-083, FR-178
  it("moves a channel with its details and keeps fine channels with their coarse channel", () => {
    const dimmer = mode("4ch", ["Intensity", "Intensity", "Red", "Green"]);
    dimmer.details[0] = { default: 255, fine_of: null, ranges: [] };
    dimmer.details[1] = { default: 0, fine_of: 0, ranges: [] };

    const edited = moveChannel(dimmer, 0, 3);

    expect(edited.channels).toEqual(["Intensity", "Red", "Green", "Intensity"]);
    expect(edited.details[3]?.default).toBe(255);
    expect(edited.details[0]?.fine_of).toBe(3);
  });

  // @req US-083, FR-178
  it("sets the default value and the fine channel of a 16-bit function", () => {
    const pan = mode("2ch", ["Intensity", "Red"]);

    const edited = setDefault(setFine(pan, 1, 0), 0, 128);

    expect(edited.channels).toEqual(["Intensity", "Intensity"]);
    expect(edited.details[1]?.fine_of).toBe(0);
    expect(edited.details[0]?.default).toBe(128);
  });
});

describe("named value ranges", () => {
  const gobo = mode("Gobo", ["Intensity", "Gobo"]);
  gobo.details[1] = {
    default: 0,
    fine_of: null,
    ranges: [
      { name: "open", low: 0, high: 9 },
      { name: "spin", low: 128, high: 190 },
    ],
  };
  const spotWithGobo = spot(null, [gobo]);

  // @req US-083, FR-179
  it("offers the names of the ranges when the channel is set", () => {
    expect(rangesOf(spotWithGobo, "Gobo", "Gobo").map((r) => r.name)).toEqual(["open", "spin"]);
    expect(rangesOf(spotWithGobo, "Gobo", "Intensity")).toEqual([]);
  });

  // @req US-083, FR-179
  it("sends a value inside the chosen range", () => {
    for (const range of gobo.details[1]?.ranges ?? []) {
      const value = Math.round((rangeLevel(range) / 100) * 255);
      expect(value).toBeGreaterThanOrEqual(range.low);
      expect(value).toBeLessThanOrEqual(range.high);
    }
  });
});

describe("deleting a fixture type", () => {
  // @req US-085, FR-183
  it("is offered for created and changed types but not for built-in ones", () => {
    const builtin = {
      ...spot(null),
      source: { kind: "Builtin" as const, library: "QLC+", licence: "Apache-2.0" },
    };

    expect(canDelete(spot(null), [])).toBe(true);
    expect(canDelete({ ...builtin, changed: true }, [])).toBe(true);
    expect(canDelete(builtin, [])).toBe(false);
  });

  // @req US-085, FR-183
  it("is not offered for an own type that a fixture of the open project uses", () => {
    const own = { ...spot("v1"), changed: true };
    const original = spot("v1");

    expect(canDelete(own, [{ ...own }])).toBe(false);
    expect(canDelete(own, [original])).toBe(true);
    expect(canDelete(own, [{ ...own, version: "v2" }])).toBe(true);
  });
});

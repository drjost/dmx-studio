// The attributes for the common functions of imported fixtures in the
// client: how they are shown and offered (US-370, US-371), and colour
// controls that mix amber, lime, UV and cyan, magenta, yellow (US-372).
import { describe, expect, it } from "vitest";
import { channelLook } from "../src/lib/channelsboard";
import { channelKind } from "../src/lib/channelsview";
import {
  attributeChoices,
  colourExtras,
  hueToRgb,
  mixerMessages,
  pickerMessages,
  rowPressMessages,
} from "../src/lib/controls";
import type { Control } from "../src/protocol/Control";
import type { Link } from "../src/protocol/Link";
import { fixture, show } from "./fixtures/show";

function control(kind: Control["kind"], targets: Link[], extra: Partial<Control> = {}): Control {
  return { name: "C", kind, x: 1, y: 1, w: 1, h: 1, targets, ...extra };
}

/** Show with a CMY spot (5), an RGB wash with amber, lime and UV (6) and a beam (7). */
function rig() {
  const base = show();
  return show({
    fixtures: [
      ...base.fixtures,
      fixture(5, "CMY 1", ["Intensity", "Cyan", "Magenta", "Yellow", "Shutter"], 20),
      fixture(6, "Wash 1", ["Intensity", "Red", "Green", "Blue", "Amber", "Lime", "UV"], 30),
      fixture(
        7,
        "Beam 1",
        ["Intensity", "Pan", "Tilt", "Gobo", "GoboRotation", "Prism", "PrismRotation", "Frost"],
        40,
      ),
    ],
  });
}

const cmy = control("ColourPicker", [{ type: "Fixture", fixture: 5 }]);
const wash = control("ColourPicker", [{ type: "Fixture", fixture: 6 }]);

describe("the new attributes in the views", () => {
  // @req US-370, US-371, FR-701, FR-702, FR-703, FR-704, FR-705, FR-706, FR-707, FR-708, FR-709
  it("names each new attribute in the Channels view and on the channel board", () => {
    const words: [string, string][] = [
      ["Shutter", "Shutter"],
      ["Amber", "Amber"],
      ["Lime", "Lime"],
      ["UV", "UV"],
      ["Cyan", "Cyan"],
      ["Magenta", "Magenta"],
      ["Yellow", "Yellow"],
      ["ColorTemperature", "Colour temperature"],
      ["Frost", "Frost"],
      ["GoboRotation", "Gobo rotation"],
      ["PrismRotation", "Prism rotation"],
    ];
    for (const [attribute, word] of words) {
      expect(channelKind(attribute).name).toBe(word);
      expect(channelLook(attribute, null).label).toBe(word);
    }
    expect(channelKind("Amber").light).not.toBeNull();
    expect(channelLook("Lime", null).light).toBe(true);
    expect(channelLook("Shutter", null).light).toBe(false);
  });

  // @req US-370, FR-701, FR-707, FR-708, FR-709
  it("offers the new attributes to faders and gobo and prism rotation to knobs", () => {
    const fader = control("Fader", [
      { type: "Fixture", fixture: 5 },
      { type: "Fixture", fixture: 7 },
    ]);
    const offered = attributeChoices(fader, rig(), []).map((c) => c.attribute);
    expect(offered).toEqual(
      expect.arrayContaining(["Shutter", "Cyan", "GoboRotation", "PrismRotation", "Frost"]),
    );
    const knob = control("Knob", [{ type: "Fixture", fixture: 7 }]);
    expect(attributeChoices(knob, rig(), []).map((c) => c.attribute)).toEqual([
      "GoboRotation",
      "PrismRotation",
    ]);
  });
});

describe("colour controls mix amber, lime, UV and CMY", () => {
  // @req US-372, FR-710
  it("derives cyan, magenta and yellow subtractively and amber, lime and UV from the hue", () => {
    expect(colourExtras({ red: 100, green: 0, blue: 0 })).toEqual({
      Amber: 0,
      Lime: 0,
      UV: 0,
      Cyan: 0,
      Magenta: 100,
      Yellow: 100,
    });
    expect(colourExtras(hueToRgb(45, 100)).Amber).toBe(100);
    expect(colourExtras(hueToRgb(75, 100)).Lime).toBe(100);
    expect(colourExtras(hueToRgb(270, 100)).UV).toBe(100);
    expect(colourExtras(hueToRgb(240, 100))).toMatchObject({ Amber: 0, Lime: 0, UV: 0 });
    expect(colourExtras({ red: 100, green: 100, blue: 100 })).toMatchObject({
      Amber: 0,
      Cyan: 0,
      Magenta: 0,
      Yellow: 0,
    });
  });

  // @req US-372, FR-710, FR-404
  it("sets cyan, magenta and yellow of a CMY fixture from the picked colour", () => {
    const messages = pickerMessages(cmy, rig(), [], 0, 100);
    expect(messages).toContainEqual({ type: "Set", fixtures: [5], attribute: "Cyan", level: 0 });
    expect(messages).toContainEqual({
      type: "Set",
      fixtures: [5],
      attribute: "Magenta",
      level: 100,
    });
    expect(messages).toContainEqual({
      type: "Set",
      fixtures: [5],
      attribute: "Yellow",
      level: 100,
    });
    expect(messages.some((m) => m.type === "Set" && m.attribute === "Amber")).toBe(false);
  });

  // @req US-372, FR-710, FR-404
  it("sets amber at the hue of amber, UV at violet and neither at blue or green", () => {
    const amber = pickerMessages(wash, rig(), [], 45, 100);
    expect(amber).toContainEqual({ type: "Set", fixtures: [6], attribute: "Amber", level: 100 });
    expect(amber).toContainEqual({ type: "Set", fixtures: [6], attribute: "Red", level: 100 });
    const blue = pickerMessages(wash, rig(), [], 240, 100);
    expect(blue).toContainEqual({ type: "Set", fixtures: [6], attribute: "Amber", level: 0 });
    const violet = pickerMessages(wash, rig(), [], 270, 100);
    expect(violet).toContainEqual({ type: "Set", fixtures: [6], attribute: "UV", level: 100 });
    const green = pickerMessages(wash, rig(), [], 120, 100);
    expect(green).toContainEqual({ type: "Set", fixtures: [6], attribute: "UV", level: 0 });
  });

  // @req US-372, FR-710, FR-406
  it("mixes the new channels for a colour of a row with own colours", () => {
    const row = control("ColourRow", [{ type: "Fixture", fixture: 5 }], {
      colours: [{ name: "Red", colour: { red: 100, green: 0, blue: 0 } }],
    });
    expect(rowPressMessages(row, rig(), [], "Red")).toContainEqual({
      type: "Set",
      fixtures: [5],
      attribute: "Magenta",
      level: 100,
    });
  });

  // @req US-372, FR-710, FR-407
  it("sets the amber and UV channels of a mixer directly and mixes amber on other fixtures", () => {
    const mixer = control(
      "ColourMixer",
      [
        { type: "Fixture", fixture: 6 },
        { type: "Fixture", fixture: 1 },
      ],
      { mixer: "RgbawUv" },
    );
    const messages = mixerMessages(mixer, rig(), [], { Amber: 255, UV: 102 });
    expect(messages).toContainEqual({ type: "Set", fixtures: [6], attribute: "Amber", level: 100 });
    expect(messages).toContainEqual({ type: "Set", fixtures: [6], attribute: "UV", level: 40 });
    expect(messages).toContainEqual({ type: "Set", fixtures: [6], attribute: "Red", level: 0 });
    expect(messages).toContainEqual({ type: "Set", fixtures: [6], attribute: "Green", level: 0 });
    expect(messages).toContainEqual({ type: "Set", fixtures: [1], attribute: "Red", level: 100 });
    expect(messages).toContainEqual({ type: "Set", fixtures: [1], attribute: "Green", level: 75 });
  });

  // @req US-372, FR-710, FR-407
  it("sets cyan, magenta and yellow of a CMY fixture from the mixed colour", () => {
    const mixer = control("ColourMixer", [{ type: "Fixture", fixture: 5 }], { mixer: "Rgb" });
    const messages = mixerMessages(mixer, rig(), [], { Red: 255 });
    expect(messages).toContainEqual({ type: "Set", fixtures: [5], attribute: "Cyan", level: 0 });
    expect(messages).toContainEqual({
      type: "Set",
      fixtures: [5],
      attribute: "Yellow",
      level: 100,
    });
  });
});

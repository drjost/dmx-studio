import { describe, expect, it } from "vitest";
import {
  addPreset,
  attributeChoices,
  behaviourOf,
  behavioursOf,
  buttonState,
  deletePreset,
  editRow,
  fixturesOf,
  goboMessage,
  goboSlots,
  hueToRgb,
  leftAlone,
  levelMessages,
  levelOf,
  positionMessage,
  rememberedLevel,
  mixerChannels,
  mixerMessages,
  pickerMessages,
  presetMessage,
  presetTable,
  presetsOf,
  pressMessages,
  releaseMessages,
  renamePreset,
  rowColours,
  rowPressMessages,
  setMoveTime,
  storePositions,
  useOwnColours,
  usePalette,
  xyMessages,
} from "../src/lib/controls";
import { midiFunctions, midiMessages } from "../src/lib/midi";
import type { Control } from "../src/protocol/Control";
import type { Link } from "../src/protocol/Link";
import { show } from "./fixtures/show";

function control(kind: Control["kind"], targets: Link[], extra: Partial<Control> = {}): Control {
  return { name: "C", kind, x: 1, y: 1, w: 1, h: 1, targets, ...extra };
}

const chorusAndStrobe: Link[] = [
  { type: "Scene", name: "Chorus" },
  { type: "Effect", name: "Strobe" },
];

describe("buttons", () => {
  // @req US-160, FR-393, FR-399
  it("recalls the scene and starts the effect of a Go button with one press", () => {
    const go = control("Button", chorusAndStrobe, { behaviour: "Go" });
    expect(pressMessages(go, show(), [])).toEqual([
      { type: "RecallScene", name: "Chorus" },
      { type: "LaunchEffect", name: "Strobe" },
    ]);
    const fn = control("Button", [{ type: "Function", function: "NextScene" }], {
      behaviour: "Go",
    });
    expect(pressMessages(fn, show({ current_scene: "Intro" }), [])).toEqual([
      { type: "RecallScene", name: "Chorus" },
    ]);
    const release = control("Button", [{ type: "Function", function: "ReleaseAllChannels" }]);
    expect(pressMessages(release, show(), [])).toEqual([
      { type: "ReleaseChannel", universe: 1, channel: 7 },
      { type: "ReleaseChannel", universe: 1, channel: 9 },
    ]);
  });

  // @req US-160, FR-399
  it("starts the targets of a Toggle button on one press and stops them on the next", () => {
    const toggle = control(
      "Button",
      [
        { type: "Effect", name: "Strobe" },
        { type: "Effect", name: "Wave" },
      ],
      { behaviour: "Toggle" },
    );
    const launch = [
      { type: "LaunchEffect", name: "Strobe" },
      { type: "LaunchEffect", name: "Wave" },
    ];
    expect(pressMessages(toggle, show(), [])).toEqual(launch);
    expect(pressMessages(toggle, show({ running_effects: ["Strobe"] }), [])).toEqual(launch);
    const all = show({ running_effects: ["Strobe", "Wave"] });
    expect(pressMessages(toggle, all, [])).toEqual([
      { type: "ReleaseEffect", name: "Strobe" },
      { type: "ReleaseEffect", name: "Wave" },
    ]);
  });

  // @req US-160, FR-399
  it("applies the targets of a Flash button only while it is held", () => {
    const flash = control(
      "Button",
      [
        { type: "Scene", name: "Chorus" },
        { type: "Group", name: "Spots" },
      ],
      {
        behaviour: "Flash",
      },
    );
    expect(pressMessages(flash, show(), [])).toEqual([
      { type: "PressFlash", target: { type: "Scene", name: "Chorus" } },
      { type: "PressFlash", target: { type: "Fixtures", fixtures: [3, 4] } },
    ]);
    expect(releaseMessages(flash, show(), [])).toEqual([
      { type: "ReleaseFlash", target: { type: "Scene", name: "Chorus" } },
      { type: "ReleaseFlash", target: { type: "Fixtures", fixtures: [3, 4] } },
    ]);
    expect(releaseMessages(control("Button", chorusAndStrobe), show(), [])).toEqual([]);
  });

  // @req US-620, FR-950
  it("switches the master palette from a button with the behaviour Palette", () => {
    const change = { fade: false, fade_ms: 2000 };
    const cold = control("Button", [{ type: "MasterPalette", palette: "Cold", change }]);
    expect(behaviourOf(cold)).toBe("Palette");
    // A button has actions, not a choice of behaviour (FR-1070).
    expect(behavioursOf(cold)).toEqual([]);
    expect(pressMessages(cold, show(), [])).toEqual([
      { type: "SwitchMasterPalette", palette: "Cold", change },
    ]);
    expect(releaseMessages(cold, show(), [])).toEqual([]);
    expect(buttonState(cold, show({ master_palette: "Cold" }), false)).toBe("Active");
  });

  // @req US-620, FR-950, FR-031
  it("lets MIDI trigger a palette switch like a press", () => {
    const state = show({ palette_change: { fade: true, fade_ms: 500 } });
    const found = midiFunctions(state).find((f) => f.group === "Palettes");
    expect(found?.label).toBe("Palette Brand");
    const link = {
      input: { device: "d", kind: "Note" as const, channel: 1, number: 1 },
      link: found?.link as Link,
    };
    const event = { kind: "Note" as const, channel: 1, number: 1, value: 127 };
    expect(midiMessages(link, event, false, state, [])).toEqual([
      { type: "SwitchMasterPalette", palette: "Brand", change: { fade: true, fade_ms: 500 } },
    ]);
  });

  // @req US-160, FR-400
  it("shows Running, Active, Flashing, Off or Go", () => {
    const toggle = control("Button", [{ type: "Effect", name: "Strobe" }], {
      behaviour: "Toggle",
    });
    expect(buttonState(toggle, show(), false)).toBe("Off");
    expect(buttonState(toggle, show({ running_effects: ["Strobe"] }), false)).toBe("Running");
    const go = control("Button", [{ type: "Scene", name: "Chorus" }], { behaviour: "Go" });
    expect(buttonState(go, show(), false)).toBe("Go");
    expect(buttonState(go, show({ current_scene: "Chorus" }), false)).toBe("Active");
    const flash = control("Button", [{ type: "Scene", name: "Chorus" }], { behaviour: "Flash" });
    expect(buttonState(flash, show(), true)).toBe("Flashing");
  });
});

describe("faders and knobs", () => {
  // @req US-887, FR-1588, FR-410
  it("sets group Intensity and the intensity of fixtures and channels with Level", () => {
    const fader = control(
      "Fader",
      [
        { type: "Scene", name: "Intro" },
        { type: "Group", name: "Pars" },
        { type: "Fixture", fixture: 3 },
        { type: "Channel", universe: 2, channel: 17 },
      ],
      { behaviour: "Level" },
    );
    expect(levelMessages(fader, show(), [], 50)).toEqual([
      { type: "SetGroup", group: "Pars", attribute: "Intensity", level: 50, source: "C" },
      { type: "Set", fixtures: [3], attribute: "Intensity", level: 50, source: "C" },
      { type: "SetChannel", universe: 2, channel: 17, value: 128, source: "C" },
    ]);
  });

  // @req US-164, FR-410
  it("sends its position to a group channel as a named source", () => {
    const fader = control("Fader", [{ type: "GroupChannel", group: "Pars", channel: "Warmth" }]);
    expect(levelMessages(fader, show(), [], 40)).toEqual([
      {
        type: "SetGroup",
        group: "Pars",
        attribute: "Intensity",
        level: 40,
        source: "C",
        channel: "Warmth",
      },
    ]);
  });

  // @req US-161, FR-1228, FR-412, FR-1223
  it("sets the chosen attribute on every fixture of its targets with Attribute", () => {
    const zoom = control(
      "Fader",
      [
        { type: "Group", name: "Spots" },
        { type: "Fixture", fixture: 1 },
      ],
      {
        behaviour: "Attribute",
        attribute: "Zoom",
      },
    );
    expect(levelMessages(zoom, show(), [], 30)).toEqual([
      { type: "Set", fixtures: [3, 4, 1], attribute: "Zoom", level: 30, source: "C" },
    ]);
    expect(leftAlone(zoom, show(), [])).toEqual(["Par 1"]);
  });

  // @req US-161, FR-1228, FR-1237
  it("sends nothing with Speed and Size besides the position, which the server applies (FR-916)", () => {
    const running = show({ running_effects: ["Strobe"] });
    const speed = control("Knob", [{ type: "Effect", name: "Strobe" }], { behaviour: "Speed" });
    expect(levelMessages(speed, running, [], 200)).toEqual([]);
    const size = control("Fader", [{ type: "Effect", name: "Strobe" }], { behaviour: "Size" });
    expect(levelMessages(size, running, [], 40)).toEqual([]);
  });

  // @req FR-916
  it("shows a Speed or Size control at 100% until it was moved", () => {
    const speed = control("Fader", [{ type: "Effect", name: "Strobe" }], { behaviour: "Speed" });
    const size = control("Knob", [{ type: "Effect", name: "Strobe" }], { behaviour: "Size" });
    expect(levelOf(speed, show(), [])).toBe(100);
    expect(levelOf(size, show(), [])).toBe(100);
    const moved = show({ control_levels: [{ control: speed.name, level: 150 }] });
    expect(levelOf(speed, moved, [])).toBe(150);
  });

  // @req US-164, FR-1222, FR-1237
  it("offers only the attributes the linked fixtures have, with their count", () => {
    const fader = control("Fader", [
      { type: "Group", name: "Pars" },
      { type: "Fixture", fixture: 3 },
    ]);
    const choices = attributeChoices(fader, show(), []);
    expect(choices.map((c) => c.attribute)).toEqual([
      "Intensity",
      "Red",
      "Green",
      "Blue",
      "White",
      "Pan",
      "Tilt",
      "Zoom",
      "Gobo",
    ]);
    expect(choices.find((c) => c.attribute === "Red")?.text).toBe("2 of 3 fixtures");
    expect(choices.find((c) => c.attribute === "White")?.text).toBe("1 of 3 fixtures");
    const knob = control("Knob", [{ type: "Group", name: "Spots" }]);
    expect(attributeChoices(knob, show(), []).map((c) => c.attribute)).toEqual(["Zoom"]);
  });

  // @req US-164, FR-410
  it("takes the fixtures of groups and fixtures in target order, each once, else the selection", () => {
    const linked = control("Fader", [
      { type: "Group", name: "Pars" },
      { type: "Fixture", fixture: 1 },
      { type: "Group", name: "Spots" },
    ]);
    expect(fixturesOf(linked, show(), [4])).toEqual([2, 1, 3, 4]);
    expect(fixturesOf(control("Fader", []), show(), [4])).toEqual([4]);
  });
});

describe("colour and beam controls", () => {
  // @req US-163, FR-403
  it("sets pan and tilt from the point of an XY pad on fixtures with pan and tilt", () => {
    const pad = control("PositionPad", [
      { type: "Group", name: "Pars" },
      { type: "Group", name: "Spots" },
    ]);
    expect(xyMessages(pad, show(), [], 20, 70)).toEqual([
      { type: "Set", fixtures: [3, 4], attribute: "Pan", level: 20 },
      { type: "Set", fixtures: [3, 4], attribute: "Tilt", level: 70 },
    ]);
  });

  // @req US-162, FR-404
  it("sets hue and saturation of the picked point as red, green and blue", () => {
    expect(hueToRgb(0, 100)).toEqual({ red: 100, green: 0, blue: 0 });
    expect(hueToRgb(120, 50)).toEqual({ red: 50, green: 100, blue: 50 });
    const picker = control("ColourPicker", [{ type: "Group", name: "Pars" }]);
    expect(pickerMessages(picker, show(), [], 240, 100)).toEqual([
      { type: "Set", fixtures: [2, 1], attribute: "Red", level: 0 },
      { type: "Set", fixtures: [2, 1], attribute: "Green", level: 0 },
      { type: "Set", fixtures: [2, 1], attribute: "Blue", level: 100 },
    ]);
  });

  // @req US-162, FR-405
  it("shows one button per named slot and outputs the chosen slot", () => {
    const wheel = control("GoboWheel", [{ type: "Group", name: "Spots" }]);
    expect(goboSlots(wheel, show(), [])).toEqual(["Open", "Star"]);
    expect(goboMessage(wheel, show(), [], "Star")).toEqual({
      type: "ChooseSlot",
      fixtures: [3, 4],
      attribute: "Gobo",
      name: "Star",
    });
  });

  // @req US-162, FR-954, FR-951
  it("changes the shared colour names, or only the control when it uses own colours", () => {
    const row = control("ColourRow", [
      { type: "Palette", palette: "Brand" },
      { type: "Group", name: "Pars" },
    ]);
    expect(rowColours(row, show()).map((c) => c.name)).toEqual(["Gold", "Blue"]);
    expect(rowPressMessages(row, show(), [], "Gold")).toEqual([
      { type: "ApplyColourName", fixtures: [2, 1], colour: "Gold" },
    ]);
    expect(editRow(row, show(), { op: "rename", from: "Gold", to: "Sun" })).toEqual({
      control: null,
      messages: [{ type: "RenameColourName", from: "Gold", to: "Sun" }],
    });
    expect(
      editRow(row, show(), { op: "recolour", name: "Gold", colour: { red: 1, green: 2, blue: 3 } })
        .messages,
    ).toEqual([
      {
        type: "SetPaletteColour",
        palette: "Brand",
        colour: "Gold",
        value: { red: 1, green: 2, blue: 3 },
      },
    ]);
    const white = { red: 100, green: 100, blue: 100 };
    expect(editRow(row, show(), { op: "add", colour: { name: "Sky", colour: white } })).toEqual({
      control: null,
      messages: [
        { type: "AddColourName", palette: "Brand" },
        { type: "RenameColourName", from: "Colour 3", to: "Sky" },
        { type: "SetPaletteColour", palette: "Brand", colour: "Sky", value: white },
      ],
    });
    expect(editRow(row, show(), { op: "remove", name: "Blue" }).messages).toEqual([
      { type: "RemoveColourName", name: "Blue", confirmed: false },
    ]);
    const own = useOwnColours(row, show());
    expect(own.colours?.map((c) => c.name)).toEqual(["Gold", "Blue"]);
    const changed = editRow(own, show(), { op: "remove", name: "Blue" });
    expect(changed.messages).toEqual([]);
    expect(changed.control?.colours?.map((c) => c.name)).toEqual(["Gold"]);
    expect(rowPressMessages(own, show(), [], "Blue")).toEqual([
      { type: "Set", fixtures: [2, 1], attribute: "Red", level: 0 },
      { type: "Set", fixtures: [2, 1], attribute: "Green", level: 0 },
      { type: "Set", fixtures: [2, 1], attribute: "Blue", level: 100 },
    ]);
    expect(usePalette(own).colours).toBeUndefined();
  });

  // @req US-162, FR-407
  it("sets each colour channel and mixes white and amber on fixtures without them", () => {
    expect(mixerChannels("Rgbw")).toEqual(["Red", "Green", "Blue", "White"]);
    expect(mixerChannels("RgbawUv")).toEqual(["Red", "Green", "Blue", "Amber", "White", "UV"]);
    const mixer = control("ColourMixer", [{ type: "Group", name: "Pars" }], { mixer: "Rgbw" });
    expect(mixerMessages(mixer, show(), [], { Red: 255, White: 51 })).toEqual([
      { type: "Set", fixtures: [2], attribute: "Red", level: 100 },
      { type: "Set", fixtures: [2], attribute: "Green", level: 0 },
      { type: "Set", fixtures: [2], attribute: "Blue", level: 0 },
      { type: "Set", fixtures: [2], attribute: "White", level: 20 },
      { type: "Set", fixtures: [1], attribute: "Red", level: 100 },
      { type: "Set", fixtures: [1], attribute: "Green", level: 20 },
      { type: "Set", fixtures: [1], attribute: "Blue", level: 20 },
    ]);
  });
});

describe("positions", () => {
  const positions = control(
    "Positions",
    [
      { type: "Group", name: "Spots" },
      { type: "Fixture", fixture: 1 },
    ],
    {
      move_ms: 2000,
      presets: [
        {
          name: "Drums",
          positions: [
            { fixture: 3, pan: 10, tilt: 20 },
            { fixture: 4, pan: 90, tilt: 30 },
            { fixture: 9, pan: 50, tilt: 50 },
          ],
        },
      ],
    },
  );

  // @req US-163, FR-408
  it("moves every fixture to its own stored position over the move time", () => {
    expect(presetMessage(positions, show(), [], 0)).toEqual({
      type: "MovePositions",
      positions: [
        { fixture: 3, pan: 10, tilt: 20 },
        { fixture: 4, pan: 90, tilt: 30 },
      ],
      fade_ms: 2000,
    });
  });

  // @req US-163, FR-409
  it("shows, stores, adds, renames and deletes presets and sets the move time", () => {
    expect(presetTable(positions, show(), [], 0)).toEqual([
      { fixture: 3, name: "Spot 1", pan: 10, tilt: 20 },
      { fixture: 4, name: "Spot 2", pan: 90, tilt: 30 },
    ]);
    const stored = storePositions(positions, show(), [], 0);
    expect(presetsOf(stored)[0]?.positions).toEqual([
      { fixture: 3, pan: 25, tilt: 75 },
      { fixture: 4, pan: 60, tilt: 40 },
    ]);
    const added = addPreset(positions);
    expect(presetsOf(added).map((p) => p.name)).toEqual(["Drums", "Position 2"]);
    expect(presetsOf(renamePreset(added, 1, "Crowd"))[1]?.name).toBe("Crowd");
    expect(presetsOf(deletePreset(added, 0)).map((p) => p.name)).toEqual(["Position 2"]);
    expect(presetsOf(deletePreset(positions, 0))).toHaveLength(1);
    expect(setMoveTime(positions, 1.5).move_ms).toBe(1500);
  });
});

describe("the position of a fader", () => {
  const scene = control("Fader", [{ type: "Scene", name: "Chorus" }], {
    name: "Chorus fader",
    behaviour: "Level",
  });

  // @req FR-1228, FR-009
  it("is shown from the position the server kept, also for faders that no fixture reveals", () => {
    const state = show({ control_levels: [{ control: "Chorus fader", level: 64 }] });
    expect(levelOf(scene, show(), [])).toBeUndefined();
    expect(levelOf(scene, state, [])).toBe(64);
    expect(rememberedLevel(scene, state)).toBe(64);
    const channel = control("Fader", [{ type: "GroupChannel", group: "Pars", channel: "Red" }], {
      name: "Red fader",
    });
    expect(
      levelOf(channel, show({ control_levels: [{ control: "Red fader", level: 30 }] }), []),
    ).toBe(30);
  });

  // @req FR-1228, FR-009
  it("is sent as a message that names the control", () => {
    expect(positionMessage(scene, 64)).toEqual({
      type: "SetControlLevel",
      control: "Chorus fader",
      level: 64,
    });
  });
});

describe("the position of a Level fader on a group", () => {
  const fader = (extra: Partial<Control> = {}) =>
    control("Fader", [{ type: "Group", name: "Spots" }], { name: "Spots fader", ...extra });
  const mastered = (master: number | undefined, levels = {}) => {
    const state = show({ control_levels: [{ control: "Spots fader", level: 30 }] });
    for (const g of state.groups) if (g.name === "Spots") g.master = master;
    for (const f of state.fixtures) f.levels = levels;
    return state;
  };

  // The fader drives the group master (Q-302), not the intensity of the fixtures.
  // @req FR-1228, FR-541, FR-009
  it("is the group master it drives, not the intensity of the fixtures", () => {
    expect(levelOf(fader(), mastered(60), [])).toBe(60);
    expect(levelOf(fader(), mastered(60, { Intensity: 10 }), [])).toBe(60);
    // A group whose master was never set is at 100%.
    expect(levelOf(fader(), mastered(undefined), [])).toBe(100);
  });

  // @req FR-1228, FR-416, FR-009
  it("is the kept position where the fader is shaped, as the master does not tell it", () => {
    const shaped = fader({
      shape: { low: 0, high: 50, invert: false, curve: "Linear", strength: 0, fan: 0 },
    });
    expect(levelOf(shaped, mastered(15), [])).toBe(30);
  });
});

describe("a control on a raw channel", () => {
  // @req FR-420, FR-421, FR-371
  it("sends as a control named after it, not as a value set by hand", () => {
    const fader = control("Fader", [{ type: "Channel", universe: 1, channel: 5 }], {
      name: "Dim",
    });
    expect(levelMessages(fader, show(), [], 100)).toEqual([
      { type: "SetChannel", universe: 1, channel: 5, value: 255, source: "Dim" },
    ]);
    const flash = control("Button", [{ type: "Channel", universe: 1, channel: 5 }], {
      name: "Fog",
      behaviour: "Flash",
    });
    expect(pressMessages(flash, show(), [])).toEqual([
      { type: "SetChannel", universe: 1, channel: 5, value: 255, source: "Fog" },
    ]);
    expect(releaseMessages(flash, show(), [])).toEqual([
      { type: "ReleaseChannel", universe: 1, channel: 5, source: "Fog" },
    ]);
  });
});

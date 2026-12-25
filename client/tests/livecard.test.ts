import { describe, expect, it } from "vitest";
import type { Control } from "../src/protocol/Control";
import type { ColumnState } from "../src/protocol/ColumnState";
import type { State } from "../src/protocol/State";
import { presetsOf, setPresetPosition } from "../src/lib/controls";
import {
  BEHAVIOUR_HELP,
  chipLook,
  dial,
  MIXER_LOOK,
  mixerColour,
  subText,
  typeName,
  valueText,
  wheelColour,
} from "../src/lib/livecard";
import { CHIP_COLOURS, chipKind } from "../src/lib/linking";
import {
  clipColour,
  clipName,
  clipSub,
  deviceCount,
  deviceLook,
  stopText,
} from "../src/lib/session";

function control(kind: Control["kind"], extra: Partial<Control> = {}): Control {
  return { name: "C", kind, x: 1, y: 1, w: 1, h: 1, targets: [], ...extra };
}

describe("live control cards (UI prototype 2, board Live)", () => {
  // @req FR-393
  it("says Not linked for a control without targets and nothing for a label", () => {
    expect(subText(control("Fader"))).toBe("Not linked");
    expect(subText(control("Label"))).toBe("");
  });

  // @req FR-401
  it("puts the attribute in front of the value of an attribute fader only", () => {
    const f = control("Fader", { behaviour: "Attribute", attribute: "Zoom" });
    expect(valueText(f, 42.4)).toBe("Zoom 42 %");
    expect(valueText(f, 42.4, false)).toBe("42 %");
    expect(valueText(control("Fader", { behaviour: "Level" }), 7)).toBe("7 %");
  });

  // @req FR-402
  it("draws the arc and the needle of a knob and keeps them in range", () => {
    expect(dial(0).arc).toBe("0.0 200");
    expect(dial(100).arc).toBe("89.5 200");
    expect(dial(250).arc).toBe(dial(100).arc);
    expect(dial(-5).arc).toBe(dial(0).arc);
    expect(dial(100, 200).arc).toBe("44.8 200");
    const start = dial(0);
    expect(start.x).toBeLessThan(24);
    expect(start.y).toBeGreaterThan(24);
  });

  // @req FR-407
  it("colours the mixer channels and mixes them", () => {
    expect(MIXER_LOOK.UV.letter).toBe("UV");
    expect(Object.keys(MIXER_LOOK)).toHaveLength(6);
    expect(mixerColour({})).toBe("rgb(0,0,0)");
    expect(mixerColour({ Red: 255 })).toBe("rgb(255,0,0)");
    expect(mixerColour({ Red: 255, Green: 255, Blue: 255 })).toBe("rgb(255,255,255)");
  });

  // @req FR-404
  it("turns a hue and a radius of the colour wheel into a colour", () => {
    expect(wheelColour(120, 1)).toBe("hsl(120,100%,50%)");
    expect(wheelColour(0, 0)).toBe("hsl(0,0%,100%)");
  });

  // @req FR-388
  it("gives each drawer tab its colour and hint", () => {
    expect(chipLook("Scenes").hint).toBe("→ button");
    expect(chipLook("Groups").hint).toBe("→ fader");
    expect(chipLook("Controls", { w: 2, h: 3 }).hint).toBe("2×3");
    expect(chipLook("Controls").hint).toBe("empty");
  });

  // @req FR-399, FR-401, FR-402, FR-721
  it("explains every behaviour in one line", () => {
    for (const text of Object.values(BEHAVIOUR_HELP)) expect(text.length).toBeGreaterThan(10);
    expect(Object.keys(BEHAVIOUR_HELP)).toHaveLength(8);
  });

  // @req FR-393
  it("names the kind of a target", () => {
    expect(typeName({ type: "Scene", name: "A" } as never)).toBe("Scene");
    expect(typeName({ type: "Group", name: "A" } as never)).toBe("Group intensity");
  });
});

describe("connection matrix chips (board Connections)", () => {
  // @req FR-436
  it("sorts a way of reaching a fixture into one chip kind", () => {
    expect(chipKind("raw", "Ch 4")).toBe("Raw");
    expect(chipKind("group channel", "Dim")).toBe("Group channel");
    expect(chipKind(undefined, "Dim")).toBe("Intensity");
    expect(chipKind(undefined, "P/T")).toBe("Position");
    expect(chipKind(undefined, "Red + Green")).toBe("Colour");
    expect(chipKind(undefined, "Anim + Dim")).toBe("Animation");
    expect(chipKind(undefined, "Zoom")).toBe("Beam");
    expect(Object.keys(CHIP_COLOURS)).toHaveLength(7);
  });
});

describe("session grid cards (board Session)", () => {
  const animation = { name: "Wave" } as never;
  // @req FR-442, FR-453
  it("names and describes a clip", () => {
    const anim = { kind: "animation" as const, lengthBeats: 8, animations: [animation] };
    expect(clipName(anim, "Verse")).toBe("Wave");
    expect(clipSub(anim)).toBe("animation · 2 bars");
    const look = { kind: "look" as const, lengthBeats: 0, animations: [] };
    expect(clipName(look, "Verse")).toBe("Verse");
    expect(clipSub(look)).toBe("look · holds");
    expect(clipName({ kind: "script", lengthBeats: 0, animations: [] }, "Verse")).toBe("Script");
  });

  // @req FR-457, FR-460
  it("counts the devices of a column", () => {
    const col = { name: "FX" } as ColumnState;
    const none = { session: { chains: {} } } as unknown as State;
    expect(deviceCount(none, col)).toBe("0 devices");
    const one = { session: { chains: { FX: { devices: [{}] } } } } as unknown as State;
    expect(deviceCount(one, col)).toBe("1 device");
  });

  // @req FR-450, FR-454
  it("says what the stop button of a column does", () => {
    const col = (patch: Partial<ColumnState>): ColumnState => ({
      name: "FX",
      group: true,
      playing: null,
      started_beat: null,
      queued: null,
      ...patch,
    });
    expect(stopText(col({}))).toBe("stopped");
    expect(stopText(col({ playing: "Verse" }))).toBe("Stop");
  });

  // @req FR-457, FR-467
  it("gives each kind of device and clip its colour", () => {
    expect(deviceLook("movement").colour).not.toBe(deviceLook("effect").colour);
    expect(deviceLook("script").icon.length).toBeGreaterThan(0);
    expect(clipColour("animation")).not.toBe(clipColour("script"));
  });
});

describe("editing a stored position in the Link panel", () => {
  const positions = control("Positions", {
    presets: [{ name: "Drums", positions: [{ fixture: 3, pan: 10, tilt: 20 }], move_ms: 0 }],
  } as never);
  // @req FR-409
  it("sets pan or tilt of one fixture, adds it when missing and clamps to 0 to 100", () => {
    const pan = presetsOf(setPresetPosition(positions, 0, 3, "pan", 60))[0];
    expect(pan?.positions).toEqual([{ fixture: 3, pan: 60, tilt: 20 }]);
    const added = presetsOf(setPresetPosition(positions, 0, 4, "tilt", 150))[0];
    expect(added?.positions[1]).toEqual({ fixture: 4, pan: 50, tilt: 100 });
    expect(setPresetPosition(positions, 0, 3, "pan", Number.NaN)).toBe(positions);
  });
});

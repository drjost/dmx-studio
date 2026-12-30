// What the displays ask the value watch for and read from its reports
// (ADR-0120).
import { describe, expect, it } from "vitest";
import { displayNeeds, levelsOf, readingOf } from "../src/lib/displayvalues";
import type { Control } from "../src/protocol/Control";
import type { ChannelSource } from "../src/protocol/ChannelSource";
import type { ControlKind } from "../src/protocol/ControlKind";
import type { ValuesReport } from "../src/protocol/ValuesReport";
import { show } from "./fixtures/show";

function display(kind: ControlKind, settings: Partial<NonNullable<Control["display"]>>): Control {
  return { name: "D", kind, x: 1, y: 1, w: 4, h: 1, display: settings as Control["display"] };
}

const wash = () => show({ groups: [{ name: "Wash", fixtures: [2, 1] }] });

// Par 1: Intensity, Red, Green, Blue.
const report: ValuesReport = {
  fixtures: [
    {
      fixture: 1,
      before: [255, 255, 128, 0],
      output: [0, 255, 128, 0],
      sources: [{ address: 2, kind: "Effect", name: "Rainbow chase", group: null }],
    },
  ],
  channels: [{ universe: 1, channel: 1, before: 255, output: 51, source: null }],
  group_channels: [{ group: "Wash", channel: "Dimmer", before: 255, output: 102 }],
  outputs: [{ instance: "Chase", output: "Level", level: 40 }],
};

describe("what a display needs", () => {
  // @req FR-909, FR-910
  it("asks for the fixtures of its group, with sources only while a tile is open", () => {
    const control = display("FixtureColours", { group: "Wash" });
    expect(displayNeeds(control, wash(), false)).toEqual({ fixtures: [2, 1], sources: false });
    expect(displayNeeds(control, wash(), true)).toEqual({ fixtures: [2, 1], sources: true });
    expect(displayNeeds(display("Status", {}), wash(), false)).toEqual({});
  });

  // @req FR-912
  it("asks for the channels, group channels and outputs of a meter", () => {
    const control = display("LevelMeter", {
      meters: [
        { type: "Channel", universe: 1, channel: 1 },
        { type: "GroupChannel", group: "Wash", channel: "Dimmer" },
        { type: "Output", instance: "Chase", output: "Level" },
      ],
    });
    expect(displayNeeds(control, wash(), false)).toEqual({
      channels: [{ universe: 1, channel: 1 }],
      group_channels: [{ group: "Wash", channel: "Dimmer" }],
      outputs: [{ instance: "Chase", output: "Level" }],
    });
  });
});

describe("what a display reads", () => {
  // @req FR-901, FR-910
  it("takes the output or the values before the masters and names the source", () => {
    const output = readingOf(wash(), report, 1, "Output");
    expect(output).toMatchObject({ intensity: 0, red: 255, green: 128, blue: 0, dimmer: 0 });
    expect(output?.source).toBe("effect Rainbow chase");
    const before = readingOf(wash(), report, 1, "BeforeMasters");
    expect(before).toMatchObject({ intensity: 1, dimmer: 255, colour: "#ff8000" });
    expect(readingOf(wash(), report, 2, "Output")).toBeUndefined();
    expect(readingOf(wash(), undefined, 1, "Output")).toBeUndefined();
  });

  // @req FR-901, FR-912
  it("gives each bar its percent; masters do not act on an effect output", () => {
    const meters: NonNullable<Control["display"]>["meters"] = [
      { type: "Channel", universe: 1, channel: 1 },
      { type: "GroupChannel", group: "Wash", channel: "Dimmer" },
      { type: "Output", instance: "Chase", output: "Level" },
      { type: "Channel", universe: 1, channel: 9 },
    ];
    expect(levelsOf(report, meters, "Output")).toEqual([20, 40, 40, undefined]);
    expect(levelsOf(report, meters, "BeforeMasters")).toEqual([100, 100, 40, undefined]);
  });
});

/** Who the tile of Par 1 says its colour is from, with this Live label on "Fader 1". */
function tileSource(label: string, kind: ChannelSource["kind"]) {
  const fader: Control = { name: "Fader 1", label, kind: "Fader", x: 1, y: 1, w: 1, h: 3 };
  const layouts = [{ name: "Live", pages: [{ name: "Page 1", controls: [fader] }] }];
  const withFader = show({ layouts } as unknown as Parameters<typeof show>[0]);
  const found = report.fixtures?.[0];
  if (!found) throw new Error("no fixture in the report");
  const sources = [{ address: 2, kind, name: "Fader 1", group: null }];
  return readingOf(withFader, { ...report, fixtures: [{ ...found, sources }] }, 1, "Output")
    ?.source;
}

describe("the source a tapped tile names", () => {
  // @req FR-910, FR-396
  it("is the Live label of a control", () => {
    expect(tileSource("Stage wash", "Control")).toBe("Stage wash");
  });

  // @req FR-910, FR-396
  it("is the internal name of a control whose label is blank", () => {
    expect(tileSource("   ", "Control")).toBe("Fader 1");
  });

  // @req FR-910, FR-396
  it("is the own name of a scene or effect that shares a control's internal name", () => {
    expect(tileSource("Stage wash", "Scene")).toBe("Fader 1");
    expect(tileSource("Stage wash", "Effect")).toBe("effect Fader 1");
  });
});

describe("the source a tapped tile names for a group fader", () => {
  // @req US-884, FR-910, FR-1584
  it("is the group and group channel", () => {
    const found = report.fixtures?.[0];
    if (!found) throw new Error("no fixture in the report");
    // What the server sends; the generated type has no `channel` yet.
    const source = {
      address: 2,
      kind: "GroupFader",
      name: "",
      group: "Front",
      channel: "Red",
    } as ChannelSource;
    const from = { ...report, fixtures: [{ ...found, sources: [source] }] };

    expect(readingOf(wash(), from, 1, "Output")?.source).toBe("Front › Red");
  });
});

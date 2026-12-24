// The looks of the screens Channels, Signal flow and Animations as on the
// prototype boards (ADR-0093): chips, rules, icons and the parameter picker.
import { describe, expect, it } from "vitest";
import {
  addressText,
  addressRange,
  channelLook,
  channelPaint,
  channelSource,
  faderLabel,
  hexA,
  stripWidth,
  SWATCHES,
} from "../src/lib/channelsboard";
import {
  CHANNELS_LEGEND,
  channelsCountText,
  fadersShownCount,
  handCount,
  type Fader,
} from "../src/lib/channelsview";
import {
  flowChain,
  flowMasters,
  flowOutput,
  flowRule,
  flowSourceChips,
  FLOW_LEGEND,
  flowColumns,
  flowHint,
  flowSubtitle,
  flowTitle,
  kindColour,
} from "../src/lib/flowboard";
import {
  browserLabel,
  deviceColour,
  deviceIcon,
  paramKey,
  paramText,
  pickDevices,
} from "../src/lib/chainboard";
import { parameters } from "../src/lib/chains";
import type { Chain } from "../src/protocol/Chain";
import type { ChannelsReport } from "../src/protocol/ChannelsReport";
import type { Device } from "../src/protocol/Device";
import type { FlowChannel } from "../src/protocol/FlowChannel";
import type { State } from "../src/protocol/State";

function channel(over: Partial<FlowChannel> = {}): FlowChannel {
  return {
    attribute: "Red",
    rule: "Latest",
    sources: [],
    processing: null,
    modifiers: [],
    masters: [],
    level: 50,
    universe: 1,
    addresses: [22],
    dmx: [102],
    ...over,
  };
}

describe("Signal flow rows (prototype board Flow)", () => {
  // @req FR-375
  it("names the rule with its hint", () => {
    expect(flowRule(channel({ rule: "Highest" }))).toEqual({
      label: "HTP",
      hint: "highest value wins",
    });
    expect(flowRule(channel({ rule: "Latest" })).label).toBe("LTP");
    expect(flowRule(channel({ rule: "ByHand" })).hint).toBe("set by hand wins over everything");
    expect(flowRule(channel({ rule: "OneSource" })).label).toBe("ONE SOURCE");
    expect(flowRule(channel({ rule: "Nothing" })).label).toBe("—");
  });

  // @req FR-374
  it("colours a source by its kind", () => {
    expect(kindColour("Scene")).toBe("#e8a33d");
    expect(kindColour("Fader")).toBe(kindColour("Control"));
    expect(kindColour("Animation")).toBe("#3fb8af");
    expect(kindColour("ByHand")).toBe(kindColour("Programmer"));
  });

  // @req FR-374, FR-378
  it("draws a chip per source, the winner marked, and 'nothing sends' without one", () => {
    const c = channel({
      sources: [
        {
          kind: "Scene",
          name: "Verse",
          group: null,
          channel: null,
          sent: 20,
          level: 20,
          counts: false,
        },
        {
          kind: "Fader",
          name: "Front warm",
          group: "Front",
          channel: "Warm",
          sent: 55,
          level: 57,
          counts: true,
        },
      ],
    });
    const chips = flowSourceChips(c, null);
    expect(chips.map((s) => [s.name, s.via, s.level, s.winner])).toEqual([
      ["Scene Verse", "", 20, false],
      ["Fader Front warm", "→ Front · Warm", 57, true],
    ]);
    expect(flowSourceChips(channel(), null)[0]?.name).toBe("nothing sends");
    // By control: only that control, with who overruled it.
    const only = flowSourceChips(c, "Verse");
    expect(only).toHaveLength(1);
    expect(only[0]?.name).toBe("Scene Verse · overruled by Front warm");
  });

  // @req FR-376
  it("lists processing steps, modifiers and masters as chips", () => {
    const c = channel({
      processing: {
        group: "Front",
        channel: "Intensity",
        processing: { limit: 90, curve: "SCurve", strength: 50, smooth_ms: 0 },
      },
      modifiers: ["Cap"],
      masters: [
        { kind: "Muted" },
        { kind: "GroupMaster", group: "Front", percent: 100 },
        { kind: "GrandMaster", percent: 80 },
        { kind: "Blackout" },
      ],
    });
    expect(flowChain(c, false).map((d) => d.name)).toEqual([
      "Limit 90 %",
      "Curve S-curve 50 %",
      "Cap",
    ]);
    expect(flowChain(c, true)[0]?.name).toBe("direct");
    // A group master at 100 % is not worth a chip.
    expect(flowMasters(c).map((m) => m.name)).toEqual(["Muted", "GM 80 %", "Blackout"]);
    expect(flowMasters(c)[1]?.fg).toBe("#f5a524");
  });

  // @req FR-377, NFR-044
  it("words the DMX output, 16 bit as a percentage", () => {
    expect(flowOutput(channel({ addresses: [22], dmx: [255] }))).toMatchObject({
      address: "U1 · 22",
      value: "255",
      meter: 100,
      wide: false,
      colour: "#ff453a",
    });
    expect(
      flowOutput(channel({ attribute: "Pan", addresses: [73, 74], dmx: [128, 0] })),
    ).toMatchObject({
      address: "U1 · 73+74",
      value: "50%",
      wide: true,
    });
  });

  // @req FR-374, FR-378, FR-641
  it("words the subtitle by fixture and by control", () => {
    const show = {
      fixtures: [{ id: 3, address: 21 }],
      groups: [{ name: "Front", fixtures: [3] }],
    } as unknown as State;
    expect(flowSubtitle(show, "fixture", 3)).toBe(
      "Group Front · address 21 · every value and the rule that decides it",
    );
    expect(flowSubtitle(show, "control", null)).toContain("whether it counts");
  });
});

describe("Channels strips (prototype board Channels)", () => {
  const fader = (over: Partial<Fader> = {}): Fader => ({
    addresses: [73],
    attribute: "Pan",
    max: 255,
    fixtures: [10],
    ...over,
  });

  // @req FR-335, NFR-043
  it("gives light functions a tint and a glow that follow the value", () => {
    const red = channelLook("Red", null);
    expect(red.light).toBe(true);
    expect(channelPaint(red, 0).glow).toBe("none");
    expect(channelPaint(red, 1).glow).toContain("rgba(255, 69, 58");
    expect(channelPaint(red, 1).disc).toBe(hexA("#ff453a", 1));
    // The dimmer keeps its sun on a dark disc; a function that is not light is not tinted.
    expect(channelLook("Intensity", null).icon).not.toBeNull();
    expect(channelPaint(channelLook("Intensity", null), 1).disc).toBe("#1a1e25");
    expect(channelPaint(channelLook("Pan", null), 1).tint).toBe("transparent");
  });

  // @req FR-560
  it("keeps the name a fixture file gives a raw channel", () => {
    expect(channelLook("Raw:4", "Fog").label).toBe("Fog");
    expect(channelLook("Raw:4", null).label).toBe("Raw");
  });

  // @req FR-336
  it("shows a 16-bit fader wider, with '· 16' and both addresses", () => {
    const wide = fader({ addresses: [73, 74], max: 65535 });
    expect(stripWidth(wide)).toBe(72);
    expect(stripWidth(fader())).toBe(58);
    expect(faderLabel(channelLook("Pan", null), wide)).toBe("Pan · 16");
    expect(addressText(wide)).toBe("73+74");
  });

  // @req FR-338, FR-341
  it("says where a value comes from: by hand first, then the report", () => {
    const report = {
      universe: 1,
      before: [],
      output: [],
      sources: [
        { address: 73, kind: "Animation", name: "Spot sweep", group: null },
        { address: 74, kind: "ByHand", name: "", group: "Spots" },
        { address: 75, kind: "Scene", name: "Warm", group: null },
      ],
    } as unknown as ChannelsReport;
    expect(channelSource(report, fader(), true)).toEqual({ text: "By hand", kind: "hand" });
    expect(channelSource(report, fader(), false)).toEqual({
      text: "Spot sweep",
      kind: "animation",
    });
    expect(channelSource(report, fader({ addresses: [74] }), false)).toEqual({
      text: "Group Spots",
      kind: "group",
    });
    expect(channelSource(report, fader({ addresses: [75] }), false).text).toBe("Scene Warm");
    expect(channelSource(undefined, fader(), false).kind).toBe("none");
  });

  // @req FR-349
  it("offers six colour swatches and writes the address range", () => {
    expect(SWATCHES.map((s) => s.name)).toEqual(["Red", "Amber", "Green", "Cyan", "Blue", "White"]);
    expect(addressRange(1, 73, 84)).toBe("1.73 – 84");
  });
});

describe("Animations cards (prototype board Devices)", () => {
  const device = (over: Partial<Device>, kind: Device["kind"]): Device => ({
    id: 1,
    name: "Pulse",
    on: true,
    kind,
    acts_on: [],
    layer: "Relative",
    speed: { Beats: 2 },
    depth: 40,
    spread: 25,
    order: "Forward",
    amount: 0,
    rate: 1,
    on_time: 50,
    glide_ms: 0,
    limit: 100,
    curve: "SCurve",
    strength: 50,
    fade_in_ms: 0,
    fade_out_ms: 0,
    modulations: [],
    ...over,
  });
  const sine = device({}, { type: "Animation", shape: "Sine", steps: 0 });
  const saw = device(
    { id: 2, name: "Slow saw" },
    { type: "Animation", shape: "Sawtooth", steps: 0 },
  );
  const limit = device({ id: 3, name: "Cap" }, { type: "Effect", effect: "Limit" });
  const chain: Chain = { devices: [sine, saw, limit], macros: [] };

  // @req FR-462, FR-467
  it("gives every device an icon and the colour of its kind", () => {
    expect(browserLabel(sine)).toBe("Sine");
    expect(browserLabel(saw)).toBe("Saw");
    expect(browserLabel(limit)).toBe("Limit");
    expect(deviceIcon(limit)).toContain("M3 18l8-10h10");
    expect(deviceColour(sine)).toBe("#3fb8af");
    expect(deviceColour(limit)).toBe("#ff7a90");
  });

  // @req FR-473
  it("words a parameter with its unit", () => {
    const speed = parameters(sine).find((p) => p.param === "Speed");
    const depth = parameters(sine).find((p) => p.param === "Depth");
    if (!speed || !depth) throw new Error("parameters");
    expect(paramText(sine, speed, 2)).toBe("2 beats");
    expect(paramText(sine, depth, 40)).toBe("40 %");
  });

  // @req FR-483, FR-485
  it("offers the parameters of the other devices to the parameter picker", () => {
    const offered = pickDevices(chain, 2);
    expect(offered.map((d) => d.name)).toEqual(["Pulse", "Cap"]);
    expect(offered[0]?.params.map((p) => p.key)).toEqual([
      paramKey(1, "Speed"),
      paramKey(1, "Depth"),
      paramKey(1, "Spread"),
    ]);
    // Fade times are under "more" and are not offered.
    expect(offered.flatMap((d) => d.params.map((p) => p.label))).not.toContain("Fade in");
    // A macro may set the parameters of every device.
    expect(pickDevices(chain, null).map((d) => d.name)).toEqual(["Pulse", "Slow saw", "Cap"]);
  });
});

describe("Channels toolbar count (prototype board Channels)", () => {
  // @req FR-640
  it("counts the faders the Both/Groups/Fixtures switch shows", () => {
    expect(fadersShownCount("Both", 90, 25)).toBe(115);
    expect(fadersShownCount("Fixtures", 90, 25)).toBe(90);
    expect(fadersShownCount("Groups", 90, 25)).toBe(25);
  });
});

describe("Channels toolbar text and legend (US-345)", () => {
  // @req FR-640
  it("words the count beside the hand-set count, also with none", () => {
    expect(channelsCountText(115, 2)).toBe("115 faders shown · 2 set by hand");
    expect(channelsCountText(115, 1)).toContain("1 set by hand");
    expect(channelsCountText(40, 0)).toBe("40 faders shown · 0 set by hand");
  });

  // @req FR-640
  it("counts only channels set by hand and drops one on release", () => {
    const show = (set: number[]) =>
      ({
        universes: [{ universe: 1, set_channels: set }],
        by_hand: [],
        group_hand: [],
      }) as unknown as State;
    expect(handCount(show([3, 9]))).toBe(2);
    expect(handCount(show([3]))).toBe(1);
    expect(handCount(show([]))).toBe(0);
  });

  // @req FR-640
  it("explains the hand-set mark and the 16 mark", () => {
    expect(CHANNELS_LEGEND.hand).toBe("set by hand");
    expect(CHANNELS_LEGEND.wide).toBe("16-bit: one fader for coarse and fine");
  });
});

describe("Signal flow title, hint, headings and legend (US-346)", () => {
  const show = {
    fixtures: [{ id: 3, name: "Wash 1", address: 101 }],
    groups: [{ name: "Front", fixtures: [3] }],
  } as unknown as State;

  // @req FR-641
  it("names the fixture with its group and address, or the control", () => {
    expect(flowTitle(show, "fixture", 3, null)).toBe("Signal flow · Wash 1");
    expect(flowSubtitle(show, "fixture", 3)).toContain("Group Front · address 101");
    expect(flowTitle(show, "control", null, "Fader 1")).toBe("Signal flow · Fader 1");
  });

  // @req FR-641
  it("heads the five columns by fixture and by control", () => {
    expect(flowColumns("fixture")).toEqual([
      "SOURCES",
      "MIX",
      "PROCESSING",
      "MASTERS",
      "DMX OUTPUT",
    ]);
    expect(flowColumns("control")).toEqual([
      "THIS CONTROL",
      "MIX",
      "GROUP CHANNEL · PROCESSING",
      "MASTERS",
      "FIXTURE CHANNEL",
    ]);
  });

  // @req FR-641
  it("hints how to pick and what mute and solo do", () => {
    expect(flowHint("fixture")).toMatch(/^Pick a fixture/);
    expect(flowHint("fixture")).toContain("M mutes a fixture, S solos it");
    expect(flowHint("control")).toMatch(/^Pick a control/);
  });

  // @req FR-641
  it("has a legend of scene, control, animation, set by hand and processing", () => {
    expect(FLOW_LEGEND.map((l) => l.name)).toEqual([
      "Scene",
      "Control",
      "Animation",
      "By hand",
      "Processing",
    ]);
    expect(new Set(FLOW_LEGEND.map((l) => l.colour)).size).toBe(5);
  });
});

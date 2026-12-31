// The looks of the screens Channels and Signal flow as on the
// prototype boards (ADR-0093): chips, rules and icons.
import { describe, expect, it } from "vitest";
import {
  addressText,
  addressRange,
  channelLook,
  channelPaint,
  channelSource,
  faderLabel,
  fade,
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
  FLOW_DESCRIPTION,
  FLOW_LEGEND,
  flowSubtitle,
  kindColour,
} from "../src/lib/flowboard";
import type { ChannelsReport } from "../src/protocol/ChannelsReport";
import type { FlowChannel } from "../src/protocol/FlowChannel";
import type { State } from "../src/protocol/State";

function channel(over: Partial<FlowChannel> = {}): FlowChannel {
  return {
    attribute: "Red",
    rule: "Latest",
    sources: [],
    processing: null,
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
    expect(flowRule(channel({ rule: "Nothing" })).label).toBe("–");
  });

  // @req FR-374
  it("colours a source by its kind", () => {
    expect(kindColour("Scene")).toBe("var(--kind-scene)");
    expect(kindColour("Effect")).toBe("var(--kind-effect)");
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
          kind: "Control",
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
      ["Front warm", "→ Front · Warm", 57, true],
    ]);
    expect(flowSourceChips(channel(), null)[0]?.name).toBe("nothing sends");
    // By control: only that control, with who overruled it.
    const only = flowSourceChips(c, "Verse");
    expect(only).toHaveLength(1);
    expect(only[0]?.name).toBe("Scene Verse · overruled by Front warm");
  });

  // @req US-885, FR-1585
  it("lists processing steps and masters as chips", () => {
    const c = channel({
      processing: {
        group: "Front",
        channel: "Intensity",
        processing: { limit: 90, curve: "SCurve", strength: 50, smooth_ms: 0 },
      },
      masters: [
        { kind: "Muted" },
        {
          kind: "Input",
          input: { from: "Control", control: "Front dim" },
          name: "Front dim",
          percent: 70,
          target: { type: "Group", group: "Front" },
          off: null,
        },
        { kind: "GrandMaster", percent: 80 },
        { kind: "Blackout" },
      ],
    });
    expect(flowChain(c, false).map((d) => d.name)).toEqual(["Limit 90%", "Curve S-curve 50%"]);
    expect(flowChain(c, true)[0]?.name).toBe("direct");
    // The masters contain mute, connected inputs, grand master and blackout.
    expect(flowMasters(c).map((m) => m.name)).toEqual([
      "Muted",
      "Front dim 70%",
      "Grand master 80%",
      "Blackout",
    ]);
    expect(flowMasters(c)[1]?.fg).toBe("var(--warn-ink)");
  });

  // @req FR-377, NFR-044
  it("words the DMX output, 16 bit as a percentage", () => {
    expect(flowOutput(channel({ addresses: [22], dmx: [255] }))).toMatchObject({
      address: "U1 · 22",
      value: "100%",
      dmx: "255",
      meter: 100,
      wide: false,
      colour: "var(--attr-red)",
    });
    expect(
      flowOutput(channel({ attribute: "Pan", addresses: [73, 74], dmx: [128, 0] })),
    ).toMatchObject({
      address: "U1 · 73+74",
      value: "50%",
      wide: true,
    });
  });

  // @req FR-374, FR-378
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
    expect(channelPaint(red, 1).glow).toContain("color-mix(in srgb, var(--attr-red)");
    expect(channelPaint(red, 1).disc).toBe(fade("var(--attr-red)", 1));
    // The dimmer keeps its sun on a dark disc; a function that is not light is not tinted.
    expect(channelLook("Intensity", null).icon).not.toBeNull();
    expect(channelPaint(channelLook("Intensity", null), 1).disc).toBe("var(--surface-disc)");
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
        { address: 73, kind: "Effect", name: "Spot sweep", group: null },
        { address: 74, kind: "ByHand", name: "", group: "Spots" },
        { address: 75, kind: "Scene", name: "Warm", group: null },
      ],
    } as unknown as ChannelsReport;
    expect(channelSource(report, fader(), true)).toEqual({ text: "By hand", kind: "hand" });
    expect(channelSource(report, fader(), false)).toEqual({
      text: "Spot sweep",
      kind: "effect",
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
    expect(addressRange(1, 73, 84)).toBe("U1 · 73–84");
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
  // @req FR-640, US-893, FR-1595, US-898, FR-1612
  it("words the count beside the hand-set and group fader counts, also with none", () => {
    const words = channelsCountText as (
      shown: number,
      hand: number,
      groups: number,
      live?: number,
    ) => string;
    expect(words(115, 2, 3, 1)).toBe("115 faders shown · 2 set by hand · 3 group faders · 1 live");
    expect(words(115, 1, 1, 2)).toBe("115 faders shown · 1 set by hand · 1 group fader · 2 live");
    expect(words(40, 0, 0)).toBe("40 faders shown · 0 set by hand · 0 group faders · 0 live");
  });

  // @req FR-640, US-893, FR-1595, US-898, FR-1612
  it("counts only channels set by hand and drops one on release", () => {
    const show = (set: number[]) =>
      ({
        universes: [{ universe: 1, set_channels: set }],
        by_hand: [],
        // A group fader that sends is not set by hand.
        group_hand: [{ group: "Front", channel: "Red", level: 40 }],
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

describe("Signal flow description and legend", () => {
  // @req US-643, FR-1104
  it("describes each sub-view, with mute and solo by fixture", () => {
    expect(FLOW_DESCRIPTION.fixture).toContain("M on a fixture mutes its light, S solos it");
    expect(FLOW_DESCRIPTION.control).toMatch(/^Each card lists the output channels/);
  });

  // @req US-643, FR-1104
  it("has a legend of scene, control, effect, set by hand and processing", () => {
    expect(FLOW_LEGEND.map((l) => l.name)).toEqual([
      "Scene",
      "Control",
      "Effect",
      "By hand",
      "Processing",
    ]);
    expect(new Set(FLOW_LEGEND.map((l) => l.colour)).size).toBe(5);
  });
});

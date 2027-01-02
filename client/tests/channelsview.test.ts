import { describe, expect, it } from "vitest";
import {
  bandTitle,
  bands,
  channelKind,
  channelsWatchMessage,
  explain,
  faderMessages,
  faderValue,
  filterBands,
  fixtureColour,
  groupChannelText,
  groupStrips,
  handCount,
  isByHand,
  lowered,
  parseFilter,
  percent,
  properties,
  releaseAllMessages,
  releaseFixtureMessages,
  releaseMessages,
  setByHandMessages,
  sourceText,
  swatch,
  type Band,
  whyWatch,
  type Fader,
} from "../src/lib/channelsview";
import { propertyMessage } from "../src/lib/mixing";
import { GROUP_COLOURS, groupColour } from "../src/lib/setup";
import type { ChannelsReport } from "../src/protocol/ChannelsReport";
import type { FixtureState } from "../src/protocol/FixtureState";
import type { State } from "../src/protocol/State";

function fixture(
  id: number,
  name: string,
  type_name: string,
  address: number,
  channels: FixtureState["channels"],
  universe = 1,
): FixtureState {
  return {
    id,
    name,
    type_name,
    mode: "Standard",
    universe,
    address,
    channels,
    levels: {},
    invert_pan: false,
    invert_tilt: false,
    swap: false,
  };
}

/**
 * Universe 1: an RGB par with intensity at 1 (group "Front"), a moving head
 * with 16-bit pan at 10 (group "Spots"), two dimmers sharing 20; universe 2:
 * a dimmer at 1.
 */
function show(change: Partial<State> = {}): State {
  return {
    fixture_types: [
      {
        manufacturer: "Generic",
        name: "Head",
        version: null,
        modes: [
          {
            name: "Standard",
            channels: ["Intensity", "Pan", "Pan", "Tilt"],
            details: [
              { default: 0, fine_of: null, ranges: [] },
              { default: 0, fine_of: null, ranges: [] },
              { default: 0, fine_of: 1, ranges: [] },
              { default: 0, fine_of: null, ranges: [] },
            ],
          },
        ],
        source: { kind: "Created" },
        changed: false,
      },
    ],
    fixtures: [
      fixture(1, "Par 1", "RGB Par", 1, ["Intensity", "Red", "Green", "Blue"]),
      fixture(2, "Spot left", "Head", 10, ["Intensity", "Pan", "Pan", "Tilt"]),
      fixture(3, "Dimmer A", "Dimmer", 20, ["Intensity"]),
      fixture(4, "Dimmer B", "Dimmer", 20, ["Intensity"]),
      fixture(5, "Dimmer C", "Dimmer", 1, ["Intensity"], 2),
    ],
    universes: [
      { universe: 1, route: null, values: new Array<number>(512).fill(0), set_channels: [] },
      { universe: 2, route: null, values: new Array<number>(512).fill(0), set_channels: [] },
    ],
    scenes: [],
    groups: [
      { name: "Front", fixtures: [1] },
      { name: "Spots", fixtures: [2] },
      { name: "Elsewhere", fixtures: [5] },
    ],
    palettes: [],
    fallback: null,
    master_timeout_s: null,
    fallback_active: false,
    preparing_nodes: false,
    hang_output: "Hold",
    output_enabled: true,
    frame_rate: 40,
    sparse_send: false,
    blackout: false,
    frozen: false,
    located: [],
    layouts: [],
    grand_master: 100,
    ...change,
  };
}

function report(change: Partial<ChannelsReport> = {}): ChannelsReport {
  return {
    universe: 1,
    before: new Array<number>(512).fill(0),
    output: new Array<number>(512).fill(0),
    sources: [],
    ...change,
  };
}

function fixtureBand(list: Band[], name: string): Extract<Band, { kind: "fixtures" }> {
  const band = list.find((b) => b.kind === "fixtures" && b.fixtures.some((f) => f.name === name));
  if (!band || band.kind !== "fixtures") throw new Error(`no band for ${name}`);
  return band;
}

describe("bands of the Channels view", () => {
  // @req US-145, FR-330, FR-331
  it("puts the faders of each fixture under one band with name, type and range", () => {
    const list = bands(show(), 1, true);
    const par = fixtureBand(list, "Par 1");
    expect(par.first).toBe(1);
    expect(par.last).toBe(4);
    expect(par.faders.map((f) => f.addresses)).toEqual([[1], [2], [3], [4]]);
    expect(bandTitle(par)).toBe("Par 1 · RGB Par · 1–4");
    expect(par.colour).toBe(fixtureColour(show(), 1));
  });

  // @req US-145, FR-331
  it("colours a band by the fixture's first group and grey without a group", () => {
    const s = show();
    expect(fixtureColour(s, 1)).not.toBe(fixtureColour(s, 2));
    expect(fixtureColour(s, 3)).toBe("var(--muted)");
    expect(fixtureColour(s, 1)).toMatch(/^var\(--group-\d+\)$/);
  });

  // @req US-145, FR-331, FR-533
  it("gives a group the same colour as in Setup, from 12 colours by creation order (Q-296)", () => {
    const groups = Array.from({ length: 10 }, (_, i) => ({
      name: `G${i + 1}`,
      fixtures: i === 9 ? [1] : [],
    }));
    const s = show({ groups: groups as State["groups"] });
    expect(fixtureColour(s, 1)).toBe(groupColour(s, "G10"));
    expect(fixtureColour(s, 1)).toBe(GROUP_COLOURS[9]);
    expect(fixtureColour(show(), 2)).toBe(groupColour(show(), "Spots"));
  });

  // @req US-211, FR-560
  it("shows a raw channel as a plain 0 to 255 fader with the name from the file", () => {
    const base = show();
    const s = show({
      fixture_types: [
        ...base.fixture_types,
        {
          manufacturer: "",
          name: "Strobe par",
          version: null,
          modes: [
            {
              name: "Standard",
              channels: ["Intensity", "Raw:2", "Red"],
              details: [
                { default: 0, fine_of: null, ranges: [] },
                { default: 0, fine_of: null, ranges: [], name: "Strobe" },
                { default: 0, fine_of: null, ranges: [] },
              ],
            },
          ],
          source: { kind: "Created" },
          changed: false,
        },
      ],
      fixtures: [fixture(9, "Strobe 1", "Strobe par", 1, ["Intensity", "Raw:2", "Red"], 3)],
    });
    const band = fixtureBand(bands(s, 3, true), "Strobe 1");
    const raw = band.faders[1];
    if (!raw) throw new Error("no raw fader");
    expect(raw.addresses).toEqual([2]);
    expect(raw.max).toBe(255);
    expect(raw.name).toBe("Strobe");
    expect(channelKind(raw.attribute, raw.name).name).toBe("Strobe");
    expect(channelKind(raw.attribute, raw.name).light).toBeNull();
    expect(channelKind("Raw:2").name).toBe("Raw");
    expect(band.faders[2]?.addresses).toEqual([3]);
  });

  // @req US-145, FR-332
  it("shows fixtures that start at the same address once, marked as shared", () => {
    const list = bands(show(), 1, true);
    const shared = fixtureBand(list, "Dimmer A");
    expect(shared.shared).toBe(true);
    expect(shared.fixtures.map((f) => f.name)).toEqual(["Dimmer A", "Dimmer B"]);
    expect(shared.faders).toHaveLength(1);
    expect(bandTitle(shared)).toBe("Dimmer A, Dimmer B · Dimmer · 20 · shared");
    expect(list.filter((b) => b.kind === "fixtures")).toHaveLength(3);
  });

  // @req US-145, FR-334
  it("hides unused channels while 'Used only' is on and shows them as free blocks otherwise", () => {
    const used = bands(show(), 1, true);
    expect(used.every((b) => b.kind === "fixtures")).toBe(true);
    expect(used.flatMap((b) => b.faders.flatMap((f) => f.addresses))).toEqual([
      1, 2, 3, 4, 10, 11, 12, 13, 20,
    ]);

    const all = bands(show(), 1, false);
    const addresses = all.flatMap((b) => b.faders.flatMap((f) => f.addresses));
    expect(addresses).toHaveLength(512);
    expect(new Set(addresses).size).toBe(512);
    const free = all.filter((b) => b.kind === "free");
    expect(free.map((b) => [b.first, b.last])).toEqual([
      [5, 9],
      [14, 19],
      [21, 512],
    ]);
  });

  // @req US-145, FR-336
  it("joins a coarse and a fine channel into one 16-bit fader", () => {
    const head = fixtureBand(bands(show(), 1, true), "Spot left");
    expect(head.faders.map((f) => f.addresses)).toEqual([[10], [11, 12], [13]]);
    const pan = head.faders[1] as Fader;
    expect(pan.max).toBe(65535);
    expect(pan.attribute).toBe("Pan");
  });
});

describe("fader values", () => {
  const pan: Fader = { addresses: [11, 12], attribute: "Pan", max: 65535, fixtures: [2] };
  const red: Fader = { addresses: [2], attribute: "Red", max: 255, fixtures: [1] };

  // @req US-145, FR-330, FR-336
  it("reads 8-bit and 16-bit values and their percentages", () => {
    const values = new Array<number>(512).fill(0);
    values[1] = 128;
    values[10] = 128;
    values[11] = 0;
    expect(faderValue(values, red)).toBe(128);
    expect(faderValue(values, pan)).toBe(32768);
    expect(percent(255, 255)).toBe(100);
    expect(percent(128, 255)).toBe(50);
    expect(percent(32768, 65535)).toBe(50);
  });

  // @req US-145, FR-336, FR-339
  it("sets both channels of a 16-bit fader", () => {
    expect(faderMessages(1, pan, 32768)).toEqual([
      { type: "SetChannel", universe: 1, channel: 11, value: 128 },
      { type: "SetChannel", universe: 1, channel: 12, value: 0 },
    ]);
    expect(faderMessages(1, red, 300)).toEqual([
      { type: "SetChannel", universe: 1, channel: 2, value: 255 },
    ]);
  });

  // @req US-145, FR-330
  it("marks a fader while a master lowers its output", () => {
    const before = new Array<number>(512).fill(0);
    const output = new Array<number>(512).fill(0);
    before[1] = 200;
    output[1] = 100;
    expect(lowered(report({ before, output }), red)).toBe(true);
    output[1] = 200;
    expect(lowered(report({ before, output }), red)).toBe(false);
    expect(lowered(undefined, red)).toBe(false);
  });

  // @req US-145, FR-333
  it("shows the colour of red, green and blue scaled by the intensity", () => {
    const values = new Array<number>(512).fill(0);
    values[0] = 128;
    values[1] = 255;
    const par = fixtureBand(bands(show(), 1, true), "Par 1");
    expect(swatch(par, values)).toBe("rgb(128, 0, 0)");
    const dimmer = fixtureBand(bands(show(), 1, true), "Dimmer A");
    expect(swatch(dimmer, values)).toBeNull();
  });
});

describe("channel kinds", () => {
  // @req US-145, FR-335, NFR-043
  it("names every function and gives it a symbol or a light colour", () => {
    const all = [
      "Intensity",
      "Red",
      "Green",
      "Blue",
      "White",
      "Zoom",
      "Focus",
      "Iris",
      "Gobo",
      "Pan",
      "Tilt",
      "ColorWheel",
      "Prism",
    ] as const;
    for (const a of all) {
      const kind = channelKind(a);
      expect(kind.name.length).toBeGreaterThan(0);
      expect(kind.symbol.length).toBeGreaterThan(0);
    }
    expect(channelKind("Red")).toMatchObject({ name: "Red", light: "var(--attr-red)" });
    expect(channelKind("Pan").light).toBeNull();
    expect(channelKind("ColorWheel").name).toBe("Colour wheel");
    expect(channelKind("Amber")).toMatchObject({ name: "Amber" });
    expect(channelKind("UV").light).not.toBeNull();
    expect(channelKind("Strobe").light).toBeNull();
    expect(channelKind(null)).toMatchObject({ name: "Free" });
  });
});

describe("source labels", () => {
  const red: Fader = { addresses: [2], attribute: "Red", max: 255, fixtures: [1] };
  const intensity: Fader = { addresses: [1], attribute: "Intensity", max: 255, fixtures: [1] };

  // @req US-146, US-884, FR-338, FR-1584
  it("names the scene, effect or control, 'By hand', the group of a group fader, or nothing", () => {
    const r = report({
      sources: [
        { address: 1, kind: "Scene", name: "Look", group: null },
        { address: 2, kind: "ByHand", name: "", group: null },
        // What the server sends for a group fader (FR-1584).
        { address: 3, kind: "GroupFader", name: "", group: "Front", channel: "Red" } as never,
        { address: 4, kind: "Effect", name: "Chase", group: null },
      ],
    });
    expect(sourceText(r, intensity)).toBe("Look");
    expect(sourceText(r, red)).toBe("By hand");
    expect(sourceText(r, { ...red, addresses: [3] })).toBe("Front");
    expect(sourceText(r, { ...red, addresses: [4] })).toBe("Chase");
    expect(sourceText(r, { ...red, addresses: [5] })).toBe("");
    expect(sourceText(undefined, red)).toBe("");
  });

  // @req US-146, FR-337
  it("watches the universe of the view and stops", () => {
    expect(channelsWatchMessage(2)).toEqual({ type: "WatchChannels", universe: 2 });
    expect(channelsWatchMessage(null)).toEqual({ type: "WatchChannels", universe: null });
  });
});

describe("set by hand and release", () => {
  const pan: Fader = { addresses: [11, 12], attribute: "Pan", max: 65535, fixtures: [2] };
  const red: Fader = { addresses: [2], attribute: "Red", max: 255, fixtures: [1] };

  function handShow(): State {
    const s = show({
      by_hand: [{ fixture: 1, attribute: "Intensity" }],
      group_hand: [{ group: "Front", channel: "Red", level: 60 }],
    });
    const [one, two] = s.universes;
    if (one) one.set_channels = [2, 11, 12];
    if (two) two.set_channels = [1];
    return s;
  }

  // @req US-145, NFR-043, FR-339
  it("knows which faders are set by hand", () => {
    const s = handShow();
    expect(isByHand(s, 1, red)).toBe(true);
    expect(isByHand(s, 1, { ...red, addresses: [1], attribute: "Intensity" })).toBe(true);
    expect(isByHand(s, 1, { ...red, addresses: [3], attribute: "Green" })).toBe(false);
  });

  // @req US-147, FR-341
  it("releases one channel, both channels of a 16-bit fader", () => {
    expect(releaseMessages(1, red)).toEqual([{ type: "ReleaseChannel", universe: 1, channel: 2 }]);
    expect(releaseMessages(1, pan)).toEqual([
      { type: "ReleaseChannel", universe: 1, channel: 11 },
      { type: "ReleaseChannel", universe: 1, channel: 12 },
    ]);
  });

  // @req US-147, FR-342
  it("releases every channel of a fixture set by hand", () => {
    expect(releaseFixtureMessages(handShow(), 1)).toEqual([
      { type: "ReleaseChannel", universe: 1, channel: 2 },
      { type: "ReleaseByHand", fixtures: [1] },
    ]);
    expect(releaseFixtureMessages(handShow(), 2)).toEqual([
      { type: "ReleaseChannel", universe: 1, channel: 11 },
      { type: "ReleaseChannel", universe: 1, channel: 12 },
    ]);
    expect(releaseFixtureMessages(handShow(), 3)).toEqual([]);
  });

  // @req US-147, US-893, FR-1595
  it("releases everything set by hand and every group fader, and counts what is by hand", () => {
    const s = handShow();
    // Four DMX channels and one fixture channel; the group fader is not one.
    expect(handCount(s)).toBe(5);
    expect(releaseAllMessages(s)).toEqual([
      { type: "ReleaseChannel", universe: 1, channel: 2 },
      { type: "ReleaseChannel", universe: 1, channel: 11 },
      { type: "ReleaseChannel", universe: 1, channel: 12 },
      { type: "ReleaseChannel", universe: 2, channel: 1 },
      { type: "ReleaseByHand", fixtures: [1] },
      { type: "ReleaseGroupChannel", group: "Front", channel: "Red" },
    ]);
    expect(handCount(show())).toBe(0);
    expect(releaseAllMessages(show())).toEqual([]);
  });
});

describe("filter and group strips", () => {
  // @req US-148, FR-346
  it("reads numbers, ranges and lists as addresses and anything else as text", () => {
    expect(parseFilter("")).toEqual({ kind: "none" });
    expect(parseFilter(" 45 ")).toEqual({ kind: "addresses", addresses: new Set([45]) });
    expect(parseFilter("21-23")).toEqual({ kind: "addresses", addresses: new Set([21, 22, 23]) });
    expect(parseFilter("1, 5,9")).toEqual({ kind: "addresses", addresses: new Set([1, 5, 9]) });
    expect(parseFilter("spot")).toEqual({ kind: "text", text: "spot" });
    expect(parseFilter("Par 2")).toEqual({ kind: "text", text: "par 2" });
  });

  // @req US-148, FR-346
  it("keeps only the channels with these addresses or the fixtures that match", () => {
    const s = show();
    const all = bands(s, 1, false);
    const byAddress = filterBands(s, all, parseFilter("2-3, 100"));
    expect(byAddress.flatMap((b) => b.faders.flatMap((f) => f.addresses))).toEqual([2, 3, 100]);

    const byName = filterBands(s, all, parseFilter("SPOT"));
    expect(byName.map((b) => (b.kind === "fixtures" ? b.fixtures[0]?.name : "free"))).toEqual([
      "Spot left",
    ]);
    const byType = filterBands(s, all, parseFilter("dimmer"));
    expect(byType).toHaveLength(1);
    const byGroup = filterBands(s, all, parseFilter("front"));
    expect(byGroup.map((b) => (b.kind === "fixtures" ? b.fixtures[0]?.name : ""))).toEqual([
      "Par 1",
    ]);
    expect(filterBands(s, all, parseFilter(""))).toBe(all);
  });

  // @req US-148, FR-345, FR-344
  it("gives each group of the universe a strip with its group channels", () => {
    const s = show({
      group_channels: [
        {
          group: "Front",
          offered: [],
          channels: [
            {
              name: "Intensity",
              kind: "Automatic",
              changed: false,
              attribute: "Intensity",
              routes: [{ fixture: 1, attribute: "Intensity", scale: 100, invert: false }],
              processing: { limit: 100, curve: "Linear", strength: 0, smooth_ms: 0 },
            },
            {
              name: "Red",
              kind: "Automatic",
              changed: false,
              attribute: "Red",
              routes: [{ fixture: 1, attribute: null, scale: 100, invert: false }],
              processing: { limit: 100, curve: "Linear", strength: 0, smooth_ms: 0 },
            },
          ],
        },
      ],
      group_hand: [{ group: "Front", channel: "Intensity", level: 60 }],
    });
    const strips = groupStrips(s, 1, parseFilter(""));
    expect(strips.map((g) => g.group)).toEqual(["Front", "Spots"]);
    expect(strips[0]?.channels).toEqual([
      { name: "Intensity", attribute: "Intensity", level: 60, passes: 1 },
      { name: "Red", attribute: "Red", level: null, passes: 0 },
    ]);
    expect(groupChannelText(60)).toBe("60%");
    // @req US-893, FR-1593
    expect(groupChannelText(null)).toBe("not sending");
    expect(groupStrips(s, 1, parseFilter("spo")).map((g) => g.group)).toEqual(["Spots"]);
    expect(groupStrips(s, 1, parseFilter("1-4"))).toEqual([]);
  });
});

describe("Why this value?", () => {
  const intensity: Fader = { addresses: [1], attribute: "Intensity", max: 255, fixtures: [1] };

  // @req US-149, FR-347
  it("explains the sources, the winner, the rule, the masters and the DMX value", () => {
    const why = explain({
      attribute: "Intensity",
      rule: "Highest",
      sources: [
        {
          kind: "Scene",
          name: "Look",
          group: null,
          channel: null,
          sent: 80,
          level: 80,
          counts: true,
        },
        {
          kind: "Control",
          name: "Fader 1",
          group: "Front",
          channel: "Intensity",
          sent: 30,
          level: 30,
          counts: false,
        },
      ],
      processing: null,
      masters: [{ kind: "GrandMaster", percent: 50 }],
      level: 80,
      universe: 1,
      addresses: [1],
      dmx: [102],
    });
    expect(why.function).toBe("Intensity");
    expect(why.address).toBe("U1 · 1");
    expect(why.sources).toEqual([
      { text: "Look", value: "80%", dmx: "204", route: "direct", wins: true },
      { text: "Fader 1", value: "30%", dmx: "77", route: "via Front › Intensity", wins: false },
    ]);
    expect(why.rule).toBe("highest value");
    expect(why.masters).toEqual(["grand master 50%"]);
    expect(why.dmx).toBe("102");
  });

  // @req US-149, FR-348
  it("sets the channel by hand to the value it has before the masters", () => {
    const before = new Array<number>(512).fill(0);
    before[0] = 204;
    expect(setByHandMessages(1, intensity, report({ before }))).toEqual([
      { type: "SetChannel", universe: 1, channel: 1, value: 204 },
    ]);
  });

  // @req US-149, FR-347
  it("watches the fixture of the sheet in Signal flow", () => {
    expect(whyWatch(intensity)).toEqual({
      type: "WatchFlow",
      query: { Fixtures: { fixtures: [1] } },
    });
    expect(whyWatch({ ...intensity, fixtures: [] })).toEqual({ type: "WatchFlow", query: null });
  });
});

describe("property panel from the Channels view", () => {
  // @req US-150, FR-349
  it("offers intensity, colour and position where the fixture has them", () => {
    const s = show();
    expect(properties(s, 1)).toEqual({
      type: "RGB Par",
      address: "U1 · 1–4",
      attributes: ["Intensity", "Red", "Green", "Blue"],
    });
    expect(properties(s, 2)?.attributes).toEqual(["Intensity", "Pan", "Tilt"]);
    expect(properties(s, 99)).toBeUndefined();
  });

  // @req US-150, FR-349, FR-535
  it("sets a value of the fixture by hand", () => {
    expect(propertyMessage([1], "Intensity", 40)).toEqual({
      type: "SetByHand",
      fixtures: [1],
      attribute: "Intensity",
      level: 40,
    });
  });
});

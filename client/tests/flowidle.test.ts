// Signal flow: every connected input of a fixture channel and every channel
// connected to a control, in a stable order (FR-715, FR-716, Q-456).
import { describe, expect, it } from "vitest";
import type { SourceChip } from "../src/lib/flowboard";
import { controlRows, inputChips } from "../src/lib/flowidle";
import type { Chain } from "../src/protocol/Chain";
import type { Control } from "../src/protocol/Control";
import type { Device } from "../src/protocol/Device";
import type { EffectInstance } from "../src/protocol/EffectInstance";
import type { EffectTarget } from "../src/protocol/EffectTarget";
import type { FlowChannel } from "../src/protocol/FlowChannel";
import type { FlowSource } from "../src/protocol/FlowSource";
import type { State } from "../src/protocol/State";
import { show } from "./fixtures/show";

function channel(over: Partial<FlowChannel> = {}): FlowChannel {
  return {
    attribute: "Intensity",
    rule: "Highest",
    sources: [],
    processing: null,
    modifiers: [],
    masters: [],
    level: 0,
    universe: 1,
    addresses: [1],
    dmx: [0],
    ...over,
  };
}

const source = (
  kind: FlowSource["kind"],
  name: string,
  over: Partial<FlowSource> = {},
): FlowSource => ({
  kind,
  name,
  group: null,
  channel: null,
  sent: 50,
  level: 50,
  counts: false,
  ...over,
});

const faderTo = (name: string, targets: Control["targets"]): Control => ({
  name,
  kind: "Fader",
  x: 1,
  y: 1,
  w: 1,
  h: 3,
  behaviour: "Attribute",
  attribute: "Intensity",
  targets,
});

const groupChannels = {
  group_channels: [
    {
      group: "Pars",
      offered: [],
      channels: [
        {
          name: "Intensity",
          label: "Dimmer",
          kind: "Automatic",
          changed: false,
          attribute: "Intensity",
          routes: [{ fixture: 1, attribute: "Intensity", scale: 100, invert: false }],
          processing: { limit: 100, curve: "Linear", strength: 0, smooth_ms: 0 },
        },
      ],
    },
  ],
} as unknown as Partial<State>;

function withControls(controls: Control[], patch: Partial<State> = {}): State {
  return show({
    layouts: [{ name: "Desk", columns: 8, rows: 6, pages: [{ name: "Show", controls }] }],
    ...patch,
  });
}

const device = (acts_on: Device["acts_on"], over: Partial<Device> = {}): Device =>
  ({
    id: 1,
    name: "Pulse",
    on: true,
    kind: { type: "Animation", shape: "Sine", steps: 4 },
    acts_on,
    layer: "Absolute",
    ...over,
  }) as unknown as Device;

const verse = {
  name: "Verse",
  fade_ms: 0,
  values: [{ fixture: 1, attribute: "Intensity" as const, level: 40 }],
};

const names = (chips: SourceChip[]) => chips.map((c) => c.name);

describe("connected inputs of a fixture channel", () => {
  // @req US-420, FR-715
  it("lists set by hand and a scene that holds the channel, greyed while they send nothing", () => {
    const s = show({
      scenes: [
        verse,
        { name: "Other", fade_ms: 0, values: [{ fixture: 2, attribute: "Intensity", level: 40 }] },
      ],
    });
    const chips = inputChips(s, 1, channel());
    expect(chips.map((c) => [c.name, c.idle, c.winner])).toEqual([
      ["Set by hand", true, false],
      ["Scene Verse", true, false],
    ]);
  });

  // @req US-420, FR-715
  it("lists a control linked directly, through a group or through a group channel", () => {
    const s = withControls(
      [
        faderTo("Direct", [{ type: "Fixture", fixture: 1 }]),
        faderTo("ByGroup", [{ type: "Group", name: "Pars" }]),
        faderTo("ByChannel", [{ type: "GroupChannel", group: "Pars", channel: "Intensity" }]),
        faderTo("Elsewhere", [{ type: "Group", name: "Spots" }]),
      ],
      groupChannels,
    );
    const chips = inputChips(s, 1, channel());
    expect(names(chips)).toEqual([
      "Set by hand",
      "ByChannel",
      "ByGroup",
      "Direct",
      "Group channel Pars · Dimmer",
    ]);
    expect(chips[1]?.via).toBe("→ Pars · Dimmer");
  });

  // @req US-420, FR-715
  it("keeps every entry in its place when inputs start and stop sending", () => {
    const s = withControls(
      [
        faderTo("Zulu", [{ type: "Fixture", fixture: 1 }]),
        faderTo("Alpha", [{ type: "GroupChannel", group: "Pars", channel: "Intensity" }]),
      ],
      {
        ...groupChannels,
        scenes: [verse],
        animations: [
          {
            name: "Wave",
            target: { Fixtures: [1] },
            pattern: { type: "Shape", shape: "Sine", attribute: "Intensity" },
          },
        ] as unknown as State["animations"],
      },
    );
    const order = [
      "Set by hand",
      "Scene Verse",
      "Alpha",
      "Zulu",
      "Group channel Pars · Dimmer",
      "Wave",
    ];
    const quiet = inputChips(s, 1, channel());
    expect(names(quiet)).toEqual(order);
    expect(quiet.every((c) => c.idle)).toBe(true);
    const busy = inputChips(
      s,
      1,
      channel({
        sources: [
          source("Animation", "Wave"),
          source("Control", "Alpha", { group: "Pars", channel: "Intensity", counts: true }),
        ],
      }),
    );
    expect(names(busy)).toEqual(order);
    expect(busy.map((c) => c.idle ?? false)).toEqual([true, true, false, true, false, false]);
    expect(busy[2]?.via).toBe("→ Pars · Dimmer");
    expect(busy[4]?.winner).toBe(true);
  });

  // @req US-420, FR-715
  it("lists a sending source that the show does not name within its kind", () => {
    const s = withControls([faderTo("Zulu", [{ type: "Fixture", fixture: 1 }])], {
      scenes: [verse],
    });
    const chips = inputChips(s, 1, channel({ sources: [source("Control", "Master")] }));
    expect(names(chips)).toEqual(["Set by hand", "Scene Verse", "Master", "Zulu"]);
  });

  // @req US-420, FR-715
  it("lists a Session clip and a device, and marks them when they act", () => {
    const chain: Chain = {
      devices: [device([{ type: "GroupChannel", channel: "Intensity" }])],
      macros: [],
    };
    const s = show({
      ...groupChannels,
      scenes: [
        {
          name: "Chorus",
          fade_ms: 0,
          values: [],
          clips: {
            Pars: {
              type: "Clip",
              length_beats: 4,
              script: { formula: "x", last_valid: "x", attribute: "Intensity", layer: "Absolute" },
            },
          },
        },
      ],
      session: {
        quantise: "Bar",
        beat: 0,
        at_ms: 0,
        columns: [{ name: "Pars", group: true, playing: null, started_beat: null, queued: null }],
        chains: { Pars: chain },
      },
    } as unknown as Partial<State>);
    const quiet = inputChips(s, 1, channel()).slice(-2);
    expect(quiet.map((c) => [c.name, c.idle])).toEqual([
      ["Clip Chorus · Pars", true],
      ["Device Pulse · Pars", true],
    ]);
    const acting = inputChips(s, 1, channel({ modifiers: ["Pulse"] })).slice(-2);
    expect(acting.map((c) => [c.name, c.idle ?? false])).toEqual([
      ["Clip Chorus · Pars", true],
      ["Device Pulse · Pars", false],
    ]);
  });
});

describe("effect instances among the inputs of a fixture channel", () => {
  const instance = (
    name: string,
    group: string,
    outputs: Record<string, EffectTarget>,
  ): EffectInstance => ({ name, definition: "Chase", group, outputs });

  // @req US-509, FR-815
  it("lists the instances whose outputs drive the channel as their own kind, greyed while idle", () => {
    const s = show({
      ...groupChannels,
      scenes: [verse],
      effects: {
        instances: [
          instance("Zulu", "Pars", { Level: { to: "Attribute", attribute: "Intensity" } }),
          instance("Alpha", "Pars", { Dim: { to: "Channel", channel: "Intensity" } }),
          instance("Red only", "Pars", { Red: { to: "Attribute", attribute: "Red" } }),
          instance("Spots", "Spots", { Level: { to: "Attribute", attribute: "Intensity" } }),
        ],
      },
      animations: [
        {
          name: "Wave",
          target: { Fixtures: [1] },
          pattern: { type: "Shape", shape: "Sine", attribute: "Intensity" },
        },
      ] as unknown as State["animations"],
    });
    const order = [
      "Set by hand",
      "Scene Verse",
      "Group channel Pars · Dimmer",
      "Alpha",
      "Zulu",
      "Wave",
    ];
    const quiet = inputChips(s, 1, channel());
    expect(names(quiet)).toEqual(order);
    expect(quiet.every((c) => c.idle)).toBe(true);
    const busy = inputChips(
      s,
      1,
      channel({
        sources: [source("Effect", "Zulu", { group: "Pars", channel: "Intensity", counts: true })],
      }),
    );
    expect(names(busy)).toEqual(order);
    expect(busy.map((c) => c.idle ?? false)).toEqual([true, true, false, true, false, true]);
  });

  // @req US-509, FR-815
  it("lists a sending instance that the show does not name among the instances", () => {
    const s = show({ scenes: [verse] });
    const chips = inputChips(s, 1, channel({ sources: [source("Effect", "Gone")] }));
    expect(names(chips)).toEqual(["Set by hand", "Scene Verse", "Gone"]);
    expect(chips[2]?.idle).toBeUndefined();
  });
});

describe("channels connected to a control or an animation", () => {
  const flows = (sources: FlowSource[] = []) => [
    {
      fixture: 1,
      name: "Par 1",
      channels: [channel({ attribute: "Red" }), channel({ sources })],
    },
    { fixture: 2, name: "Par 2", channels: [channel()] },
    { fixture: 9, name: "Elsewhere", channels: [channel()] },
  ];

  // @req US-421, FR-716
  it("lists every channel of a control in patch order, greyed while it sends nothing", () => {
    const s = withControls([faderTo("Level", [{ type: "Group", name: "Pars" }])]);
    const rows = controlRows(s, flows([source("Control", "Level")]), "Level");
    expect(rows.map((r) => [r.fixture, r.channel.attribute, r.idle])).toEqual([
      [1, "Intensity", false],
      [2, "Intensity", true],
    ]);
    expect(rows[1]?.chips.map((c) => [c.name, c.idle])).toEqual([["Level", true]]);
  });

  // @req US-421, FR-716
  it("lists the channels of a running animation, also the ones it only modifies", () => {
    const s = show({
      animations: [
        {
          name: "Wave",
          target: { Group: "Pars" },
          pattern: { type: "Shape", shape: "Sine", attribute: "Intensity" },
          layer: "Relative",
        },
      ] as unknown as State["animations"],
    });
    const fixtures = flows();
    fixtures[0]?.channels.splice(1, 1, channel({ modifiers: ["Wave"] }));
    const rows = controlRows(s, fixtures, "Wave");
    expect(rows.map((r) => [r.fixture, r.idle])).toEqual([
      [1, false],
      [2, true],
    ]);
  });

  // @req US-421, FR-716
  it("lists nothing for a control that is connected to no channel", () => {
    const s = withControls([faderTo("Nowhere", [{ type: "Group", name: "Gone" }])]);
    expect(controlRows(s, flows(), "Nowhere")).toEqual([]);
  });
});

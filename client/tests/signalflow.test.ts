// Signal flow with effect instances: the inputs of a fixture channel and the
// channels of a control or an instance (FR-839, FR-840, ADR-0110).
import { describe, expect, it } from "vitest";
import { flowColumns, flowSubtitle } from "../src/lib/flowboard";
import { controlRows, inputChips } from "../src/lib/flowidle";
import { flowSources } from "../src/lib/mixing";
import type { Control } from "../src/protocol/Control";
import type { EffectDefinition } from "../src/protocol/EffectDefinition";
import type { EffectInstance } from "../src/protocol/EffectInstance";
import type { FlowChannel } from "../src/protocol/FlowChannel";
import type { FlowSource } from "../src/protocol/FlowSource";
import type { State } from "../src/protocol/State";
import { fixture, show } from "./fixtures/show";

function channel(over: Partial<FlowChannel> = {}): FlowChannel {
  return {
    attribute: "Intensity",
    rule: "Highest",
    sources: [],
    processing: null,
    masters: [],
    level: 0,
    universe: 1,
    addresses: [1],
    dmx: [0],
    ...over,
  };
}

const source = (kind: FlowSource["kind"], name: string): FlowSource => ({
  kind,
  name,
  group: null,
  channel: null,
  sent: 50,
  level: 50,
  counts: false,
});

const control = (name: string, over: Partial<Control>): Control => ({
  name,
  kind: "Fader",
  x: 1,
  y: 1,
  w: 1,
  h: 3,
  behaviour: "Attribute",
  attribute: "Intensity",
  ...over,
});

const definition = (name: string, before: boolean): EffectDefinition => ({
  name,
  inputs: before ? [{ name: "In", kind: { type: "Switch" }, default: 0, builtin: "Before" }] : [],
  outputs: [{ name: "Level", lane: "Level" }],
});

const instance = (name: string, def = "Chase"): EffectInstance => ({
  name,
  definition: def,
  targets: [{ type: "Group", group: "Pars" }],
  channels: { Level: [{ channels: [{ to: "Attribute", attribute: "Intensity" }] }] },
});

function state(
  controls: Control[],
  instances: EffectInstance[],
  patch: Partial<State> = {},
): State {
  return show({
    layouts: [{ name: "Desk", columns: 8, rows: 6, pages: [{ name: "Show", controls }] }],
    effects: {
      definitions: [definition("Chase", false), definition("Dim", true)],
      instances,
    },
    ...patch,
  });
}

const flows = (sources: FlowSource[] = []) =>
  [1, 2].map((id) => ({
    fixture: id,
    name: `Par ${id}`,
    channels: [channel({ attribute: "Red" }), channel({ sources })],
  }));

describe("inputs of a fixture channel", () => {
  const groupChannels = [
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
        },
      ],
    },
  ] as unknown as State["group_channels"];
  const s = state(
    [
      control("Zulu", { targets: [{ type: "Fixture", fixture: 1 }] }),
      control("Aaa value", {
        behaviour: "ChannelValue",
        targets: [{ type: "GroupChannel", group: "Pars", channel: "Intensity" }],
      }),
    ],
    [instance("Abe", "Dim"), instance("Beta"), instance("Zed")],
    {
      group_channels: groupChannels,
      scenes: [
        {
          name: "Verse",
          fade_ms: 0,
          values: [{ fixture: 1, attribute: "Intensity", level: 40 }],
        },
      ],
    },
  );
  const order = [
    "Set by hand",
    "Scene Verse",
    "Zulu",
    "Channel value (Aaa value)",
    "Group channel Pars · Dimmer",
    "Beta",
    "Zed",
    "Abe",
  ];

  // @req US-608, FR-839
  it("lists them by kind, the channel value after the controls, greyed while idle", () => {
    const chips = inputChips(s, 1, channel());
    expect(chips.map((c) => c.name)).toEqual(order);
    expect(chips.every((c) => c.idle)).toBe(true);
  });

  // @req US-608, FR-839
  it("marks the instances that read the value before them as after the mix", () => {
    const busy = inputChips(
      s,
      1,
      channel({ sources: [source("Effect", "Abe"), source("Effect", "Zed")] }),
    );
    expect(busy.map((c) => c.name)).toEqual(order);
    expect(busy.filter((c) => c.afterMix).map((c) => [c.name, c.idle ?? false])).toEqual([
      ["Abe", false],
    ]);
  });
});

describe("channels of a control or an effect instance", () => {
  // @req US-609, FR-840
  it("offers every instance to pick, also one named like a control", () => {
    const s = state(
      [control("Beta", { targets: [{ type: "Fixture", fixture: 1 }] })],
      [instance("Beta"), instance("Zed")],
    );
    expect(flowSources(s)).toEqual([
      { kind: "control", name: "Beta" },
      { kind: "effect", name: "Beta" },
      { kind: "effect", name: "Zed" },
    ]);
  });

  // @req US-609, FR-840
  it("lists every channel of an idle instance, greyed", () => {
    const rows = controlRows(state([], [instance("Zed")]), flows(), "Zed", "effect");
    expect(rows.map((r) => [r.fixture, r.channel.attribute, r.idle])).toEqual([
      [1, "Intensity", true],
      [2, "Intensity", true],
    ]);
    expect(rows[0]?.chips.map((c) => [c.name, c.idle])).toEqual([["Zed", true]]);
  });

  // @req US-609, FR-840
  it("keeps a control and an instance of the same name apart", () => {
    const s = state(
      [control("Zed", { targets: [{ type: "Fixture", fixture: 1 }] })],
      [instance("Zed")],
    );
    const sent = flows([source("Effect", "Zed")]);
    const own = controlRows(s, sent, "Zed", "control");
    expect(own.map((r) => [r.fixture, r.idle])).toEqual([[1, true]]);
    const effect = controlRows(s, sent, "Zed", "effect");
    expect(effect.map((r) => [r.fixture, r.idle])).toEqual([
      [1, false],
      [2, false],
    ]);
  });

  // @req US-609, FR-840
  it("lists the rows in patch order, whatever order the fixtures were added in", () => {
    const s = state([], [instance("Zed")]);
    s.fixtures = [fixture(1, "Par 1", ["Intensity"], 20), fixture(2, "Par 2", ["Intensity"], 1)];
    const rows = controlRows(s, flows(), "Zed", "effect");
    expect(rows.map((r) => r.fixture)).toEqual([2, 1]);
  });

  // @req US-609, FR-840
  it("lists the channels of an instance that a button starts, with its value", () => {
    const s = state(
      [control("Go", { kind: "Button", targets: [{ type: "Effect", name: "Zed" }] })],
      [instance("Zed")],
    );
    expect(controlRows(s, flows(), "Go").map((r) => [r.fixture, r.idle])).toEqual([
      [1, true],
      [2, true],
    ]);
    const rows = controlRows(s, flows([source("Effect", "Zed")]), "Go");
    expect(rows.map((r) => [r.idle, r.chips[0]?.name])).toEqual([
      [false, "Zed"],
      [false, "Zed"],
    ]);
  });

  // @req US-609, FR-840
  it("lists nothing for an instance that drives no channel", () => {
    const s = state([], [{ ...instance("Off"), channels: { Level: [{ channels: [] }] } }]);
    expect(controlRows(s, flows(), "Off", "effect")).toEqual([]);
  });

  // @req US-609, FR-840
  it("words the rows of an instance as those of an effect", () => {
    expect(flowColumns("control", "effect")[0]).toBe("THIS EFFECT");
    expect(flowSubtitle(state([], []), "control", null, "effect")).toContain(
      "this effect instance",
    );
  });

  const fed = () =>
    state(
      [control("Hit", { kind: "Button", behaviour: "Flash", targets: [] })],
      [{ ...instance("Zed"), inputs: { Gate: { from: "Control", control: "Hit" } } }],
    );

  // @req US-609, FR-840, FR-846
  it("offers a button that only feeds an input and lists the instance's channels", () => {
    const s = fed();
    expect(flowSources(s)).toContainEqual({ kind: "control", name: "Hit" });
    const quiet = controlRows(s, flows(), "Hit");
    expect(quiet.map((r) => [r.fixture, r.channel.attribute, r.idle])).toEqual([
      [1, "Intensity", true],
      [2, "Intensity", true],
    ]);
    expect(quiet[0]?.chips.map((c) => [c.name, c.idle])).toEqual([["Hit", true]]);
    const rows = controlRows(s, flows([source("Effect", "Zed")]), "Hit");
    expect(rows.map((r) => [r.idle, r.chips[0]?.name])).toEqual([
      [false, "Zed"],
      [false, "Zed"],
    ]);
  });

  // @req US-609, FR-840, FR-846
  it("lists a button that feeds an instance among the inputs of its channels", () => {
    const s = fed();
    const idle = inputChips(s, 1, channel());
    expect(idle.map((c) => [c.name, c.idle])).toEqual([
      ["Set by hand", true],
      ["Hit", true],
      ["Zed", true],
    ]);
    const busy = inputChips(s, 1, channel({ sources: [source("Effect", "Zed")] }));
    const hit = busy.find((c) => c.name === "Hit");
    expect([hit?.idle ?? false, hit?.noValue]).toEqual([false, true]);
    expect(inputChips(s, 1, channel({ attribute: "Red" })).map((c) => c.name)).toEqual([
      "Set by hand",
    ]);
  });
});

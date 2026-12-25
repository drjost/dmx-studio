// Signal flow of a fixture: sources that are not sending (FR-700, Q-450).
import { describe, expect, it } from "vitest";
import { flowSourceChips } from "../src/lib/flowboard";
import { idleSourceChips } from "../src/lib/flowidle";
import type { Chain } from "../src/protocol/Chain";
import type { Control } from "../src/protocol/Control";
import type { Device } from "../src/protocol/Device";
import type { FlowChannel } from "../src/protocol/FlowChannel";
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

describe("idle sources of a fixture channel", () => {
  // @req FR-700
  it("lists a scene that holds the channel but is not recalled", () => {
    const s = show({
      scenes: [
        { name: "Verse", fade_ms: 0, values: [{ fixture: 1, attribute: "Intensity", level: 40 }] },
        { name: "Other", fade_ms: 0, values: [{ fixture: 2, attribute: "Intensity", level: 40 }] },
      ],
    });
    const chips = idleSourceChips(s, 1, channel());
    expect(chips.map((c) => [c.name, c.idle, c.winner])).toEqual([["Scene Verse", true, false]]);
  });

  // @req FR-700
  it("does not list a source that already sends", () => {
    const s = show({
      scenes: [
        { name: "Verse", fade_ms: 0, values: [{ fixture: 1, attribute: "Intensity", level: 40 }] },
      ],
    });
    const sending = channel({
      sources: [
        {
          kind: "Fader",
          name: "Verse",
          group: null,
          channel: null,
          sent: 50,
          level: 50,
          counts: true,
        },
      ],
    });
    expect(idleSourceChips(s, 1, sending)).toEqual([]);
  });

  // @req FR-700
  it("lists a control linked directly, through a group or through a group channel", () => {
    const s = withControls(
      [
        faderTo("Direct", [{ type: "Fixture", fixture: 1 }]),
        faderTo("ByGroup", [{ type: "Group", name: "Pars" }]),
        faderTo("ByChannel", [{ type: "GroupChannel", group: "Pars", channel: "Intensity" }]),
        faderTo("Elsewhere", [{ type: "Group", name: "Spots" }]),
      ],
      {
        group_channels: [
          {
            group: "Pars",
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
            ],
          },
        ],
      } as Partial<State>,
    );
    const names = idleSourceChips(s, 1, channel()).map((c) => c.name);
    expect(names).toEqual(["Direct", "ByGroup", "ByChannel"]);
    const via = idleSourceChips(s, 1, channel()).map((c) => c.via);
    expect(via[2]).toBe("→ Pars · Intensity");
  });

  // @req FR-700
  it("lists a Session clip and a device that are not playing", () => {
    const chain: Chain = {
      devices: [device([{ type: "GroupChannel", channel: "Intensity" }])],
      macros: [],
    };
    const s = show({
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
      group_channels: [
        {
          group: "Pars",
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
          ],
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
    const names = idleSourceChips(s, 1, channel()).map((c) => c.name);
    expect(names).toContain("Clip Chorus · Pars");
    expect(names).toContain("Device Pulse · Pars");
  });

  // @req FR-700
  it("leaves a playing clip out and puts the idle chips below the active ones", () => {
    const s = show({
      scenes: [
        {
          name: "Chorus",
          fade_ms: 0,
          values: [{ fixture: 1, attribute: "Intensity", level: 10 }],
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
        columns: [{ name: "Pars", group: true, playing: "Chorus", started_beat: 0, queued: null }],
      },
    } as unknown as Partial<State>);
    const names = idleSourceChips(s, 1, channel()).map((c) => c.name);
    expect(names).not.toContain("Clip Chorus · Pars");
    // The active chips are untouched and never idle.
    const active = channel({
      sources: [
        {
          kind: "Control",
          name: "Fader 1",
          group: null,
          channel: null,
          sent: 70,
          level: 70,
          counts: true,
        },
      ],
    });
    const chips = flowSourceChips(active, null);
    expect(chips.map((c) => [c.name, c.winner, c.idle ?? false])).toEqual([
      ["Fader 1", true, false],
    ]);
  });
});

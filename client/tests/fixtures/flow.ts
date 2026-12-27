// A small show and its Signal flow report for the tests of the view By fixture.
import type { Attribute } from "../../src/protocol/Attribute";
import type { Control } from "../../src/protocol/Control";
import type { FlowChannel } from "../../src/protocol/FlowChannel";
import type { FlowReport } from "../../src/protocol/FlowReport";
import type { FlowSource } from "../../src/protocol/FlowSource";
import type { State } from "../../src/protocol/State";
import { fixture, show as base } from "./show";

export function source(
  name: string,
  state: NonNullable<FlowSource["state"]>,
  level: number,
  over: Partial<FlowSource> = {},
): FlowSource {
  return {
    kind: "Control",
    name,
    group: null,
    channel: null,
    sent: level,
    level,
    counts: state === "Counts",
    key: { kind: "Control", name },
    state,
    ...over,
  };
}

const viaFront = (channel: string) => ({
  group: "Front wash",
  channel,
  key: { kind: "Control" as const, name: "Fader 1", group: "Front wash", channel },
});

export function channel(
  attribute: Attribute,
  address: number,
  level: number,
  sources: FlowSource[],
  over: Partial<FlowChannel> = {},
): FlowChannel {
  const intensity = attribute === "Intensity";
  return {
    attribute,
    rule: intensity ? "Highest" : "Latest",
    mix_rule: intensity ? "Highest" : "Latest",
    default_rule: true,
    channel_type: intensity ? "Intensity" : "Colour",
    sources,
    processing: null,
    masters: [],
    level,
    universe: 1,
    addresses: [address],
    dmx: [Math.round(level * 2.55)],
    ...over,
  };
}

const scenes = (latest: string, state: "Counts" | "Older", level: number) =>
  source(latest, state, level, { kind: "Scene", key: { kind: "Scenes" } });

export const PARTS: Attribute[] = ["Intensity", "Red"];

export function flowShow(patch: Partial<State> = {}): State {
  const par = (id: number, name: string, address: number) => ({
    ...fixture(id, name, PARTS, address),
    type_name: "LED PAR RGBW",
  });
  const fader = (name: string): Control => ({ name, kind: "Fader", x: 1, y: 1, w: 1, h: 3 });
  return base({
    fixtures: [
      par(1, "Wash 1", 21),
      par(2, "Wash 2", 41),
      { ...fixture(3, "Hazer", ["Intensity"], 101), type_name: "Hazer" },
    ],
    groups: [{ name: "Front wash", fixtures: [1, 2] }],
    scenes: [],
    layouts: [
      { name: "Live", pages: [{ name: "Page 1", controls: [fader("Fader 1")] }] },
    ] as State["layouts"],
    mix_defaults: {
      intensity: "Highest",
      colour: "Latest",
      position: "Latest",
      beam: "Latest",
      other: "Latest",
    },
    ...patch,
  });
}

/** Wash 1 to Hazer; the keywords of the tests are in Wash 2 and the Hazer. */
export function flowReport(): FlowReport {
  return {
    query: { Fixtures: { fixtures: [1, 2, 3] } },
    fixtures: [
      {
        fixture: 1,
        name: "Wash 1",
        channels: [channel("Intensity", 21, 0, []), channel("Red", 22, 0, [])],
      },
      {
        fixture: 2,
        name: "Wash 2",
        channels: [
          channel("Intensity", 41, 80, [
            source("Fader 1", "Counts", 80, { ...viaFront("Dimmer"), sent: 90 }),
            source("Fader 9", "Lower", 30),
          ]),
          channel("Red", 42, 100, [
            scenes("Warm look", "Counts", 100),
            source("Breathe", "NotSending", 0, {
              kind: "Effect",
              key: { kind: "Effect", name: "Breathe" },
            }),
          ]),
        ],
      },
      {
        fixture: 3,
        name: "Hazer",
        channels: [
          channel("Intensity", 101, 20, [
            source("", "Counts", 20, { kind: "ByHand", key: undefined }),
            source("Fader 42", "ByHandWins", 70, { counts: false }),
          ]),
        ],
      },
    ],
  };
}

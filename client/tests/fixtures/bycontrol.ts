// A show and its Signal flow report for the tests of the view By control: the
// fader "Fader 1" reaches three pars through a group channel, "Fader 9" one of
// them directly.
import type { Control } from "../../src/protocol/Control";
import type { FixtureFlow } from "../../src/protocol/FixtureFlow";
import type { FlowChannel } from "../../src/protocol/FlowChannel";
import type { FlowSource } from "../../src/protocol/FlowSource";
import type { RowKind } from "../../src/protocol/RowKind";
import type { State } from "../../src/protocol/State";
import { fixture, show } from "./show";

export function row(
  kind: FlowSource["kind"],
  name: string,
  state: NonNullable<FlowSource["state"]>,
  level = 0,
  over: Partial<FlowSource> = {},
): FlowSource {
  const rows: Partial<Record<FlowSource["kind"], RowKind>> = {
    Scene: "Scenes",
    Programmer: "Scenes",
    Fader: "Fader",
    Control: "Control",
    Effect: "Effect",
  };
  const key = rows[kind] ? { key: { kind: rows[kind], name } } : {};
  return {
    kind,
    name,
    group: null,
    channel: null,
    sent: level,
    level,
    counts: state === "Counts",
    state,
    ...key,
    ...over,
  };
}

export const via = { group: "Front", channel: "Intensity" };

export function channel(sources: FlowSource[], over: Partial<FlowChannel> = {}): FlowChannel {
  return {
    attribute: "Intensity",
    rule: "Highest",
    mix_rule: "Highest",
    sources,
    processing: null,
    masters: [],
    level: 0,
    universe: 1,
    addresses: [1],
    dmx: [0],
    ...over,
  };
}

const fader = (
  name: string,
  targets: Control["targets"],
  over: Partial<Control> = {},
): Control => ({
  name,
  kind: "Fader",
  x: 1,
  y: 1,
  w: 1,
  h: 3,
  behaviour: "Attribute",
  attribute: "Intensity",
  targets,
  ...over,
});

export function desk(patch: Partial<State> = {}): State {
  return show({
    fixtures: [
      fixture(1, "Wash 1", ["Intensity", "Red"], 21),
      fixture(2, "Wash 2", ["Intensity", "Red"], 41),
      fixture(3, "Wash 3", ["Intensity", "Red"], 61),
    ],
    groups: [{ name: "Front", fixtures: [1, 2, 3] }],
    layouts: [
      {
        name: "Desk",
        columns: 8,
        rows: 6,
        pages: [
          {
            name: "Live page 1",
            controls: [
              fader("Fader 1", [{ type: "GroupChannel", group: "Front", channel: "Intensity" }]),
              fader("Fader 9", [{ type: "Fixture", fixture: 2 }]),
              fader("Unused", []),
            ],
          },
        ],
      },
    ],
    scenes: [
      {
        name: "Warm",
        fade_ms: 0,
        values: [{ fixture: 1, attribute: "Intensity", level: 80 }],
        clips: { Looks: {} as never },
      },
    ],
    control_levels: [{ control: "Fader 1", level: 80 }],
    ...patch,
  });
}

/** Wash 2: Fader 9 wins at 95 %; Wash 3 is set by hand; Wash 1 is Fader 1's alone. */
export function flows(): FixtureFlow[] {
  const red = (address: number) =>
    channel([], { attribute: "Red", rule: "Nothing", addresses: [address], level: null });
  return [
    {
      fixture: 1,
      name: "Wash 1",
      channels: [
        channel(
          [row("Control", "Fader 1", "Counts", 80, via), row("Fader", "Warm", "NotSending")],
          {
            addresses: [21],
            dmx: [204],
          },
        ),
        red(22),
      ],
    },
    {
      fixture: 2,
      name: "Wash 2",
      channels: [
        channel(
          [row("Control", "Fader 9", "Counts", 95), row("Control", "Fader 1", "Lower", 80, via)],
          { addresses: [41], dmx: [242] },
        ),
        red(42),
      ],
    },
    {
      fixture: 3,
      name: "Wash 3",
      channels: [
        channel(
          [row("ByHand", "", "Counts", 20), row("Control", "Fader 1", "ByHandWins", 80, via)],
          {
            rule: "ByHand",
            addresses: [61],
            dmx: [51],
          },
        ),
        red(62),
      ],
    },
  ];
}

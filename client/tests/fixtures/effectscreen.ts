// Washes and pars with two definitions, for the tests of the effects screen.
import type { EffectDefinition } from "../../src/protocol/EffectDefinition";
import type { EffectInstance } from "../../src/protocol/EffectInstance";
import type { State } from "../../src/protocol/State";
import { fixture, show } from "./show";

export const chase: EffectDefinition = {
  name: "Chase",
  inputs: [
    { name: "Speed", kind: { type: "Dmx8" }, default: 100 },
    { name: "Width", kind: { type: "Dmx8" }, default: 0 },
    { name: "On", kind: { type: "Switch" }, default: 0 },
    {
      name: "Fixture",
      kind: { type: "Number", low: 0, high: 255 },
      default: 0,
      builtin: "Fixture",
    },
  ],
  steps: [{ id: 1, kind: "Spread", writes: [{ lane: "Intensity", new: true }] }],
  outputs: [
    { name: "Intensity", lane: "Intensity" },
    { name: "Red", lane: "Speed" },
  ],
};
export const flat: EffectDefinition = {
  name: "Flat",
  inputs: [{ name: "Speed", kind: { type: "Dmx8" }, default: 0 }],
  outputs: [{ name: "Intensity", lane: "Speed" }],
};

export const wash = { type: "Group", group: "Wash" } as const;
export const front = { type: "Group", group: "Front" } as const;
export const single = (id: number) => ({ type: "Fixture", fixture: id }) as const;
export const level = { type: "GroupChannel", group: "Wash", channel: "Level" } as const;

/** Washes 1 to 4, a front group of pars 5 and 6 and Wash 1, and two more pars. */
export function state(instances: EffectInstance[] = [], patch: Partial<State> = {}): State {
  const names = ["Wash 1", "Wash 2", "Wash 3", "Wash 4", "PAR 1", "PAR 2", "PAR 3", "Blinder"];
  return show({
    fixtures: names.map((name, k) =>
      fixture(k + 1, name, name === "Blinder" ? ["Intensity"] : ["Intensity", "Red"], k * 4 + 1),
    ),
    groups: [
      { name: "Wash", fixtures: [1, 2, 3, 4] },
      { name: "Front", fixtures: [5, 6, 1] },
    ],
    group_channels: [
      {
        group: "Wash",
        offered: [],
        channels: [
          {
            name: "Level",
            kind: "Own",
            attribute: null,
            changed: false,
            processing: {},
            routes: [{ fixture: 7, attribute: "Red", scale: 100, invert: false }],
          },
        ],
      },
    ] as never,
    effects: { definitions: [chase, flat], instances },
    per_fixture_outputs: { Chase: ["Intensity"] },
    ...patch,
  });
}

export const make = (patch: Partial<EffectInstance> = {}): EffectInstance => ({
  name: "Wash chase",
  definition: "Chase",
  targets: [wash, single(5)],
  order: [1, 2, 5, 3, 4],
  ...patch,
});

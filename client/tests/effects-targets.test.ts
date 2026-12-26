// The targets of an instance and the channels of its lanes as the client
// reads and writes them (US-625).
import { describe, expect, it } from "vitest";
import { newInstance, outputOf, targetsText, withOutput } from "../src/lib/effects";
import { instanceChannels } from "../src/lib/mixing";
import type { EffectDefinition } from "../src/protocol/EffectDefinition";
import type { EffectInstance } from "../src/protocol/EffectInstance";
import { at, show } from "./fixtures/show";

const definition: EffectDefinition = {
  name: "Chase",
  inputs: [],
  outputs: [
    { name: "intensity", lane: "A" },
    { name: "Warm", lane: "B" },
  ],
};

const state = () =>
  show({
    effects: { definitions: [definition] },
    groups: [{ name: "Pars", fixtures: [2, 1], channels: [{ name: "Warm" }] as never }],
    group_channels: [
      {
        group: "Pars",
        offered: [],
        channels: [
          {
            name: "Warm",
            routes: [{ fixture: 1, attribute: "Red", scale: 100, invert: false }],
          },
        ],
      },
    ] as never,
  });

const fixtureOf = (id: number) =>
  at(
    state().fixtures.filter((f) => f.id === id),
    0,
  );
const channels = (i: EffectInstance, id: number) => instanceChannels(state(), i, fixtureOf(id));
const warm = { to: "Channel", channel: "Warm" } as const;

describe("a new instance", () => {
  // @req FR-960, FR-962
  it("targets its group and drives the channels and group channels of its lane names", () => {
    const made = newInstance(state(), definition, "Pars");
    expect(made.targets).toEqual([
      { type: "Group", group: "Pars" },
      { type: "GroupChannel", group: "Pars", channel: "Warm" },
    ]);
    expect(outputOf(state(), made, "intensity")).toEqual({
      to: "Attribute",
      attribute: "Intensity",
    });
    expect(outputOf(state(), made, "Warm")).toEqual(warm);
    expect(channels(made, 1)).toEqual(["Intensity", "Red"]);
  });
});

describe("the channels of a lane", () => {
  const one = (targets: EffectInstance["targets"]): EffectInstance => ({
    name: "A",
    definition: "Chase",
    targets,
  });

  // @req FR-962, FR-963
  it("are those of the fixture, else of its group, else of all, else of the same name", () => {
    const group = { type: "Group", group: "Pars" } as const;
    const base = one([group]);
    expect(channels(base, 1)).toEqual(["Intensity"]);
    const set: EffectInstance = {
      ...base,
      channels: {
        intensity: [
          { channels: [] },
          { for: group, channels: [{ to: "Attribute", attribute: "Red" }] },
          { for: { type: "Fixture", fixture: 2 }, channels: [] },
        ],
      },
    };
    expect(channels(set, 1)).toEqual(["Red"]);
    expect(channels(set, 2)).toEqual([]);
    expect(channels(set, 3)).toEqual([]);
  });

  // @req FR-963
  it("sets one output of the dialog for all targets and takes a group channel as a target", () => {
    const base = newInstance(state(), definition, "Pars");
    const none = withOutput(state(), base, "Warm", undefined);
    expect(none.targets).toEqual([{ type: "Group", group: "Pars" }]);
    expect(outputOf(state(), none, "Warm")).toBeUndefined();
    const again = withOutput(state(), none, "Warm", warm);
    expect(outputOf(state(), again, "Warm")).toEqual(warm);
    const red = withOutput(state(), again, "intensity", { to: "Attribute", attribute: "Red" });
    expect(channels(red, 1)).toEqual(["Red"]);
  });

  // @req FR-960
  it("names the targets of an instance", () => {
    const i = one([
      { type: "Group", group: "Pars" },
      { type: "Fixture", fixture: 3 },
      { type: "GroupChannel", group: "Pars", channel: "Warm" },
    ]);
    expect(targetsText(state(), i)).toBe("Pars, Spot 1, Pars › Warm");
  });
});

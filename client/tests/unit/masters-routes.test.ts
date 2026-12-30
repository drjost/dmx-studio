// Sources of a channel that a route of a group channel or a definition decides
// (US-894), and where a control is a master (US-895).
import { describe, expect, it } from "vitest";
import { masterChoices, masterFixtures } from "../../src/lib/masters";
import type { State } from "../../src/protocol/State";
import { must } from "../fixtures/dom";
import { fixture, show } from "../fixtures/show";

const desk = (patch: Record<string, unknown>): State =>
  show({
    fixtures: [
      fixture(1, "PAR 1", ["Intensity", "Red"], 1),
      fixture(2, "Dimmer", ["Intensity"], 3),
    ],
    groups: [{ name: "PARs", fixtures: [1, 2] }],
    ...patch,
  } as unknown as Partial<State>);

const pulse = (inputs: object[] = []) => ({
  definitions: [{ name: "Pulse", inputs, outputs: [{ name: "Red", lane: "Level" }] }],
  instances: [{ name: "Slow", definition: "Pulse", targets: [{ type: "Group", group: "PARs" }] }],
});
const reason = (state: State, attribute: "Intensity" | "Red") =>
  must(masterChoices(state, 1, attribute).find((c) => c.label === "Slow · Red")).disabled;

describe("an effect output as a source", () => {
  // @req FR-1596
  it("is one of the channel its group channel is routed to", () => {
    const state = desk({
      effects: pulse(),
      group_channels: [
        {
          group: "PARs",
          channels: [
            {
              name: "Red",
              kind: "Automatic",
              attribute: "Red",
              routes: [
                { fixture: 1, attribute: "Intensity" },
                { fixture: 2, attribute: null },
              ],
            },
          ],
        },
      ],
    });
    expect(reason(state, "Intensity")).toMatch(/source/);
    expect(reason(state, "Red")).toBeUndefined();
  });

  // @req FR-1596
  it("is none where the effect acts on the mixed value", () => {
    const before = [{ name: "Before", kind: "Level", default: 0, builtin: "Before" }];
    expect(reason(desk({ effects: pulse() }), "Red")).toMatch(/source/);
    expect(reason(desk({ effects: pulse(before) }), "Red")).toBeUndefined();
  });
});

describe("the fixtures of a master", () => {
  // @req FR-1601
  it("are those with the channel, once each", () => {
    const input = { from: "Control", control: "Dim" };
    const state = desk({
      masters: [
        { input, target: { type: "Group", group: "PARs" }, attribute: "Red" },
        { input, target: { type: "Fixture", fixture: 1 }, attribute: "Red" },
      ],
    });
    expect([...masterFixtures(state, "Dim")]).toEqual([[1, ["× master · Red"]]]);
  });
});

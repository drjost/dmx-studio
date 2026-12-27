import { describe, expect, it } from "vitest";
import { faderMessage } from "../src/lib/controlpages";
import { deleteGroupQuestion, groupUsers, selectGroup } from "../src/lib/groups";
import type { Control } from "../src/protocol/Control";
import type { EffectInstance } from "../src/protocol/EffectInstance";
import type { Group } from "../src/protocol/Group";
import type { Layout } from "../src/protocol/Layout";
import type { State } from "../src/protocol/State";

const groups: Group[] = [
  { name: "Back", fixtures: [5, 6] },
  { name: "Front", fixtures: [3, 1, 2] },
];

function instance(name: string, group: string): EffectInstance {
  return { name, definition: "Ramp", targets: [{ type: "Group", group }] };
}

/** A fader on the intensity of the group "Front". */
const frontFader: Control = {
  name: "Front fader",
  kind: "Fader",
  x: 1,
  y: 1,
  w: 1,
  h: 4,
  link: { type: "Attribute", attribute: "Intensity", group: "Front" },
};

/** A layout with the fader on "Front" and a button on a scene. */
const layouts: Layout[] = [
  {
    name: "Tablet",
    columns: 8,
    rows: 6,
    pages: [
      {
        name: "Show",
        controls: [
          frontFader,
          {
            name: "Warm wash",
            kind: "Button",
            x: 2,
            y: 1,
            w: 1,
            h: 1,
            link: { type: "Scene", name: "Warm wash" },
          },
        ],
      },
    ],
  },
];

const show = { scenes: [], groups } as unknown as State;

describe("groups", () => {
  // @req US-024, FR-052
  it("selects the fixtures of a group in the order of the group", () => {
    expect(selectGroup(groups, "Front")).toEqual([3, 1, 2]);
  });

  // @req US-024, FR-056
  it("names the controls and effect instances that use a group", () => {
    const instances = [instance("Rainbow", "Front"), instance("Chase", "Back")];

    expect(groupUsers("Front", layouts, instances)).toEqual(["Front fader", "Rainbow"]);
  });

  // @req FR-998
  it("names an effect instance whose input reads a channel of the group", () => {
    const reading: EffectInstance = {
      ...instance("Chase", "Back"),
      inputs: { Speed: { from: "GroupChannel", group: "Front", channel: "Intensity" } },
    };

    expect(groupUsers("Front", [], [reading])).toEqual(["Chase"]);
  });

  // @req US-024, FR-056
  it("asks before deleting a group in use and names its users, but not for an unused group", () => {
    const instances = [instance("Rainbow", "Front")];

    const question = deleteGroupQuestion("Front", layouts, instances);

    expect(question).toContain("Front fader");
    expect(question).toContain("Rainbow");
    expect(deleteGroupQuestion("Back", layouts, instances)).toBeNull();
  });

  // @req US-025, FR-054, FR-360, FR-378
  it("sends a fader linked to a group for the group, so the engine reaches its current fixtures", () => {
    const message = {
      type: "SetGroup",
      group: "Front",
      attribute: "Intensity",
      level: 40,
      source: "Front fader",
    };

    expect(faderMessage(frontFader, show, [], 40)).toEqual(message);
    expect(faderMessage(frontFader, show, [5, 6], 40)).toEqual(message);
  });
});

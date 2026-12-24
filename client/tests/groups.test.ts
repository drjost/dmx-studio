import { describe, expect, it } from "vitest";
import type { Animation } from "../src/lib/animations";
import { faderMessage } from "../src/lib/controlpages";
import { deleteGroupQuestion, groupUsers, selectGroup } from "../src/lib/groups";
import type { Control } from "../src/protocol/Control";
import type { Group } from "../src/protocol/Group";
import type { Layout } from "../src/protocol/Layout";
import type { State } from "../src/protocol/State";

const groups: Group[] = [
  { name: "Back", fixtures: [5, 6] },
  { name: "Front", fixtures: [3, 1, 2] },
];

function animation(name: string, group: string): Animation {
  return {
    id: 1,
    name,
    group,
    kind: "colour",
    shape: "steps",
    steps: [],
    size: 100,
    cycle: 2,
    spread: 0,
    order: "forward",
    mode: "absolute",
    fadeIn: 0,
    fadeOut: 0,
    running: false,
  };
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
  it("names the controls and animations that use a group", () => {
    const animations = [animation("Rainbow", "Front"), animation("Chase", "Back")];

    expect(groupUsers("Front", layouts, animations)).toEqual(["Front fader", "Rainbow"]);
  });

  // @req US-024, FR-056
  it("asks before deleting a group in use and names its users, but not for an unused group", () => {
    const animations = [animation("Rainbow", "Front")];

    const question = deleteGroupQuestion("Front", layouts, animations);

    expect(question).toContain("Front fader");
    expect(question).toContain("Rainbow");
    expect(deleteGroupQuestion("Back", layouts, animations)).toBeNull();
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

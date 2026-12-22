import { describe, expect, it } from "vitest";
import type { Animation } from "../src/lib/animations";
import { deleteGroupQuestion, groupUsers, renameGroupUses, selectGroup } from "../src/lib/groups";
import type { Layout } from "../src/lib/layouts";
import type { Group } from "../src/protocol/Group";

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

/** A layout with a fader on "Front" and a button that is not linked. */
const layouts: Layout[] = [
  {
    name: "Tablet",
    columns: 8,
    pages: [
      {
        name: "Show",
        controls: [
          { name: "Front fader", x: 1, y: 1, w: 1, h: 4, group: "Front" },
          { name: "Warm wash", x: 2, y: 1, w: 1, h: 1 },
        ],
      },
    ],
  },
];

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

  // @req FR-055
  it("renames a group wherever a control or an animation uses it", () => {
    const animations = [animation("Rainbow", "Front"), animation("Chase", "Back")];

    const renamed = renameGroupUses("Front", "Front wash", layouts, animations);

    const controls = renamed.layouts.flatMap((l) => l.pages).flatMap((p) => p.controls);
    expect(controls.map((c) => c.group)).toEqual(["Front wash", undefined]);
    expect(renamed.animations.map((a) => a.group)).toEqual(["Front wash", "Back"]);
  });
});

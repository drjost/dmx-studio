import { describe, expect, it } from "vitest";
import { deleteGroupQuestion } from "../src/lib/groups";
import { paletteDeletion } from "../src/lib/palettes";
import { fixtureUsers, removeQuestion } from "../src/lib/setup";
import type { Control } from "../src/protocol/Control";
import { show } from "./fixtures/show";

const control = (label: string): Control => ({
  name: "Internal fader",
  label,
  kind: "Button",
  x: 1,
  y: 1,
  w: 1,
  h: 1,
  targets: [
    { type: "MasterPalette", palette: "Brand", change: { fade: false, fade_ms: 0 } },
    { type: "Group", name: "Pars" },
  ],
  link: { type: "Flash", target: { type: "Fixtures", fixtures: [1] } },
});

const withControl = (label: string) => {
  const c = control(label);
  const state = show({
    layouts: [{ name: "Desk", columns: 8, rows: 6, pages: [{ name: "Show", controls: [c] }] }],
    master_palette: undefined,
    scenes: [
      { name: "Internal scene", fade_ms: 0, values: [{ fixture: 1, attribute: "Red", level: 20 }] },
    ],
  });
  return state;
};

describe("deletion questions name Live controls", () => {
  // @req FR-396, FR-948
  it("uses the label in a palette question and sends the internal palette name", () => {
    const deleted = paletteDeletion(withControl("Front wash"), "Brand");
    expect(deleted.question).toBe("Palette “Brand” is used by the control “Front wash”.");
    expect(deleted.message).toEqual({ type: "DeletePalette", name: "Brand", confirmed: true });
  });

  // @req FR-396, FR-056
  it("uses the label for a group user while the group key stays in the question", () => {
    const state = withControl("Front wash");
    expect(deleteGroupQuestion("Pars", state.layouts, [])).toBe(
      "Group “Pars” is used by Front wash. Delete it anyway?",
    );
  });

  // @req FR-396, FR-534
  it("uses the label for a fixture user and leaves the scene name alone", () => {
    const state = withControl("Front wash");
    expect(fixtureUsers(state, [1])).toEqual(["scene Internal scene", "control Front wash"]);
    expect(removeQuestion(state, [1])).toBe(
      "Par 1 is used by scene Internal scene, control Front wash. Delete anyway?",
    );
  });

  // @req FR-396, FR-948, FR-056, FR-534
  it("falls back to the internal control name when the label is blank", () => {
    const state = withControl("   ");
    expect(paletteDeletion(state, "Brand").question).toContain("Internal fader");
    expect(deleteGroupQuestion("Pars", state.layouts, [])).toContain("Internal fader");
    expect(removeQuestion(state, [1])).toContain("control Internal fader");
  });
});

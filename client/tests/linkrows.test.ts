import { describe, expect, it } from "vitest";
import { levelMessages, rememberedLevel, travelOf } from "../src/lib/controls";
import { sentLayout, shownLayout } from "../src/lib/linkrows";
import type { Control } from "../src/protocol/Control";
import type { Layout } from "../src/protocol/Layout";
import type { State } from "../src/protocol/State";

const fader: Control = {
  name: "F",
  kind: "Fader",
  x: 1,
  y: 1,
  w: 1,
  h: 3,
  rows: [
    { target: { type: "Group", name: "Front" }, drive: { to: "Attribute", attribute: "Red" } },
    {
      target: { type: "Group", name: "Front" },
      drive: { to: "Attribute", attribute: "Blue" },
      send: 50,
    },
  ],
};

const layout = (control: Control): Layout => ({
  name: "Desk",
  columns: 8,
  rows: 6,
  pages: [{ name: "Show", controls: [control] }],
});

const control = (from: Layout): Control => {
  const found = from.pages[0]?.controls[0];
  if (!found) throw new Error("no control");
  return found;
};

describe("link rows in the panel of before them", () => {
  // @req FR-1224, FR-1228
  it("keeps every row when the panel edits something else", () => {
    const shown = control(shownLayout(layout(fader)));
    expect(shown.targets).toEqual([{ type: "Group", name: "Front" }]);
    const sent = control(sentLayout(layout({ ...shown, label: "Magenta" })));
    expect(sent).toEqual({ ...fader, label: "Magenta", targets: [] });
  });

  // @req FR-1226
  it("drops the rows of a removed target and leaves a new one to the server", () => {
    const shown = control(shownLayout(layout(fader)));
    const other = { type: "Group", name: "Back" } as const;
    const sent = control(sentLayout(layout({ ...shown, targets: [other] })));
    expect(sent.rows).toEqual([]);
    expect(sent.targets).toEqual([other]);
  });

  // @req FR-1228, FR-1231
  it("leaves it to the server what a fader with rows sends", () => {
    const show = {} as State;
    expect(levelMessages(fader, show, [], 40)).toEqual([]);
    const speed = control(
      shownLayout(
        layout({
          ...fader,
          rows: [{ target: { type: "Effect", name: "Wave" }, drive: { to: "Speed" } }],
        }),
      ),
    );
    expect(travelOf(speed)).toBe(100);
    expect(rememberedLevel(speed, show)).toBe(50);
  });
});

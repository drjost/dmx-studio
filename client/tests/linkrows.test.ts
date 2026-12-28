import { describe, expect, it } from "vitest";
import { sentLayout, shownLayout } from "../src/lib/linkrows";
import type { Control } from "../src/protocol/Control";
import type { Layout } from "../src/protocol/Layout";

const mixer: Control = {
  name: "M",
  kind: "ColourMixer",
  x: 1,
  y: 1,
  w: 3,
  h: 2,
  rows: [
    {
      target: { type: "Group", name: "Front" },
      drive: { to: "Output", output: "Red", attribute: "Red" },
    },
    {
      target: { type: "Group", name: "Front" },
      drive: { to: "Output", output: "Blue", attribute: "Blue" },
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

describe("link rows of pads and mixers in the panel of before them", () => {
  // @req FR-1224, FR-1239
  it("keeps every row when the panel edits something else", () => {
    const shown = control(shownLayout(layout(mixer)));
    expect(shown.targets).toEqual([{ type: "Group", name: "Front" }]);
    const sent = control(sentLayout(layout({ ...shown, label: "Magenta" })));
    expect(sent).toEqual({ ...mixer, label: "Magenta", targets: [] });
  });

  // @req FR-1226
  it("drops the rows of a removed target and leaves a new one to the server", () => {
    const shown = control(shownLayout(layout(mixer)));
    const other = { type: "Group", name: "Back" } as const;
    const sent = control(sentLayout(layout({ ...shown, targets: [other] })));
    expect(sent.rows).toEqual([]);
    expect(sent.targets).toEqual([other]);
  });

  // @req FR-1220
  it("leaves faders and knobs as they are: their panel shows the rows", () => {
    const fader: Control = { ...mixer, kind: "Fader" };
    expect(control(shownLayout(layout(fader)))).toEqual(fader);
    expect(control(sentLayout(layout(fader)))).toEqual(fader);
  });
});

// The output rows of XY pads and colour mixers, the targets of positions and
// colour pickers and the sliders under the colour wheel (FR-1227, FR-1234,
// FR-1239 to FR-1245, ADR-0136).
import { flushSync, mount, unmount } from "svelte";
import { afterEach, describe, expect, it } from "vitest";
import ControlProperties from "../src/components/ControlProperties.svelte";
import LiveControl from "../src/components/LiveControl.svelte";
import { mixerMessages, pickerMessages, pickerPartMessages, xyMessages } from "../src/lib/controls";
import { reaches } from "../src/lib/linking";
import { applyRows, nextDrive, rowChoices, rowLines } from "../src/lib/linkpanel";
import { dropItem, targetsOf } from "../src/lib/pages";
import { cardMinHeight } from "../src/lib/phone";
import type { ClientMessage } from "../src/protocol/ClientMessage";
import type { Control } from "../src/protocol/Control";
import type { Layout } from "../src/protocol/Layout";
import type { LinkRow } from "../src/protocol/LinkRow";
import type { RowOutput } from "../src/protocol/RowOutput";
import { at, show as baseShow } from "./fixtures/show";
import { liveProps } from "./fixtures/props.svelte";

const pars = { type: "Group", name: "Pars" } as const;
const spots = { type: "Group", name: "Spots" } as const;

const pair = (
  target: LinkRow["target"],
  output: RowOutput,
  attribute: "Pan" | "Tilt" | "Red" | "White" | "UV",
  send?: number,
): LinkRow => ({
  target,
  drive: { to: "Output", output, attribute },
  ...(send === undefined ? {} : { send }),
});

const control = (kind: Control["kind"], extra: Partial<Control> = {}): Control => ({
  name: "C",
  kind,
  x: 1,
  y: 1,
  w: 2,
  h: 2,
  ...extra,
});

const mixer = (rows: LinkRow[], extra: Partial<Control> = {}) =>
  control("ColourMixer", { w: 3, rows, ...extra });

const layoutOf = (c: Control): Layout => ({
  name: "Desk",
  columns: 8,
  rows: 6,
  pages: [{ name: "Show", controls: [c] }],
});

const show = () => baseShow({});

describe("the rows of an XY pad and a colour mixer", () => {
  // @req US-696, FR-1239, FR-1241
  it("offers the attributes of the target for the output of the row and duplicates it", () => {
    const c = mixer([pair(pars, "Red", "Red")]);
    const texts = rowChoices(show(), c, at(c.rows, 0)).map((x) => x.text);
    expect(texts).toEqual(["Intensity", "Red", "Green", "Blue", "White · 1 of 2"]);
    expect(nextDrive(show(), c, at(c.rows, 0))).toEqual({
      to: "Output",
      output: "Red",
      attribute: "Green",
    });
    expect(rowLines(show(), c)).toEqual(["Pars · R → Red · 100 %"]);
  });

  // @req US-696, FR-1239
  it("counts the targets of its rows as its targets and keeps the rows on a drop", () => {
    const c = mixer([pair(pars, "Red", "Red")]);
    expect(targetsOf(c)).toEqual([pars]);
    const edit = dropItem(layoutOf(c), 0, 1, 1, { type: "Group", name: "Spots" });
    const next = at(at(edit.layout.pages, 0).controls, 0);
    expect(next.rows).toEqual(c.rows);
    expect(next.targets).toEqual([spots]);
  });

  // @req US-694, US-696, FR-1236, FR-1240
  it("keeps the rows of ticked targets on Apply and leaves new ones to the server", () => {
    const c = mixer([pair(pars, "Red", "Red", 40)]);
    expect(applyRows(c, "fixtures", [pars, spots])).toMatchObject({
      rows: c.rows,
      targets: [spots],
    });
    expect(applyRows(c, "fixtures", [spots]).rows).toEqual([]);
  });

  // @req US-691, FR-1227, FR-1229
  it("gives each channel the send amount of its row, lime and CMY of a mixer beside them", () => {
    const c = mixer([pair(pars, "Red", "Red", 40)]);
    const found = reaches(c, show(), []);
    expect(found[0]?.channels.map((x) => [x.function, x.send])).toEqual([["Red", 40]]);
  });

  // @req US-696, FR-403, FR-1239
  it("sends the outputs for the rows of a pad", () => {
    const pad = control("PositionPad", { rows: [pair(spots, "X", "Pan")] });
    expect(xyMessages(pad, show(), [], 20, 70)).toEqual([
      {
        type: "SetControlOutputs",
        control: "C",
        outputs: [
          { output: "X", level: 20 },
          { output: "Y", level: 70 },
        ],
      },
    ]);
  });

  // @req US-696, FR-407, FR-1239
  it("sends the parts of a mixer for its rows, else to the selected fixtures", () => {
    const c = mixer([pair(pars, "Red", "Red")], { mixer: "Rgbw" });
    expect(mixerMessages(c, show(), [], { Red: 255, White: 51 })).toEqual([
      {
        type: "SetControlOutputs",
        control: "C",
        outputs: [
          { output: "Red", level: 100 },
          { output: "Green", level: 0 },
          { output: "Blue", level: 0 },
          { output: "White", level: 20 },
        ],
      },
    ]);
    const loose = mixerMessages(mixer([]), show(), [1], { Red: 255 });
    expect(loose.every((m) => m.type === "Set")).toBe(true);
    expect(loose.length).toBeGreaterThan(0);
  });
});

describe("a colour picker with white, amber and UV", () => {
  const picker = control("ColourPicker", {
    mixer: "RgbawUv",
    targets: [pars],
    rows: [pair(pars, "White", "White"), pair(pars, "Uv", "UV", 50)],
  });

  // @req US-697, FR-1244, FR-1245
  it("feeds the rows of a slider, and the selection where no fixtures are linked", () => {
    expect(pickerPartMessages(picker, show(), [], "UV", 255)).toEqual([
      { type: "SetControlOutputs", control: "C", outputs: [{ output: "Uv", level: 100 }] },
    ]);
    // Its row was removed.
    expect(pickerPartMessages(picker, show(), [], "Amber", 255)).toEqual([]);
    const loose = control("ColourPicker", { mixer: "Rgbw" });
    expect(pickerPartMessages(loose, show(), [1, 2], "White", 255)).toEqual([
      { type: "Set", fixtures: [2], attribute: "White", level: 100 },
    ]);
  });

  // @req US-697, FR-1244
  it("leaves a part with a slider out of what the wheel mixes", () => {
    const amber = show();
    at(amber.fixtures, 0).channels.push("Amber", "UV");
    const loose = control("ColourPicker", {});
    const attributes = (c: Control) =>
      pickerMessages(c, amber, [1], 30, 100).map((m) => (m.type === "Set" ? m.attribute : ""));
    expect(attributes(loose)).toContain("Amber");
    expect(attributes({ ...loose, mixer: "RgbawUv" })).toEqual(["Red", "Green", "Blue"]);
  });

  // @req US-697, FR-1244, NFR-020
  it("needs more rows on the phone for its sliders", () => {
    expect(cardMinHeight(control("ColourPicker"))).toBe(3);
    expect(cardMinHeight(picker)).toBeGreaterThan(3);
  });
});

describe("the Link panel and the Live card", () => {
  let mounted: ReturnType<typeof mount> | undefined;
  afterEach(async () => {
    if (mounted) await unmount(mounted);
    mounted = undefined;
    document.body.innerHTML = "";
  });

  function panel(c: Control) {
    const sent: ClientMessage[] = [];
    const edits: Layout[] = [];
    const layout = layoutOf(c);
    const props = liveProps({
      layout,
      page: 0,
      index: 0,
      show: baseShow({ layouts: [layout] }),
      selection: [],
      send: (m: ClientMessage) => sent.push(m),
      onedit: (edit: { layout: Layout }) => edits.push(edit.layout),
      oncopy: () => undefined,
      onclose: () => undefined,
    });
    mounted = mount(ControlProperties, { target: document.body, props });
    flushSync();
    return { sent, edits };
  }

  const all = (label: string) => document.querySelectorAll(`[aria-label="${label}"]`);
  const found = <T extends Element>(label: string): T => {
    const e = all(label)[0];
    if (!e) throw new Error(`no ${label}`);
    return e as T;
  };
  const change = (label: string, value: string) => {
    const e = found<HTMLInputElement>(label);
    e.value = value;
    e.dispatchEvent(new Event("change", { bubbles: true }));
    flushSync();
  };
  const body = () => document.body.textContent.replace(/\s+/g, " ");

  // @req US-694, US-696, FR-1227, FR-1234, FR-1239, FR-1241
  it("shows the two lists and changes output, attribute and send of a pad row", () => {
    const rows = [pair(spots, "X", "Pan"), pair(spots, "Y", "Tilt")];
    const { sent } = panel(control("PositionPad", { rows }));
    expect(body()).toContain("Fixtures & channels");
    expect(body()).toContain("Choose effects…");
    expect(all("Add a target")).toHaveLength(0);
    change("Output of Spots · X → Pan", "Y");
    change("Drives of Spots · X → Pan", "0");
    change("Send amount of Spots · X → Pan", "60");
    found<HTMLButtonElement>("Remove Spots · Y → Tilt").click();
    const where = { layout: "Desk", control: "C" };
    expect(sent[0]).toEqual({
      type: "SetRow",
      ...where,
      index: 0,
      row: pair(spots, "Y", "Pan"),
    });
    expect(sent[2]).toEqual({
      type: "SetRow",
      ...where,
      index: 0,
      row: pair(spots, "X", "Pan", 60),
    });
    expect(sent[3]).toEqual({ type: "RemoveRow", ...where, index: 1 });
  });

  // @req US-694, FR-1234
  it("lists a target of a mixer that has no rows and removes it", () => {
    const rows = [pair(pars, "Red", "Red")];
    const targets = [{ type: "Effect", name: "Rainbow" } as const];
    const { edits } = panel(mixer(rows, { targets }));
    expect(body()).toContain("No rows: nothing of this target is driven.");
    found<HTMLButtonElement>("Remove Rainbow").click();
    const next = at(at(at(edits, 0).pages, 0).controls, 0);
    expect(next.targets).toEqual([]);
    expect(next.rows).toEqual(rows);
  });

  // @req US-697, FR-1242
  it("shows positions targets as one line each with a fixed meaning", () => {
    const { edits } = panel(control("Positions", { targets: [pars, spots] }));
    expect(body()).toContain("Pan and tilt");
    expect(document.querySelectorAll(".target")).toHaveLength(2);
    expect(document.querySelector(".target select")).toBeNull();
    expect(document.querySelector('[aria-label^="Send amount"]')).toBeNull();
    expect(document.querySelector('[aria-label^="Duplicate "]')).toBeNull();
    expect(all("Add a target")).toHaveLength(0);
    expect(body()).not.toContain("Choose effects…");
    found<HTMLButtonElement>("Remove Pars").click();
    expect(at(at(at(edits, 0).pages, 0).controls, 0).targets).toEqual([spots]);
  });

  // @req US-697, FR-1243, FR-1245
  it("offers the colour channels of a picker, RGB at first, and lists its parts as rows", () => {
    const { edits } = panel(control("ColourPicker", { targets: [pars] }));
    const select = [...document.querySelectorAll("label.field")]
      .find((l) => l.textContent.includes("Colour channels"))
      ?.querySelector("select");
    expect(select?.value).toBe("Rgb");
    expect([...(select?.options ?? [])].map((o) => o.textContent.trim())).toEqual([
      "RGB",
      "RGBW",
      "RGBA",
      "RGBAW",
      "RGBAW+UV",
    ]);
    if (select) select.value = "Rgbw";
    select?.dispatchEvent(new Event("change", { bubbles: true }));
    expect(at(at(at(edits, 0).pages, 0).controls, 0).mixer).toBe("Rgbw");
  });

  // @req US-697, FR-1245
  it("shows the extra parts of a picker as rows under its target", () => {
    const rows = [pair(pars, "White", "White")];
    panel(control("ColourPicker", { mixer: "Rgbw", targets: [pars], rows }));
    expect(body()).toContain("Colour channels");
    expect(all("Output of Pars · W → White")).toHaveLength(1);
    expect(all("Duplicate Pars · W → White")).toHaveLength(1);
  });

  // @req US-697, FR-1244
  it("has a slider for white, amber and UV under the wheel that sets its part", () => {
    const sent: ClientMessage[] = [];
    const c = control("ColourPicker", {
      mixer: "RgbawUv",
      targets: [pars],
      rows: [pair(pars, "Uv", "UV")],
    });
    // FR-1448: a part has a slider only where a reached fixture has it.
    const all = show();
    for (const fixture of all.fixtures) fixture.channels.push("White", "Amber", "UV");
    mounted = mount(LiveControl, {
      target: document.body,
      props: { control: c, show: all, selection: [], send: (m: ClientMessage) => sent.push(m) },
    });
    flushSync();
    expect([...document.querySelectorAll(".part input")].map((i) => i.ariaLabel)).toEqual([
      "Amber",
      "White",
      "UV",
    ]);
    const uv = found<HTMLInputElement>("UV");
    uv.value = "255";
    uv.dispatchEvent(new Event("input", { bubbles: true }));
    expect(sent).toEqual([
      { type: "SetControlOutputs", control: "C", outputs: [{ output: "Uv", level: 100 }] },
    ]);
  });
});

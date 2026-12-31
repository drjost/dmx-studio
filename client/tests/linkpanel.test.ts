// The Link panel of rows of a fader or knob (FR-1220 to FR-1238, ADR-0136).
import { flushSync, mount, unmount } from "svelte";
import { afterEach, describe, expect, it } from "vitest";
import ControlProperties from "../src/components/ControlProperties.svelte";
import { controlCards, searchCards } from "../src/lib/bycontrol";
import { levelMessages, rememberedLevel, travelOf } from "../src/lib/controls";
import { sourceRows } from "../src/lib/flowfixture";
import { matrixCell, matrixRows } from "../src/lib/linking";
import { applyRows, leftAloneText, nextDrive, rowChoices, rowLines } from "../src/lib/linkpanel";
import { valueText } from "../src/lib/livecard";
import { dropItem, removeTarget, targetsOf } from "../src/lib/pages";
import type { ClientMessage } from "../src/protocol/ClientMessage";
import type { Control } from "../src/protocol/Control";
import type { FlowChannel } from "../src/protocol/FlowChannel";
import type { Layout } from "../src/protocol/Layout";
import type { LinkRow } from "../src/protocol/LinkRow";
import type { State } from "../src/protocol/State";
import { at, show as baseShow } from "./fixtures/show";
import { liveProps } from "./fixtures/props.svelte";

const pars = { type: "Group", name: "Pars" } as const;
const spots = { type: "Group", name: "Spots" } as const;
const wave = { type: "Effect", name: "Rainbow" } as const;

const drive = (
  target: LinkRow["target"],
  attribute: "Intensity" | "Red" | "White",
  send?: number,
): LinkRow => ({
  target,
  drive: { to: "Attribute", attribute },
  ...(send === undefined ? {} : { send }),
});

function fader(rows: LinkRow[], extra: Partial<Control> = {}): Control {
  return { name: "F", kind: "Fader", x: 1, y: 1, w: 1, h: 3, rows, ...extra };
}

const layoutOf = (control: Control): Layout => ({
  name: "Desk",
  columns: 8,
  rows: 6,
  pages: [{ name: "Show", controls: [control] }],
});

function show(patch: Partial<State> = {}): State {
  return baseShow({
    effects: {
      definitions: [
        {
          name: "Sweep",
          outputs: [],
          inputs: [
            { name: "Hue", kind: { type: "Dmx8" }, default: 0 },
            { name: "Flash", kind: { type: "Switch" }, default: 0 },
          ],
        },
      ],
      instances: [
        {
          name: "Rainbow",
          definition: "Sweep",
          targets: [{ type: "Group", group: "Pars" }],
          inputs: { Hue: { from: "Output", instance: "LFO", output: "Out" } },
        },
      ],
    },
    ...patch,
  } as unknown as Partial<State>);
}

const texts = (control: Control, row: number) =>
  rowChoices(show(), control, at(control.rows, row)).map((c) => c.text);

describe("the rows of a fader", () => {
  // @req US-690, US-887, FR-1587
  it("offers group attributes only, with Intensity first and partial counts", () => {
    expect(texts(fader([drive(pars, "Intensity")]), 0)).toEqual([
      "Intensity",
      "Red",
      "Green",
      "Blue",
      "White · 1 of 2",
    ]);
    expect(texts(fader([drive(pars, "Intensity")]), 0)).not.toContain("Group master");
    const knob = fader([drive({ type: "Fixture", fixture: 1 }, "Intensity")], { kind: "Knob" });
    expect(texts(knob, 0)).toEqual(["Intensity", "Red", "Green", "Blue"]);
    // An attribute that no fixture has stays chosen (Q-630).
    expect(texts(fader([drive(spots, "Red")]), 0)[0]).toBe("Red · 0 of 2");
  });

  // @req US-887, FR-1587
  it("marks an attribute found on three of four group fixtures", () => {
    const four = show({
      fixtures: show().fixtures.map((fixture) =>
        fixture.id === 3 ? { ...fixture, channels: [...fixture.channels, "Red"] } : fixture,
      ),
      groups: [{ name: "Pars", fixtures: [1, 2, 3, 4] }],
    });
    const row = drive(pars, "Intensity");
    expect(rowChoices(four, fader([row]), row).map((choice) => choice.text)).toContain(
      "Red · 3 of 4",
    );
  });

  // @req US-690, FR-1223
  it("names the fixtures a row leaves alone", () => {
    const c = fader([drive(pars, "White"), drive(pars, "Red")]);
    expect(leftAloneText(show(), c, at(c.rows, 0))).toBe("White: Par 1 has none, left alone");
    expect(leftAloneText(show(), c, at(c.rows, 1))).toBe("");
  });

  // @req US-691, US-693, FR-1225, FR-1231
  it("duplicates to the next unused setting from the row's own onward", () => {
    const c = fader([drive(pars, "Red"), drive(pars, "Intensity")]);
    expect(nextDrive(show(), c, at(c.rows, 0))).toEqual({ to: "Attribute", attribute: "Green" });
    const effect = fader([{ target: wave, drive: { to: "Speed" } }]);
    expect(texts(effect, 0)).toEqual(["Speed", "Size", "Input · Hue"]);
    const full = fader([
      { target: wave, drive: { to: "Speed" } },
      { target: wave, drive: { to: "Size" } },
      { target: wave, drive: { to: "Input", name: "Hue" } },
    ]);
    expect(nextDrive(show(), full, at(full.rows, 0))).toBeUndefined();
  });

  // @req US-695, FR-1230
  it("offers Value, and Channel value on a fader with this row alone", () => {
    const channel: LinkRow = {
      target: { type: "Channel", universe: 1, channel: 1 },
      drive: { to: "Value" },
    };
    expect(texts(fader([channel]), 0)).toEqual(["Value", "Channel value"]);
    expect(texts(fader([channel, drive(pars, "Red")]), 0)).toEqual(["Value"]);
    expect(texts(fader([channel], { kind: "Knob" }), 0)).toEqual(["Value"]);
    expect(nextDrive(show(), fader([channel]), channel)).toBeUndefined();
  });

  // @req US-694, FR-1236, FR-1221
  it("keeps the rows of ticked targets, drops the others and leaves the other list", () => {
    const rows = [
      drive(pars, "Red"),
      drive(pars, "White", 60),
      { target: wave, drive: { to: "Speed" } } as LinkRow,
    ];
    const kept = applyRows(fader(rows), "fixtures", [pars, spots]);
    expect(kept.rows).toEqual(rows);
    expect(kept.targets).toEqual([spots]);
    const gone = applyRows(fader(rows), "fixtures", [spots]);
    expect(gone.rows).toEqual([rows[2]]);
    const effects = applyRows(fader(rows), "effects", []);
    expect(effects.rows).toEqual(rows.slice(0, 2));
  });

  // @req US-694, FR-1221, FR-1234
  it("adds a dropped group to a fader with rows and takes no behaviour of before them", () => {
    const c = fader([drive(pars, "Red")]);
    const dropped = dropItem(layoutOf(c), 0, 1, 1, { type: "Group", name: "Spots" });
    const next = at(at(dropped.layout.pages, 0).controls, 0);
    expect(next.rows).toEqual(c.rows);
    expect(next.targets).toEqual([spots]);
    // A target the rows name is there already.
    const again = dropItem(layoutOf(c), 0, 1, 1, { type: "Group", name: "Pars" });
    expect(at(again.layout.pages, 0).controls).toEqual([c]);
    const old: Control = { ...fader([]), behaviour: "Level" };
    const fresh = dropItem(layoutOf(old), 0, 1, 1, { type: "Group", name: "Spots" });
    expect(at(at(fresh.layout.pages, 0).controls, 0).behaviour).toBeUndefined();
    // Removing a target without a row leaves the rows.
    const palette: Control = { ...c, targets: [{ type: "Function", function: "StopAllEffects" }] };
    expect(targetsOf(palette)).toHaveLength(2);
    const removed = removeTarget(layoutOf(palette), 0, 0, 0);
    expect(at(at(removed.layout.pages, 0).controls, 0).rows).toEqual(c.rows);
  });

  // @req US-691, FR-1238
  it("shows the setting of its first row and how many more there are", () => {
    const two = fader([drive(pars, "Red"), drive(pars, "White")]);
    expect(valueText(two, 60, true, show())).toBe("Red +1 · 60%");
    expect(valueText(fader([drive(pars, "Intensity")]), 60, false, show())).toBe("Intensity · 60%");
  });

  // @req FR-1228, FR-1231
  it("leaves it to the server what a fader with rows sends, on a travel of 0 to 100 %", () => {
    const speed = fader([{ target: wave, drive: { to: "Speed" } }]);
    expect(levelMessages(speed, show(), [], 40)).toEqual([]);
    expect(travelOf(speed)).toBe(100);
    expect(rememberedLevel(speed, show())).toBe(50);
  });
});

describe("rows in Signal flow and the connection matrix", () => {
  const two = fader([drive(pars, "Intensity"), drive(pars, "Red", 60)]);

  // @req US-692, FR-1229
  it("lists every row with its attribute and send amount", () => {
    expect(rowLines(show(), two)).toEqual(["Pars · Intensity · 100%", "Pars · Red · 60%"]);
    const matrix = matrixRows(layoutOf(two), show(), "all");
    const row = at(matrix.rows, 0);
    expect(row.lines).toHaveLength(2);
    expect(matrixCell(row, 1).text).toBe("Dim, Red");
    expect(matrixCell(row, 3).kind).toBe("empty");
  });

  const channel: FlowChannel = {
    attribute: "Red",
    universe: 1,
    addresses: [2],
    dmx: [76],
    sources: [{ kind: "Control", name: "F", level: 50, sent: 30, counts: true }],
  } as unknown as FlowChannel;

  // @req US-692, FR-1229
  it("names the row in every fixture channel it drives", () => {
    const s = show({ layouts: [layoutOf(two)] });
    expect(at(sourceRows(s, channel), 0).via).toBe("Pars · Red · 60%");
    const flows = [{ fixture: 1, name: "Par 1", channels: [channel] }];
    const card = at(controlCards(s, flows), 0);
    expect(card.rows).toEqual(["Pars · Intensity · 100%", "Pars · Red · 60%"]);
    expect(at(card.outputs, 0).via).toBe("Pars · Red · 60%");
    // Also where it reaches no channel of the report.
    expect(searchCards(controlCards(s, []), "", "all")).toHaveLength(1);
    expect(searchCards(controlCards(s, []), "", "now")).toHaveLength(0);
  });
});

describe("the Link panel of a fader", () => {
  let mounted: ReturnType<typeof mount> | undefined;
  afterEach(async () => {
    if (mounted) await unmount(mounted);
    mounted = undefined;
    document.body.innerHTML = "";
  });

  function panel(control: Control) {
    const sent: ClientMessage[] = [];
    const edits: Layout[] = [];
    const layout = layoutOf(control);
    const props = liveProps({
      layout,
      page: 0,
      index: 0,
      show: show({ layouts: [layout] }),
      selection: [],
      send: (m: ClientMessage) => sent.push(m),
      onedit: (edit: { layout: Layout }) => edits.push(edit.layout),
      oncopy: () => undefined,
      onclose: () => undefined,
    });
    mounted = mount(ControlProperties, { target: document.body, props });
    flushSync();
    return { sent, edits, props };
  }

  const found = <T extends Element>(label: string): T => {
    const e = [...document.querySelectorAll("[aria-label], button")].find(
      (x) => (x.getAttribute("aria-label") ?? x.textContent.trim()) === label,
    );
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

  // @req US-690, US-694, FR-1234, FR-1589
  it("has the two lists, the rows and no behaviour switch or add list", () => {
    panel(fader([drive(pars, "White")]));
    expect(body()).toContain("Fixtures & channels");
    expect(body()).toContain("Choose effects…");
    expect(body()).toContain("White: Par 1 has none, left alone");
    expect(body()).not.toContain("How it behaves");
    expect(document.querySelector('[aria-label="Add a target"]')).toBeNull();
  });

  // @req US-690, US-691, FR-1222, FR-1225, FR-1226, FR-1227
  it("changes, duplicates and removes one row", () => {
    const { sent } = panel(fader([drive(pars, "Intensity")]));
    change("Row of Pars · Intensity", "1");
    change("Send for Pars · Intensity", "60");
    found<HTMLButtonElement>("Duplicate Pars · Intensity").click();
    found<HTMLButtonElement>("Remove Pars · Intensity").click();
    const at0 = { layout: "Desk", control: "F", index: 0 };
    expect(sent).toEqual([
      { type: "SetRow", ...at0, row: drive(pars, "Red") },
      { type: "SetRow", ...at0, row: drive(pars, "Intensity", 60) },
      { type: "DuplicateRow", ...at0 },
      { type: "RemoveRow", ...at0 },
    ]);
  });

  // @req US-693, FR-1232
  it("names the source an input had before the row took it", () => {
    const speed: LinkRow = { target: wave, drive: { to: "Speed" } };
    const { sent, props } = panel(fader([speed]));
    change("Row of Rainbow · Speed", "2");
    const hue: LinkRow = { target: wave, drive: { to: "Input", name: "Hue" } };
    expect(sent).toEqual([{ type: "SetRow", layout: "Desk", control: "F", index: 0, row: hue }]);
    // The server sends the row back as an input row.
    props.layout = layoutOf(fader([hue]));
    flushSync();
    expect(body()).toContain("Takes the place of: LFO › Out");
  });

  // @req US-695, FR-1230
  it("says that a channel value turned back to Value beside a second row", () => {
    const target = { type: "Channel", universe: 1, channel: 1 } as const;
    const { props } = panel(fader([{ target, drive: { to: "ChannelValue" } }]));
    props.layout = layoutOf(fader([{ target, drive: { to: "Value" } }, drive(pars, "Red")]));
    flushSync();
    expect(body()).toContain("Turned back to Value");
  });

  // @req US-694, FR-1235, FR-1236
  it("chooses effects in the picker and applies them to the rows", () => {
    const { edits } = panel(fader([drive(pars, "Red")]));
    found<HTMLButtonElement>("Choose effects…").click();
    flushSync();
    const box = document.querySelector<HTMLInputElement>('[role="treeitem"] input');
    box?.click();
    flushSync();
    found<HTMLButtonElement>("Apply").click();
    flushSync();
    const next = at(at(at(edits, 0).pages, 0).controls, 0);
    expect(next.targets).toEqual([wave]);
    expect(next.rows).toEqual([drive(pars, "Red")]);
  });
});

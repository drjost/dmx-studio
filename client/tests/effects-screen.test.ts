// The effects screen: the list of instances with their inputs, the output
// matrix, the targets, the order and the menu (US-629, US-630, US-631).
import { flushSync, mount, unmount } from "svelte";
import { describe, expect, it } from "vitest";
import InstancePopup from "../src/effects/InstancePopup.svelte";
import { newInstance } from "../src/lib/effects";
import {
  channelItems,
  controlsPage,
  duplicateInstance,
  inputRows,
  isPhased,
  laneMenuBuiltins,
  makeControls,
  matrix,
  orderRows,
  errorsOf,
  showDirection,
  sourceChoices,
  targetItems,
  treeNodes,
  usesTarget,
  withBuiltinSource,
  DIRECTIONS,
} from "../src/lib/effectscreen";
import { instanceChannels } from "../src/lib/mixing";
import type { ClientMessage } from "../src/protocol/ClientMessage";
import type { Control } from "../src/protocol/Control";
import type { EffectDefinition } from "../src/protocol/EffectDefinition";
import type { EffectInstance } from "../src/protocol/EffectInstance";
import type { State } from "../src/protocol/State";
import type { ScreenContext } from "../src/screens/context";
import { chase, flat, front, level, make, single, state, wash } from "./fixtures/effectscreen";
import { at } from "./fixtures/show";
import sessionSource from "../src/Session.svelte?raw";

const first = <T>(list: T[]) => at(list, 0);
const cells = (s: State, i: EffectInstance, lane: string, folds = {}) =>
  matrix(s, i, folds)
    .lanes.find((l) => l.name === lane)
    ?.cells.map((c) => c.text);

describe("the input table", () => {
  // @req FR-982, FR-983, US-629
  it("reads source, level and input, in this order", () => {
    const i = make({
      inputs: {
        Speed: { from: "Control", control: "Speed" },
        Width: { from: "Fixed", value: 90 },
        On: { from: "Control", control: "Flash" },
      },
    });
    const other = make({ name: "Mover sweep", inputs: {} });
    const s = state([i, other], {
      control_levels: [
        { control: "Speed", level: 50 },
        { control: "Flash", level: 100 },
      ],
      layouts: [
        {
          name: "Live",
          columns: 8,
          rows: 6,
          pages: [
            {
              name: "A",
              controls: [
                { name: "Speed", kind: "Fader", x: 1, y: 1, w: 1, h: 1 },
                { name: "Flash", kind: "Button", x: 2, y: 1, w: 1, h: 1 },
              ],
            },
          ],
        },
      ],
    });
    expect(inputRows(s, i).map((r) => [r.source, r.name, r.share])).toEqual([
      ["Fader Speed", "Speed", 0.5],
      ["Fixed 90", "Width", 90 / 255],
      ["Button Flash", "On", 1],
    ]);
    const fed = make({
      inputs: { Speed: { from: "Output", instance: "Mover sweep", output: "Intensity" } },
    });
    const row = first(inputRows(s, fed, { outputs: { "Mover sweep:Intensity": 25 } }));
    expect([row.source, row.share]).toEqual(["Mover sweep:Intensity", 0.25]);
    // Unconnected inputs read their default.
    expect(first(inputRows(s, make())).source).toBe("Fixed 100");
  });

  // @req FR-961, US-625
  it("offers a fixed value, controls, group channels and outputs that make no loop", () => {
    const a = make({ name: "A", inputs: {} });
    const b = make({
      name: "B",
      inputs: { Speed: { from: "Output", instance: "A", output: "Intensity" } },
    });
    const s = state([a, b]);
    const names = sourceChoices(s, a, "Speed").map((c) => c.label);
    expect(names).toContain("Wash › Level");
    expect(names).not.toContain("B:Intensity");
    expect(sourceChoices(s, b, "Speed").map((c) => c.label)).toContain("A:Intensity");
    const choice = sourceChoices(s, a, "Speed").find((c) => c.label === "Wash › Level");
    expect(first(choice?.messages ?? [])).toMatchObject({
      type: "SetEffectInstance",
      instance: { inputs: { Speed: { from: "GroupChannel", group: "Wash", channel: "Level" } } },
    });
  });
});

describe("the output matrix", () => {
  // @req FR-984, US-630
  it("has a row per lane, a column per fixture in order and group channels after them", () => {
    const i = make({ targets: [wash, single(5), level] });
    const m = matrix(state([i]), i, {});
    expect(m.lanes.map((l) => l.name)).toEqual(["Intensity", "Red"]);
    expect(m.columns.map((c) => c.name)).toEqual([
      "Wash 1",
      "Wash 2",
      "PAR 1",
      "Wash 3",
      "Wash 4",
      "Level",
    ]);
    expect(m.columns.map((c) => c.no)).toEqual(["1", "2", "3", "4", "5", ""]);
  });

  // @req FR-984, FR-962, FR-963, US-630
  it("names the channel of each cell, off and ?, and marks what is set by hand", () => {
    const i = make({
      targets: [wash, single(8)],
      order: [1, 2, 3, 4, 8],
      channels: {
        Red: [{ for: single(2), channels: [] }],
        Intensity: [
          {
            for: wash,
            channels: [
              { to: "Attribute", attribute: "Intensity" },
              { to: "Attribute", attribute: "Red" },
            ],
          },
        ],
      },
    });
    const s = state([i]);
    expect(cells(s, i, "Red")).toEqual(["Red", "off", "Red", "Red", "?"]);
    expect(cells(s, i, "Intensity")).toEqual([
      "Intensity +1",
      "Intensity +1",
      "Intensity +1",
      "Intensity +1",
      "Intensity",
    ]);
    const red = matrix(s, i, {}).lanes.find((l) => l.name === "Red");
    expect(red?.cells.map((c) => [c.hand, c.missing])).toEqual([
      [false, false],
      [true, false],
      [false, false],
      [false, false],
      [false, true],
    ]);
  });

  // @req FR-985, US-630
  it("folds the targeted groups above six fixtures and unfolds one on demand", () => {
    const i = make({ targets: [wash, front, single(8)], order: [1, 2, 3, 4, 5, 6, 8] });
    const s = state([i]);
    const m = matrix(s, i, {});
    expect(m.columns.map((c) => [c.name, c.no])).toEqual([
      ["", "1–4"],
      ["", "5–6"],
      ["Blinder", "7"],
    ]);
    expect(m.heads.map((h) => [h.name, h.span])).toEqual([
      ["▸ Wash", 1],
      ["▸ Front", 1],
      ["Fixture", 1],
    ]);
    const open = matrix(s, i, { Wash: false });
    expect(open.columns.map((c) => c.name)).toEqual([
      "Wash 1",
      "Wash 2",
      "Wash 3",
      "Wash 4",
      "",
      "Blinder",
    ]);
    // Six fixtures or fewer show every one.
    const small = make({ targets: [wash, single(8)], order: [1, 2, 3, 4, 8] });
    expect(matrix(state([small]), small, {}).columns).toHaveLength(5);
  });

  // @req FR-985, FR-984
  it("says mixed where the fixtures of a folded group differ", () => {
    const i = make({
      targets: [wash, front, single(8)],
      order: [1, 2, 3, 4, 5, 6, 8],
      channels: { Red: [{ for: single(3), channels: [] }] },
    });
    expect(cells(state([i]), i, "Red")?.[0]).toBe("mixed");
  });

  // @req FR-996
  it("notes a fixture that is in a second targeted group", () => {
    const i = make({ targets: [wash, front], order: [1, 2, 3, 4, 5, 6] });
    const m = matrix(state([i]), i, {});
    expect(m.notes).toEqual(["Wash 1 is also in Front and counts only in Wash."]);
    expect(first(m.columns).also).toEqual(["Front"]);
  });

  // @req FR-975
  it("shows Error in the cell that the server reports for a phased lane", () => {
    const channels = {
      Intensity: [{ for: level, channels: [{ to: "Channel", channel: "Level" } as const] }],
    };
    const i = make({ targets: [wash, level], channels });
    const error = {
      instance: i.name,
      output: "Intensity",
      group: "Wash",
      channel: "Level",
      message: "Phased lane on a group channel",
    };
    const s = state([i], { effect_errors: [error] });
    expect(errorsOf(s, i)).toEqual([error]);
    expect(cells(s, i, "Intensity")?.at(-1)).toBe("Error");
    expect(cells(state([i]), i, "Intensity")?.at(-1)).toBe("Level");
    expect(errorsOf(s, make({ name: "Other" }))).toEqual([]);
  });
});

describe("the channels of a cell", () => {
  const items = (
    s: State,
    i: EffectInstance,
    lane: string,
    target?: Parameters<typeof channelItems>[3],
  ) => channelItems(s, i, lane, target);
  const message = (list: ReturnType<typeof channelItems>, label: string) =>
    first(list.find((c) => c.label === label)?.messages ?? []);

  // @req FR-963, US-625
  it("offers Same name, the channels and Nothing for a fixture, its group or all", () => {
    const i = make();
    const list = items(state([i]), i, "Intensity", wash);
    expect(list.map((c) => c.label)).toEqual(["Same name", "Intensity", "Red", "Nothing"]);
    expect(list.filter((c) => c.on).map((c) => c.label)).toEqual(["Same name", "Intensity"]);
    expect(message(list, "Nothing")).toEqual({
      type: "SetEffectChannels",
      name: "Wash chase",
      output: "Intensity",
      target: wash,
      channels: [],
    });
    expect(message(list, "Red")).toMatchObject({
      channels: [
        { to: "Attribute", attribute: "Intensity" },
        { to: "Attribute", attribute: "Red" },
      ],
    });
    expect(message(list, "Same name")).toEqual({
      type: "SetEffectChannels",
      name: "Wash chase",
      output: "Intensity",
      target: wash,
    });
  });

  // @req FR-963
  it("writes the name itself where a choice for all targets would otherwise come back", () => {
    const i = make({ channels: { Intensity: [{ channels: [] }] } });
    const list = items(state([i]), i, "Intensity", single(5));
    expect(message(list, "Same name")).toMatchObject({
      target: single(5),
      channels: [{ to: "Attribute", attribute: "Intensity" }],
    });
    // For all targets the choice simply goes.
    const all = items(state([i]), i, "Intensity", undefined);
    expect(message(all, "Same name")).toEqual({
      type: "SetEffectChannels",
      name: "Wash chase",
      output: "Intensity",
    });
  });

  // @req FR-984, FR-963
  it("opens a cell for its fixture, its group and all targets", () => {
    const i = make();
    const column = first(matrix(state([i]), i, {}).columns);
    expect(column.scopes.map((x) => x.label)).toEqual(["Wash 1", "Wash", "All"]);
  });
});

describe("the targets", () => {
  const i = make({ targets: [wash, single(5)] });

  // @req FR-960, US-625
  it("ticks groups and fixtures, a ticked group holding its fixtures", () => {
    const list = targetItems(state([i]), i);
    const mark = (label: string) => list.find((t) => t.label === label)?.mark;
    expect(mark("Wash")).toBe("✓");
    expect(mark("Wash 2")).toBe("✓");
    expect(mark("Front")).toBe("–");
    expect(mark("Level")).toBe("");
    const tick = list.find((t) => t.label === "Wash 2")?.messages;
    expect(tick).toEqual([
      { type: "SetEffectTarget", name: "Wash chase", target: single(2), on: false },
    ]);
  });

  // @req FR-987, US-629
  it("lists groups, their fixtures and group channels with the number of instances", () => {
    const other = make({ name: "Other", targets: [front], order: [5, 6, 1] });
    const nodes = treeNodes(state([i, other]));
    const count = (label: string) => nodes.find((n) => n.label === label)?.count;
    expect(nodes.map((n) => n.label).slice(0, 2)).toEqual(["Wash", "Wash 1"]);
    expect(count("Wash")).toBe(2);
    expect(count("Level")).toBe(0);
    expect(count("Blinder")).toBe(0);
    expect(usesTarget(state([i]), i, front)).toBe(true);
    expect(usesTarget(state([i]), i, single(8))).toBe(false);
  });

  // @req FR-986, US-629
  it("makes a stopped instance named after the definition, with a number if taken", () => {
    const s = state([{ name: "Chase", definition: "Chase" }]);
    expect(newInstance(s, chase)).toEqual({ name: "Chase 2", definition: "Chase", targets: [] });
    expect(newInstance(state(), chase, wash)).toEqual({
      name: "Chase",
      definition: "Chase",
      targets: [wash],
    });
  });

  // @req FR-995, US-630
  it("counts every fixture a target reaches in matrix, details and Signal flow", () => {
    const channels = {
      Intensity: [{ for: level, channels: [{ to: "Channel", channel: "Level" } as const] }],
    };
    const all = make({ targets: [wash, single(5), level], channels });
    const s = state([all]);
    const reached = (id: number) =>
      instanceChannels(
        s,
        all,
        at(
          s.fixtures.filter((f) => f.id === id),
          0,
        ),
      );
    expect(reached(1)).toContain("Intensity");
    expect(reached(5)).toContain("Intensity");
    expect(reached(7)).toEqual(["Red"]);
    expect(reached(8)).toEqual([]);
  });
});

describe("the order", () => {
  // @req FR-965, US-626
  it("moves a single fixture and the block of a group", () => {
    const i = make({ targets: [wash, single(5), single(8)], order: [1, 2, 5, 3, 4, 8] });
    const rows = orderRows(state([i]), i);
    expect(rows.map((r) => r.label)).toEqual([
      "Wash",
      "Wash 1",
      "Wash 2",
      "PAR 1",
      "Wash 3",
      "Wash 4",
      "Blinder",
    ]);
    const row = (label: string) => rows.find((r) => r.label === label);
    expect(row("Wash 1")?.up).toBeUndefined();
    expect(row("PAR 1")?.up).toEqual({
      type: "MoveEffectFixture",
      name: "Wash chase",
      fixture: 5,
      to: 1,
    });
    expect(row("Wash")?.down).toEqual({
      type: "MoveEffectGroup",
      name: "Wash chase",
      group: "Wash",
      other: single(8),
      after: true,
    });
    expect(row("Wash")?.up).toBeUndefined();
    expect(row("Blinder")?.up).toMatchObject({ type: "MoveEffectFixture", to: 4 });
  });
});

describe("Direction", () => {
  // @req FR-971, US-627
  it("offers the five directions", () => {
    expect(DIRECTIONS.map((d) => d.value)).toEqual([
      "LeftToRight",
      "RightToLeft",
      "Mirror",
      "CentreOut",
      "SameForAll",
    ]);
  });

  // @req FR-972, US-627
  it("is shown only for a definition with a per-fixture output lane", () => {
    expect(isPhased(state(), "Chase")).toBe(true);
    expect(isPhased(state(), "Flat")).toBe(false);
    expect(showDirection(state(), make())).toBe(true);
    expect(showDirection(state(), make({ definition: "Flat" }))).toBe(false);
  });
});

describe("the menu of an instance", () => {
  const i = make({ inputs: { Speed: { from: "Fixed", value: 90 } }, channels: { Red: [] } });

  // @req FR-988, US-631
  it("duplicates stopped under the name with copy added, with targets and order", () => {
    expect(duplicateInstance(state([i]), "Wash chase")).toEqual({
      type: "SetEffectInstance",
      instance: { ...i, name: "Wash chase copy" },
    });
  });

  const flash = {
    name: "Flash",
    kind: "Button",
    behaviour: "Flash",
    x: 1,
    y: 1,
    w: 1,
    h: 1,
  } as Control;
  const layouts = [
    { name: "Live", columns: 8, rows: 6, pages: [{ name: "A", controls: [flash] }] },
  ];
  const sent = (s: State, name = "Wash chase") => makeControls(s, name);
  const instanceOf = (messages: ClientMessage[]) =>
    messages.flatMap((m) => (m.type === "SetEffectInstance" ? [m.instance] : []))[0];
  const pagesOf = (messages: ClientMessage[]) =>
    messages.flatMap((m) => (m.type === "SetLayout" ? m.layout.pages : []));

  // @req FR-989, US-631
  it("makes a start button, faders and switch buttons at the current values", () => {
    const made = make({
      inputs: {
        Speed: { from: "Fixed", value: 90 },
        Width: { from: "Control", control: "Width" },
        On: { from: "Fixed", value: 1 },
      },
    });
    const s = state([made], { control_levels: [{ control: "Width", level: 40 }] });
    const messages = sent(s);
    const page = at(pagesOf(messages), 0);
    expect(page.controls.map((c) => [c.kind, c.name])).toEqual([
      ["Button", "Wash chase start"],
      ["Button", "Wash chase On"],
      ["Fader", "Wash chase Speed"],
      ["Fader", "Wash chase Width"],
    ]);
    expect(
      messages.flatMap((m) => (m.type === "SetControlLevel" ? [[m.control, m.level]] : [])),
    ).toEqual([
      ["Wash chase On", 100],
      ["Wash chase Speed", 35.3],
      ["Wash chase Width", 40],
    ]);
    expect(instanceOf(messages)?.inputs).toEqual({
      Speed: { from: "Control", control: "Wash chase Speed" },
      Width: { from: "Control", control: "Wash chase Width" },
      On: { from: "Control", control: "Wash chase On" },
    });
  });

  // @req FR-989, US-631
  it("leaves a Switch input on the button it already has", () => {
    const made = make({ inputs: { On: { from: "Control", control: "Flash" } } });
    const messages = sent(state([made], { layouts }));
    expect(instanceOf(messages)?.inputs?.On).toEqual({ from: "Control", control: "Flash" });
    expect(at(pagesOf(messages), 1).controls.map((c) => c.name)).not.toContain("Wash chase On");
  });

  // @req FR-989
  it("keeps the pages there are and names the new controls apart", () => {
    const s = state([make({ inputs: {} })]);
    const firstLayout = at(
      sent(s).flatMap((m) => (m.type === "SetLayout" ? [m.layout] : [])),
      0,
    );
    const again = sent(state([make({ inputs: {} })], { layouts: [firstLayout] }));
    const names = pagesOf(again).flatMap((p) => p.controls.map((c) => c.name));
    expect(new Set(names).size).toBe(names.length);
    expect(pagesOf(again)).toHaveLength(2);
  });

  // @req FR-989
  it("spreads many inputs over further pages of the 8 x 6 grid", () => {
    const many: EffectDefinition = {
      ...flat,
      name: "Many",
      inputs: Array.from({ length: 10 }, (_, k) => ({
        name: `In ${k}`,
        kind: { type: "Dmx8" as const },
        default: 0,
      })),
    };
    const s = state([{ name: "M", definition: "Many" }], {
      effects: { definitions: [many], instances: [{ name: "M", definition: "Many" }] },
    });
    const pages = pagesOf(sent(s, "M"));
    expect(pages.length).toBeGreaterThan(1);
    for (const c of pages.flatMap((p) => p.controls)) {
      expect(c.x + c.w - 1).toBeLessThanOrEqual(8);
      expect(c.y + c.h - 1).toBeLessThanOrEqual(6);
    }
    expect(pages.flatMap((p) => p.controls)).toHaveLength(11);
  });

  // @req FR-988
  it("knows the page its controls are on", () => {
    expect(controlsPage(state([i]), "Wash chase")).toBeUndefined();
    const made = at(
      sent(state([i])).flatMap((m) => (m.type === "SetLayout" ? [m.layout] : [])),
      0,
    );
    expect(controlsPage(state([i], { layouts: [made] }), "Wash chase")).toBe("Wash chase");
  });
});

describe("Fixture in the lane menu of a setting", () => {
  const d: EffectDefinition = {
    name: "D",
    inputs: [{ name: "Value", kind: { type: "Dmx8" }, default: 0 }],
    steps: [{ id: 1, kind: "Map", writes: [{ lane: "Map", new: true }] }],
    outputs: [],
  };

  // @req FR-980
  it("is offered when the Input block lacks it and is added to it", () => {
    expect(laneMenuBuiltins(d)).toEqual(["Fixture", "Position"]);
    const placed = withBuiltinSource(d, 0, "in", "Position");
    expect(placed.steps?.[0]?.settings?.in?.lane).toBe("Position");
    expect(laneMenuBuiltins(placed)).toEqual(["Fixture"]);
    const next = withBuiltinSource(d, 0, "in", "Fixture");
    expect(next.inputs.map((x) => x.builtin)).toContain("Fixture");
    expect(next.steps?.[0]?.settings?.in?.lane).toBe("Fixture");
    expect(laneMenuBuiltins(next)).not.toContain("Fixture");
  });
});

describe("the Session page", () => {
  // @req FR-993, US-629
  it("offers the instances of the show and makes none", () => {
    expect(sessionSource).not.toMatch(/SetEffectInstance|newInstance/);
    expect(sessionSource).toMatch(/instances as instance/);
  });
});

describe("the source chooser of an input", () => {
  /** What the input "On" offers from the Live page, with these labels. */
  function offered(speed: string, flash: string) {
    const i = make({ inputs: {} });
    const controls = [
      { name: "Speed", label: speed, kind: "Fader", x: 1, y: 1, w: 1, h: 1 },
      { name: "Flash", label: flash, kind: "Button", x: 2, y: 1, w: 1, h: 1 },
    ];
    const layouts = [{ name: "Live", columns: 8, rows: 6, pages: [{ name: "A", controls }] }];
    const s = state([i], { layouts } as unknown as Partial<State>);
    return sourceChoices(s, i, "On").filter((c) => c.note === "fader" || c.note === "button");
  }
  const connected = (messages: ClientMessage[]) =>
    messages.flatMap((m) => (m.type === "SetEffectInstance" ? [m.instance.inputs?.["On"]] : []));

  // @req FR-961, FR-396
  it("offers faders and buttons by their Live labels and connects the internal names", () => {
    const choices = offered("Chase speed", "Go now");
    expect(choices.map((c) => [c.label, c.note])).toEqual([
      ["Chase speed", "fader"],
      ["Go now", "button"],
    ]);
    expect(choices.map((c) => connected(c.messages))).toEqual([
      [{ from: "Control", control: "Speed" }],
      [{ from: "Control", control: "Flash" }],
    ]);
  });

  // @req FR-961, FR-396
  it("offers them by their internal names where the label is blank", () => {
    expect(offered("   ", "").map((c) => c.label)).toEqual(["Speed", "Flash"]);
  });
});

describe("controls that show the same name as the source of an input", () => {
  const fader = (name: string, label: string, kind = "Fader") => ({
    name,
    label,
    kind,
    x: 1,
    y: 1,
    w: 1,
    h: 1,
  });
  /** As "Make controls" leaves them: both effects have a fader labelled "Speed". */
  const twins = [fader("Wash chase Speed", "Speed"), fader("Rainbow Speed", "Speed")];
  function desk(i: EffectInstance, ...pages: ReturnType<typeof fader>[][]): State {
    const layouts = [
      {
        name: "Live",
        columns: 8,
        rows: 6,
        pages: pages.map((controls, k) => ({ name: `Page ${k + 1}`, controls })),
      },
    ];
    return state([i], { layouts } as unknown as Partial<State>);
  }
  const fedBy = (control: string) => make({ inputs: { Speed: { from: "Control", control } } });
  const offered = (s: State, i: EffectInstance, input = "Speed") =>
    sourceChoices(s, i, input)
      .filter((c) => c.note === "fader" || c.note === "button")
      .map((c) => [
        c.label,
        ...c.messages.flatMap((m) => {
          const from = m.type === "SetEffectInstance" ? m.instance.inputs?.[input] : undefined;
          return from?.from === "Control" ? [from.control] : [];
        }),
      ]);

  // @req FR-961, FR-396
  it("tells them apart in the chooser by their internal names, and only them", () => {
    const i = make({ inputs: {} });
    const s = desk(i, [...twins, fader("Fader 3", "Master")]);
    expect(offered(s, i)).toEqual([
      ["Speed (Wash chase Speed)", "Wash chase Speed"],
      ["Speed (Rainbow Speed)", "Rainbow Speed"],
      ["Master", "Fader 3"],
    ]);
  });

  // @req FR-961, FR-396
  it("counts a button with the label of a fader as the same name", () => {
    const i = make({ inputs: {} });
    const s = desk(i, [fader("Fader 1", "Go"), fader("Button 1", "Go", "Button")]);
    expect(offered(s, i, "On")).toEqual([
      ["Go (Fader 1)", "Fader 1"],
      ["Go (Button 1)", "Button 1"],
    ]);
  });

  // @req FR-961, FR-396
  it("counts a label that is the internal name of another control", () => {
    const i = make({ inputs: {} });
    const s = desk(i, [fader("Fader 1", "Rate"), fader("Rate", "")]);
    expect(offered(s, i)).toEqual([
      ["Rate (Fader 1)", "Fader 1"],
      ["Rate", "Rate"],
    ]);
  });

  // @req FR-961, FR-396, FR-720
  it("takes a linked control on several pages for one control", () => {
    const linked = { ...fader("Fader 1", "Tempo"), linked: true };
    const s = desk(fedBy("Fader 1"), [linked], [linked]);
    expect(offered(s, fedBy("Fader 1"))).toEqual([["Tempo", "Fader 1"]]);
    expect(first(inputRows(s, fedBy("Fader 1"))).source).toBe("Fader Tempo");
  });

  // @req FR-982, FR-396
  it("tells them apart on the input line", () => {
    const i = fedBy("Rainbow Speed");
    expect(first(inputRows(desk(i, twins), i)).source).toBe("Fader Speed (Rainbow Speed)");
  });

  // @req FR-961
  it("opens the chooser with both and connects the one chosen", async () => {
    const i = make({ inputs: {} });
    const sent: ClientMessage[] = [];
    const popup = mount(InstancePopup, {
      target: document.body,
      props: {
        ctx: {
          show: desk(i, twins),
          send: (m: ClientMessage) => sent.push(m),
        } as unknown as ScreenContext,
        instance: i,
        popup: { kind: "input", input: "Speed" },
        setPopup: () => {},
        live: {},
        grid: { columns: [], lanes: [] } as unknown as ReturnType<typeof matrix>,
      },
    });
    flushSync();
    const faders = [...document.querySelectorAll<HTMLButtonElement>("button.item")].filter(
      (b) => b.querySelector(".note")?.textContent === "fader",
    );
    expect(faders).toHaveLength(2);
    faders[1]?.click();
    expect(sent).toContainEqual(
      expect.objectContaining({
        type: "SetEffectInstance",
        instance: expect.objectContaining({
          inputs: { Speed: { from: "Control", control: "Rainbow Speed" } },
        }),
      }),
    );
    await unmount(popup);
    document.body.innerHTML = "";
  });
});

import { driven } from "./fixtures/effects";
import type { EffectChannel } from "../src/protocol/EffectChannel";
import { describe, expect, it } from "vitest";
import { levelMessages, pressMessages, releaseMessages } from "../src/lib/controls";
import {
  conflicts,
  controlDetail,
  controlInstances,
  fixedAttribute,
  fixtureDetail,
  fixtureInstances,
  linkRows,
  matrixCell,
  matrixRows,
  headerName,
  sendOf,
  setSend,
  setShape,
  shapedLevel,
  shapeOf,
} from "../src/lib/linking";
import type { Attribute } from "../src/protocol/Attribute";
import type { Control } from "../src/protocol/Control";
import type { EffectDefinition } from "../src/protocol/EffectDefinition";
import type { EffectInstance } from "../src/protocol/EffectInstance";
import type { Layout } from "../src/protocol/Layout";
import type { Link } from "../src/protocol/Link";
import type { State } from "../src/protocol/State";
import { at, layout, show } from "./fixtures/show";

function control(kind: Control["kind"], targets: Link[], extra: Partial<Control> = {}): Control {
  return { name: "C", kind, x: 1, y: 1, w: 1, h: 1, targets, ...extra };
}

const fader = (targets: Link[], extra: Partial<Control> = {}) =>
  control("Fader", targets, { behaviour: "Attribute", attribute: "Intensity", ...extra });

describe("shaping a fader", () => {
  // @req US-166, FR-416
  it("maps the travel to the range and keeps the lower value below the upper", () => {
    const c = setShape(fader([]), { low: 20, high: 80 });
    expect([0, 50, 100].map((x) => shapedLevel(c, x, 0, 1))).toEqual([20, 50, 80]);
    expect(shapeOf(setShape(c, { low: 90 })).low).toBe(80);
    expect(shapeOf(setShape(c, { high: 10 })).high).toBe(20);
  });

  // @req US-166, FR-417
  it("outputs the upper value at the bottom when inverted", () => {
    const c = setShape(fader([]), { low: 20, high: 80, invert: true });
    expect([0, 100].map((x) => shapedLevel(c, x, 0, 1))).toEqual([80, 20]);
  });

  // @req US-166, FR-418
  it("bends the travel with the curve to the extent of its strength", () => {
    const square = (strength: number) =>
      shapedLevel(setShape(fader([]), { curve: "Square", strength }), 50, 0, 1);
    expect(square(100)).toBeCloseTo(25);
    expect(square(0)).toBeCloseTo(50);
    expect(square(50)).toBeCloseTo(37.5);
    const root = shapedLevel(setShape(fader([]), { curve: "Root", strength: 100 }), 25, 0, 1);
    expect(root).toBeCloseTo(50);
    const s = shapedLevel(setShape(fader([]), { curve: "SCurve", strength: 100 }), 25, 0, 1);
    expect(s).toBeCloseTo(15.625);
  });

  // @req US-166, FR-419
  it("fans the value across the fixtures and limits it to 0 to 100%", () => {
    const c = setShape(fader([]), { fan: 40 });
    expect([0, 1, 2].map((i) => shapedLevel(c, 50, i, 3))).toEqual([30, 50, 70]);
    expect([0, 1, 2].map((i) => shapedLevel(c, 90, i, 3))).toEqual([70, 90, 100]);
    expect(shapedLevel(setShape(c, { fan: 0 }), 50, 2, 3)).toBe(50);
    expect(shapedLevel(c, 50, 0, 1)).toBe(50);
  });

  // @req US-166, FR-416, FR-419
  it("sends the shaped value to each fixture of a fader", () => {
    const c = setShape(
      fader([
        { type: "Fixture", fixture: 1 },
        { type: "Fixture", fixture: 2 },
        { type: "Fixture", fixture: 3 },
      ]),
      { fan: 40 },
    );
    expect(levelMessages(c, show(), [], 50)).toEqual([
      { type: "Set", fixtures: [1], attribute: "Intensity", level: 30, source: "C" },
      { type: "Set", fixtures: [2], attribute: "Intensity", level: 50, source: "C" },
      { type: "Set", fixtures: [3], attribute: "Intensity", level: 70, source: "C" },
    ]);
  });
});

describe("raw channels", () => {
  // @req US-167, FR-420
  it("outputs the shaped value on the channel from 0 to 255", () => {
    const c = setShape(fader([{ type: "Channel", universe: 1, channel: 40 }]), {
      low: 0,
      high: 50,
    });
    expect(levelMessages(c, show(), [], 100)).toEqual([
      { type: "SetChannel", universe: 1, channel: 40, value: 128, source: "C" },
    ]);
    const half = setSend(c, { type: "Channel", universe: 1, channel: 40 }, 50);
    expect(levelMessages(half, show(), [], 100)).toEqual([
      { type: "SetChannel", universe: 1, channel: 40, value: 64, source: "C" },
    ]);
  });

  // @req US-167, FR-421
  it("outputs 255 while a flash button is held and releases the channel after", () => {
    const b = control("Button", [{ type: "Channel", universe: 1, channel: 41 }], {
      behaviour: "Flash",
    });
    expect(pressMessages(b, show(), [])).toEqual([
      { type: "SetChannel", universe: 1, channel: 41, value: 255, source: "C" },
    ]);
    expect(releaseMessages(b, show(), [])).toEqual([
      { type: "ReleaseChannel", universe: 1, channel: 41, source: "C" },
    ]);
  });
});

describe("send amounts", () => {
  const front: Link = { type: "Group", name: "Pars" };
  const spots: Link = { type: "Group", name: "Spots" };

  // @req US-168, FR-1227
  it("starts at 100 % and scales the target, a fixture on its own keeping its own amount", () => {
    let c = fader([front, spots]);
    expect(sendOf(c, front)).toBe(100);
    c = setSend(c, spots, 40);
    expect(sendOf(c, spots)).toBe(40);
    expect(levelMessages(c, show(), [], 50)).toEqual([
      { type: "Set", fixtures: [2, 1], attribute: "Intensity", level: 50, source: "C" },
      { type: "Set", fixtures: [3, 4], attribute: "Intensity", level: 20, source: "C" },
    ]);
    const own = setSend(
      fader([spots, { type: "Fixture", fixture: 3 }]),
      { type: "Fixture", fixture: 3 },
      70,
    );
    const messages = levelMessages(own, show(), [], 100);
    expect(messages).toContainEqual({
      type: "Set",
      fixtures: [3],
      attribute: "Intensity",
      level: 70,
      source: "C",
    });
    expect(messages).toContainEqual({
      type: "Set",
      fixtures: [4],
      attribute: "Intensity",
      level: 100,
      source: "C",
    });
  });

  // @req US-168, FR-1227
  it("scales a group channel and the Intensity of a group", () => {
    const channel: Link = { type: "GroupChannel", group: "Pars", channel: "Warmth" };
    const c = setSend(control("Fader", [channel]), channel, 50);
    const m = levelMessages(c, show(), [], 80);
    expect(m).toHaveLength(1);
    expect(m[0]).toMatchObject({ type: "SetGroup", group: "Pars", level: 40 });
    const level = setSend(control("Fader", [front], { behaviour: "Level" }), front, 25);
    expect(levelMessages(level, show(), [], 80)).toEqual([
      { type: "SetGroup", group: "Pars", attribute: "Intensity", level: 20, source: "Fader" },
    ]);
  });

  // @req US-168, FR-433
  it("setting 100% removes the entry", () => {
    const c = setSend(setSend(fader([front]), front, 30), front, 100);
    expect(c.sends ?? []).toEqual([]);
  });
});

describe("the Link panel table", () => {
  const warmth: Link = { type: "GroupChannel", group: "Pars", channel: "Warmth" };

  // @req US-165, FR-414
  it("lists the channels per fixture with address, function and output", () => {
    const c = control(
      "Fader",
      [
        { type: "Group", name: "Spots" },
        { type: "Fixture", fixture: 1 },
      ],
      {
        behaviour: "Attribute",
        attribute: "Zoom",
      },
    );
    const rows = linkRows(c, show(), [], 60);
    expect(rows.map((r) => r.name)).toEqual(["Spot 1", "Spot 2", "Par 1"]);
    expect(at(rows, 0).channels).toEqual([
      { universe: 1, address: 13, function: "Zoom", out: 60, unit: "%" },
    ]);
    expect(at(rows, 2).channels).toEqual([]);
    expect(at(rows, 2).note).toBe("not on this fixture");
  });

  // @req US-165, FR-1242
  it("names the attribute a control kind fixes", () => {
    expect(fixedAttribute(control("PositionPad", []))).toBe("Pan and tilt");
    expect(fixedAttribute(control("ColourPicker", []))).toBe("Colour channels");
    expect(fixedAttribute(control("GoboWheel", []))).toBe("Gobo");
    expect(fixedAttribute(control("Fader", [], { behaviour: "Level" }))).toBe("Intensity");
    expect(fixedAttribute(control("Fader", [], { behaviour: "Attribute" }))).toBeNull();
  });

  // @req US-165, FR-422, FR-423
  it("shows what a group channel routes and names members without a route", () => {
    const s = show({
      group_channels: [
        {
          group: "Pars",
          offered: [],
          channels: [
            {
              name: "Warmth",
              kind: "Own",
              changed: true,
              attribute: null,
              routes: [
                { fixture: 1, attribute: "Red", scale: 100, invert: false },
                { fixture: 2, attribute: null, scale: 100, invert: false },
              ],
              processing: { limit: 100, curve: "Linear", strength: 0, smoothing_ms: 0 },
            },
          ],
        },
      ],
    } as never);
    const rows = linkRows(control("Fader", [warmth]), s, [], 50);
    const par1 = rows.find((r) => r.name === "Par 1");
    const par2 = rows.find((r) => r.name === "Par 2");
    expect(par1?.channels).toEqual([
      { universe: 1, address: 2, function: "Red", out: 50, unit: "%" },
    ]);
    expect(par1?.routed).toBe(true);
    expect(par2?.channels).toEqual([]);
    expect(par2?.note).toBe("not routed: left alone");
  });
});

describe("the connection matrix", () => {
  const l = layout();
  const c = at(l.pages, 0).controls;
  const withTargets = (): typeof l => {
    const next = structuredClone(l);
    const controls = at(next.pages, 0).controls;
    controls[0] = {
      ...at(controls, 0),
      kind: "Fader",
      behaviour: "Attribute",
      attribute: "Zoom",
      targets: [
        { type: "Fixture", fixture: 3 },
        { type: "Fixture", fixture: 1 },
      ],
    };
    controls[1] = {
      ...at(controls, 1),
      behaviour: "Level",
      targets: [{ type: "Fixture", fixture: 3 }],
    };
    controls.push({
      name: "Dim 2",
      kind: "Fader",
      x: 3,
      y: 1,
      w: 1,
      h: 3,
      behaviour: "Level",
      targets: [{ type: "Group", name: "Spots" }],
    });
    next.pages.push({
      name: "Haze",
      controls: [
        {
          name: "Haze fan",
          kind: "Fader",
          x: 1,
          y: 1,
          w: 1,
          h: 3,
          targets: [{ type: "Channel", universe: 1, channel: 2 }],
        },
      ],
    });
    return next;
  };

  // @req US-172, FR-435
  it("has a row per control and a column per fixture, for one page or all", () => {
    expect(c).toHaveLength(2);
    const lay = withTargets();
    const all = matrixRows(lay, show(), "all");
    expect(all.fixtures.map((f) => f.name)).toEqual(["Par 1", "Par 2", "Spot 1", "Spot 2"]);
    expect(all.rows.map((r) => [r.name, r.kind, r.page])).toEqual([
      ["Go 1", "Fader", "Show"],
      ["Fader 1", "Fader", "Show"],
      ["Dim 2", "Fader", "Show"],
      ["Haze fan", "Fader", "Haze"],
    ]);
    expect(matrixRows(lay, show(), 1).rows.map((r) => r.name)).toEqual(["Haze fan"]);
  });

  // @req US-172, FR-436
  it("names in each cell what a control drives, a dash without channel, empty otherwise", () => {
    const m = matrixRows(withTargets(), show(), "all");
    const row = (name: string) =>
      at(
        m.rows.filter((r) => r.name === name),
        0,
      );
    expect(matrixCell(row("Go 1"), 3)).toEqual({ kind: "text", text: "Zoom", chip: "Beam" });
    expect(matrixCell(row("Go 1"), 1)).toEqual({ kind: "dash", text: "–" });
    expect(matrixCell(row("Go 1"), 2)).toEqual({ kind: "empty", text: "" });
    expect(matrixCell(row("Fader 1"), 3)).toEqual({ kind: "text", text: "Dim", chip: "Intensity" });
    expect(matrixCell(row("Haze fan"), 1)).toEqual({ kind: "text", text: "Red", chip: "Channel" });
  });

  // @req US-172, FR-437
  it("lists everything that affects a fixture", () => {
    const m = matrixRows(withTargets(), show(), "all");
    const detail = fixtureDetail(m, 3);
    expect(detail.map((d) => d.control)).toEqual(["Go 1", "Fader 1", "Dim 2"]);
    expect(at(detail, 0)).toMatchObject({
      kind: "Fader",
      page: "Show",
      channels: [{ universe: 1, address: 13, function: "Zoom" }],
    });
    const par = fixtureDetail(m, 1);
    expect(par.map((d) => [d.control, d.note])).toEqual([
      ["Go 1", "no matching channel: left alone"],
      ["Haze fan", undefined],
    ]);
  });

  // @req US-172, FR-438
  it("warns about a channel driven by several controls with the rule that decides", () => {
    const m = matrixRows(withTargets(), show(), "all");
    const warnings = conflicts(m, 3, () => "Highest");
    expect(warnings).toEqual([
      {
        function: "Intensity",
        address: "U1 · 10",
        controls: ["Fader 1", "Dim 2"],
        rule: "Intensity uses Highest wins: The highest value wins; a higher row wins a tie.",
      },
    ]);
    expect(conflicts(m, 4)).toEqual([]);
    const two = structuredClone(withTargets());
    const dim2 = at(at(two.pages, 0).controls, 2);
    dim2.behaviour = "Attribute";
    dim2.attribute = "Zoom";
    const zoom = conflicts(matrixRows(two, show(), "all"), 3, () => "Latest");
    expect(zoom.find((w) => w.function === "Zoom")?.rule).toBe(
      "Zoom uses Last changed wins: The row that changed last wins; a higher row wins a tie.",
    );
  });

  // @req US-172, FR-439
  it("lists every fixture a control reaches with its channels", () => {
    const m = matrixRows(withTargets(), show(), "all");
    const detail = controlDetail(at(m.rows, 0), m);
    expect(detail.map((d) => [d.fixture, d.address, d.note])).toEqual([
      ["Spot 1", "U1 · 10–14", undefined],
      ["Par 1", "U1 · 1–4", "no matching channel: left alone"],
    ]);
    expect(at(detail, 0).channels).toEqual([{ universe: 1, address: 13, function: "Zoom" }]);
  });
});

describe("column header names of the connection matrix", () => {
  // @req FR-435
  it("keeps a name of up to 28 characters whole", () => {
    expect(headerName("Par 1")).toBe("Par 1");
    expect(headerName("x".repeat(28))).toBe("x".repeat(28));
  });

  // @req FR-435
  it("shortens a longer name in the middle and keeps its end", () => {
    const one = headerName("Eurolite LED PAR-56 QCL RGBAW UV 1");
    const two = headerName("Eurolite LED PAR-56 QCL RGBAW UV 2");
    expect(one).toBe("Eurolite LED PAR-56…BAW UV 1");
    expect(Array.from(one).length).toBeLessThanOrEqual(28);
    expect(two).not.toBe(one);
    expect(headerName("abcdefghij", 5)).toBe("ab…ij");
  });
});

describe("effect instances in the connection matrix", () => {
  const instance = (
    name: string,
    definition: string,
    group: string,
    outputs: Record<string, EffectChannel>,
    inputs: EffectInstance["inputs"] = {},
  ): EffectInstance => ({ name, definition, ...driven(group, outputs), inputs });
  const drive = (attribute: Attribute) => ({ to: "Attribute", attribute }) as const;
  const definition = (name: string): EffectDefinition => ({ name, inputs: [], outputs: [] });
  const button = (name: string, targets: Link[]): Control =>
    control("Button", targets, { name, behaviour: "Toggle" });

  /** Listed per definition on the Effects screen: Chase, then Sweep. */
  const state = () =>
    show({
      effects: {
        definitions: [definition("Chase"), definition("Sweep")],
        instances: [
          instance("Circle", "Sweep", "Spots", { Pan: drive("Pan"), Tilt: drive("Tilt") }),
          instance("Wave", "Chase", "Pars", {
            Red: drive("Red"),
            Green: drive("Green"),
            White: drive("White"),
          }),
          instance(
            "Pulse",
            "Chase",
            "Spots",
            { Level: drive("Intensity") },
            {
              Rate: { from: "Control", control: "Rate" },
            },
          ),
          instance("Look", "Sweep", "Spots", { Zoom: drive("Zoom") }),
        ],
      },
      scenes: [
        {
          name: "Chorus",
          fade_ms: 0,
          values: [],
          clips: { Spots: { type: "Effect", instance: "Look" } },
        },
      ],
    });

  const desk = (): Layout => ({
    name: "Desk",
    columns: 8,
    rows: 6,
    pages: [
      {
        name: "Show",
        controls: [
          button("Go circle", [{ type: "Effect", name: "Circle" }]),
          { ...fader([], { name: "Rate" }) },
          button("Chorus", [{ type: "Scene", name: "Chorus" }]),
          button("Row", [{ type: "Row", scene: "Chorus" }]),
          button("Clip", [{ type: "Clip", scene: "Chorus", column: "Spots" }]),
          button("Both", [
            { type: "Fixture", fixture: 3 },
            { type: "Effect", name: "Circle" },
            { type: "Effect", name: "Pulse" },
          ]),
        ],
      },
    ],
  });

  const matrix = () => matrixRows(desk(), state(), "all");
  const controlRow = (name: string) =>
    at(
      matrix().rows.filter((r) => r.name === name),
      0,
    );
  const instanceRow = (name: string) =>
    at(
      matrix().instances.filter((r) => r.name === name),
      0,
    );
  const effect = (text: string) => ({ kind: "text", text, chip: "Effect" });

  // @req US-611, FR-917
  it("has a row per instance with its definition, in the order of the Effects screen", () => {
    expect(matrix().instances.map((r) => [r.name, r.definition])).toEqual([
      ["Wave", "Chase"],
      ["Pulse", "Chase"],
      ["Circle", "Sweep"],
      ["Look", "Sweep"],
    ]);
  });

  // @req US-611, FR-917
  it("names what an instance drives, with a dash for a member without the channel", () => {
    expect(matrixCell(instanceRow("Circle"), 3)).toEqual(effect("Move"));
    expect(matrixCell(instanceRow("Pulse"), 4)).toEqual(effect("Level"));
    expect(matrixCell(instanceRow("Look"), 3)).toEqual(effect("Zoom"));
    expect(matrixCell(instanceRow("Wave"), 2)).toEqual(effect("Colour"));
    expect(matrixCell(instanceRow("Wave"), 3)).toEqual({ kind: "empty", text: "" });
    const s = state();
    at(s.effects?.instances ?? [], 0).targets = [{ type: "Group", group: "Pars" }];
    const none = matrixRows(desk(), s, "all").instances.find((r) => r.name === "Circle");
    expect(none && matrixCell(none, 1)).toEqual({ kind: "dash", text: "–" });
  });

  // @req US-611, FR-917
  it("follows an output to a group channel to the channel it is routed to", () => {
    const s = state();
    Object.assign(
      at(s.effects?.instances ?? [], 0),
      driven("Spots", { Level: { to: "Channel", channel: "Focus" } }),
    );
    s.group_channels = [
      {
        group: "Spots",
        offered: [],
        channels: [
          {
            name: "Focus",
            routes: [{ fixture: 3, attribute: "Gobo", scale: 100, invert: false }],
          },
        ],
      },
    ] as unknown as State["group_channels"];
    const row = matrixRows(desk(), s, "all").instances.find((r) => r.name === "Circle");
    expect(row && matrixCell(row, 3)).toEqual(effect("Gobo"));
    expect(row && matrixCell(row, 4)).toEqual({ kind: "dash", text: "–" });
  });

  // @req US-611, FR-917
  it("names it in the cells of a control that starts the instance or feeds its input", () => {
    expect(matrixCell(controlRow("Go circle"), 3)).toEqual(effect("Move"));
    expect(matrixCell(controlRow("Go circle"), 1)).toEqual({ kind: "empty", text: "" });
    expect(matrixCell(controlRow("Rate"), 4)).toEqual(effect("Level"));
    for (const name of ["Chorus", "Row", "Clip"]) {
      expect(matrixCell(controlRow(name), 3)).toEqual(effect("Zoom"));
    }
    expect(matrixCell(controlRow("Both"), 3)).toEqual(effect("Level + Move"));
  });

  // @req US-611, FR-917
  it("under a page lists only the instances that a control of the page starts or feeds", () => {
    const lay = desk();
    lay.pages.push({ name: "Rate only", controls: [fader([], { name: "Rate" })] });
    const names = (page: number) => matrixRows(lay, state(), page).instances.map((r) => r.name);
    expect(names(1)).toEqual(["Pulse"]);
    expect(names(0)).toEqual(["Pulse", "Circle", "Look"]);
  });

  // @req US-611, FR-917
  it("lists the instances that reach a fixture in its details", () => {
    const m = matrix();
    expect(fixtureInstances(m, 3).map((i) => [i.name, i.definition])).toEqual([
      ["Pulse", "Chase"],
      ["Circle", "Sweep"],
      ["Look", "Sweep"],
    ]);
    expect(at(fixtureInstances(m, 3), 1).channels).toEqual([
      { universe: 1, address: 11, function: "Pan" },
      { universe: 1, address: 12, function: "Tilt" },
    ]);
    const go = fixtureDetail(m, 3).find((d) => d.control === "Go circle");
    expect(go?.channels.map((c) => c.address)).toEqual([11, 12]);
  });

  // @req US-611, FR-917
  it("lists the instances and their fixtures in the details of a control", () => {
    const m = matrix();
    expect(controlInstances(controlRow("Both")).map((i) => i.name)).toEqual(["Pulse", "Circle"]);
    const detail = controlDetail(controlRow("Go circle"), m);
    expect(detail.map((d) => [d.fixture, d.channels.map((c) => c.function)])).toEqual([
      ["Spot 1", ["Pan", "Tilt"]],
      ["Spot 2", ["Pan", "Tilt"]],
    ]);
  });

  // @req US-611, FR-917
  it("does not warn about controls that only share an effect instance", () => {
    expect(conflicts(matrix(), 3)).toEqual([]);
  });
});

// Device chains of the Session columns on the Animations screen (US-183 to
// US-194, ADR-0061). The server computes the output; these helpers build the
// messages and what the screen shows.
import { describe, expect, it } from "vitest";
import type { Chain } from "../src/protocol/Chain";
import type { Device } from "../src/protocol/Device";
import type { DeviceKind } from "../src/protocol/DeviceKind";
import type { ChainTarget } from "../src/protocol/ChainTarget";
import type { Link } from "../src/protocol/Link";
import type { State } from "../src/protocol/State";
import type { Control } from "../src/protocol/Control";
import {
  BROWSER,
  ChainHistory,
  actsOnNothing,
  linksToTargets,
  targetsToLinks,
  addDeviceMessage,
  addPresetMessage,
  chainOf,
  chainResult,
  cycleSeconds,
  describe as describeDevice,
  duplicateDevice,
  effectPreview,
  fixtureDots,
  flashWarning,
  joinLabel,
  kindLabel,
  limitError,
  loopPath,
  macroDrivers,
  macroLabel,
  mapColumnOfGroupChannel,
  mapColumnOfLink,
  modulationsOf,
  moveDeviceMessage,
  movementPath,
  newDevice,
  offersLayer,
  parameters,
  pasteSettings,
  removeDeviceMessage,
  savePresetMessage,
  setMacroMessage,
  shapePoints,
  speedLabel,
} from "../src/lib/chains";
import { columnChain } from "../src/lib/session";
import { levelMessages, pressMessages } from "../src/lib/controls";

/** The value, or a failed test when it is missing. */
function must<T>(value: T | null | undefined): T {
  if (value === null || value === undefined) throw new Error("missing value");
  return value;
}

function kind(label: string): DeviceKind {
  const item = BROWSER.flatMap((s) => s.items).find((i) => i.label === label);
  if (!item?.kind) throw new Error(`no device ${label}`);
  return item.kind;
}

function device(name: string, k: DeviceKind, patch: Partial<Device> = {}): Device {
  return {
    id: 1,
    name,
    on: true,
    kind: k,
    acts_on: [{ type: "GroupChannel", channel: "Intensity" }],
    layer: "Relative",
    speed: { Beats: 2 },
    depth: 50,
    spread: 0,
    order: "Forward",
    amount: 50,
    rate: 4,
    on_time: 50,
    glide_ms: 500,
    limit: 100,
    curve: "SCurve",
    strength: 100,
    fade_in_ms: 0,
    fade_out_ms: 0,
    modulations: [],
    ...patch,
  };
}

const sine = (patch: Partial<Device> = {}) => device("Sine", kind("Sine"), patch);
const limit = (patch: Partial<Device> = {}) =>
  device("Limit", kind("Limit"), { id: 2, limit: 40, ...patch });

function par(id: number, name: string) {
  return {
    id,
    name,
    type_name: "Par",
    mode: "Standard",
    universe: 1,
    address: 1 + 4 * (id - 1),
    channels: ["Intensity", "Red", "Green", "Blue"] as State["fixtures"][number]["channels"],
    invert_pan: false,
    invert_tilt: false,
    swap: false,
    levels: { Intensity: 50 },
  };
}

function head(id: number, name: string) {
  return { ...par(id, name), channels: ["Pan", "Tilt"] as State["fixtures"][number]["channels"] };
}

function state(chains: Record<string, Chain> = {}, patch: Partial<State> = {}): State {
  const processing = { limit: 100, curve: "Linear" as const, strength: 100, smooth_ms: 0 };
  return {
    fixture_types: [],
    fixtures: [par(1, "Par 1"), par(2, "Par 2"), head(3, "Head 1")],
    universes: [],
    scenes: [],
    groups: [
      { name: "Front", fixtures: [1, 2] },
      { name: "Heads", fixtures: [3] },
    ],
    palettes: [],
    fallback: null,
    hang_output: "Hold",
    output_enabled: true,
    blackout: false,
    frozen: false,
    master_timeout_s: 30,
    fallback_active: false,
    preparing_nodes: false,
    located: [],
    layouts: [],
    grand_master: 100,
    show_tempo: 120,
    group_channels: [
      {
        group: "Front",
        channels: ["Intensity", "Red", "Green", "Blue"].map((a) => ({
          name: a,
          kind: "Automatic" as const,
          changed: false,
          attribute: a as "Intensity",
          routes: [1, 2].map((f) => ({
            fixture: f,
            attribute: a as "Intensity",
            scale: 100,
            invert: false,
          })),
          processing,
        })),
        offered: [],
      },
      {
        group: "Heads",
        channels: ["Pan", "Tilt"].map((a) => ({
          name: a,
          kind: "Automatic" as const,
          changed: false,
          attribute: a as "Pan",
          routes: [{ fixture: 3, attribute: a as "Pan", scale: 100, invert: false }],
          processing,
        })),
        offered: [],
      },
    ],
    session: {
      quantise: "Bar",
      beat: 0,
      at_ms: 0,
      columns: [
        { name: "Front", group: true, playing: "Verse", started_beat: 0, queued: null },
        { name: "Heads", group: true, playing: null, started_beat: null, queued: null },
      ],
      chains,
      presets: [{ name: "Pulse", chain: { devices: [sine()], macros: [] } }],
      phases: [],
    },
    ...patch,
  };
}

function chain(devices: Device[], macros: Chain["macros"] = []): Chain {
  return { devices, macros };
}

describe("Column chains (US-183)", () => {
  // @req US-183, FR-460
  it("shows the chain of the picked column and an empty one for a column without devices", () => {
    const s = state({ Front: chain([sine()]) });
    expect(chainOf(s, "Front").devices.map((d) => d.name)).toEqual(["Sine"]);
    expect(chainOf(s, "Heads")).toEqual({ devices: [], macros: [] });
  });

  // @req US-183, FR-467
  it("names each device with its kind and what it acts on, modulates or 'not mapped'", () => {
    const lfo = sine({
      id: 3,
      name: "Slow saw",
      acts_on: [],
      modulations: [{ target: 2, param: "Limit", amount: 30 }],
    });
    const c = chain([lfo, limit()]);
    const s = state({ Front: c });
    expect(kindLabel(sine())).toBe("animation");
    expect(kindLabel(limit())).toBe("effect");
    expect(kindLabel(device("Circle", kind("Circle")))).toBe("movement");
    expect(describeDevice(limit(), c, s)).toBe("Intensity");
    expect(describeDevice(lfo, c, s)).toBe("Highest of Limit");
    expect(describeDevice(sine({ acts_on: [] }), c, s)).toBe("not mapped");
    expect(
      describeDevice(sine({ acts_on: [{ type: "Channel", fixture: 2, attribute: "Red" }] }), c, s),
    ).toBe("Red of Par 2");
  });

  // @req US-183, FR-468
  it("shows how each device joins the chain", () => {
    const abs = sine({ id: 4, layer: "Absolute" });
    const c = chain([
      abs,
      sine({ id: 5 }),
      sine({ id: 6, layer: "Absolute" }),
      limit({ id: 7 }),
      sine({ id: 8, acts_on: [], modulations: [{ target: 5, param: "Depth", amount: 30 }] }),
      sine({ id: 9, acts_on: [] }),
      limit({ id: 10, on: false }),
    ]);
    expect(c.devices.map((_, i) => joinLabel(c, i))).toEqual([
      "sets",
      "adds",
      "replaces",
      "processes",
      "modulates",
      "acts on nothing",
      "off",
    ]);
  });

  // @req US-183, FR-489, FR-457
  it("finds the column to map from a Live control or a group channel", () => {
    expect(mapColumnOfLink({ type: "Macro", column: "Front", name: "Energy" })).toBe("Front");
    expect(mapColumnOfLink({ type: "Attribute", attribute: "Intensity", group: "Heads" })).toBe(
      "Heads",
    );
    expect(mapColumnOfLink({ type: "Blackout" })).toBeUndefined();
    expect(mapColumnOfGroupChannel(state(), "Front")).toBe("Front");
    expect(mapColumnOfGroupChannel(state(), "Nowhere")).toBeUndefined();
  });

  // @req US-193, FR-457
  it("shows the devices and macros of a column in the strip below the Session grid", () => {
    const energy = { name: "Energy", value: 40, mappings: [] };
    const s = state({ Front: chain([sine(), limit()], [energy]) });
    const shown = columnChain(s, must(must(s.session).columns[0]));
    expect(shown.devices).toEqual(["Sine", "Limit"]);
    expect(shown.macros).toEqual([energy]);
  });
});

describe("Device browser (US-184)", () => {
  // @req US-184, FR-462
  it("offers animations, movements, effects, the expression and the saved chains", () => {
    const labels = BROWSER.map((s) => [s.section, s.items.map((i) => i.label)]);
    expect(labels).toEqual([
      ["Animations", ["Sine", "Saw", "Triangle", "Square", "Steps", "Random"]],
      ["Movements", ["Circle", "Figure eight", "Line"]],
      ["Effects", ["Strobe", "Flicker", "Noise", "Smooth", "Limit", "Curve"]],
      ["Scripts", ["Expression"]],
    ]);
    expect(addDeviceMessage("Front", sine())).toEqual({
      type: "AddDevice",
      column: "Front",
      device: sine(),
      at: null,
    });
    expect(addPresetMessage("Front", "Pulse")).toEqual({
      type: "AddPreset",
      column: "Front",
      name: "Pulse",
    });
  });

  // @req US-184, FR-463
  it("starts a new device on the first group channel, relative, at 2 beats, 50 % and no spread", () => {
    const s = state();
    const added = newDevice("Sine", kind("Sine"), s, "Front");
    expect(added.acts_on).toEqual([{ type: "GroupChannel", channel: "Intensity" }]);
    expect(added.layer).toBe("Relative");
    expect(added.speed).toEqual({ Beats: 2 });
    expect(added.depth).toBe(50);
    expect(added.spread).toBe(0);
    expect(added.name).toBe("Sine");
    const circle = newDevice("Circle", kind("Circle"), s, "Heads");
    expect(circle.acts_on).toEqual([{ type: "Group" }]);
    const noPan = newDevice("Circle", kind("Circle"), s, "Front");
    expect(noPan.acts_on).toEqual([]);
    const second = newDevice("Sine", kind("Sine"), state({ Front: chain([sine()]) }), "Front");
    expect(second.name).toBe("Sine 2");
  });

  // @req US-184, FR-554
  it("names the limit before a seventeenth device, a fifth mapping or a ninth macro", () => {
    const full = chain(Array.from({ length: 16 }, (_, i) => sine({ id: i + 1 })));
    expect(limitError(full, "device")).toMatch(/16 devices/);
    expect(limitError(chain([sine()]), "device")).toBeNull();
    const mapped = sine({
      modulations: [1, 2, 3, 4].map((t) => ({
        target: t + 1,
        param: "Depth" as const,
        amount: 10,
      })),
    });
    expect(limitError(chain([mapped]), "mapping", 1)).toMatch(/4 mappings/);
    const macros = Array.from({ length: 8 }, (_, i) => ({ name: `M${i}`, value: 0, mappings: [] }));
    expect(limitError(chain([], macros), "macro")).toMatch(/8 macros/);
  });
});

describe("Editing a chain (US-185, US-186, US-187)", () => {
  // @req US-185, FR-464, FR-465, FR-466
  it("builds the messages to switch, move and remove a device", () => {
    expect(moveDeviceMessage("Front", 2, 0)).toEqual({
      type: "MoveDevice",
      column: "Front",
      id: 2,
      to: 0,
    });
    expect(removeDeviceMessage("Front", 2)).toEqual({
      type: "RemoveDevice",
      column: "Front",
      id: 2,
    });
  });

  // @req US-186, FR-547
  it("undoes a change by sending the chain as it was before", () => {
    const history = new ChainHistory();
    expect(history.undo()).toBeUndefined();
    const before = chain([sine()]);
    history.record("Front", before, "Removed Limit");
    expect(history.last()).toBe("Removed Limit");
    expect(history.undo()).toEqual({ type: "SetChain", column: "Front", chain: before });
    expect(history.undo()).toBeUndefined();
  });

  // @req US-186, FR-547
  it("notes a chain that the view hands over as a reactive proxy", () => {
    const history = new ChainHistory();
    const before = chain([sine()]);
    history.record("Front", new Proxy(before, {}), "Added Sine");
    expect(history.undo()).toEqual({ type: "SetChain", column: "Front", chain: before });
  });

  // @req US-186, FR-548
  it("pastes chosen settings onto a device and duplicates a device as a switched-off copy", () => {
    const from = sine({ speed: { Beats: 4 }, depth: 80, spread: 30 });
    const target = sine({ id: 7, name: "Other", depth: 10 });
    const pasted = pasteSettings(target, from, ["speed"]);
    expect(pasted).toEqual({ ...target, speed: { Beats: 4 } });
    expect(pasteSettings(target, from, ["size"]).depth).toBe(80);
    expect(pasteSettings(limit(), from, ["shape"]).kind).toEqual(limit().kind);
    const c = chain([sine(), limit()]);
    const copy = must(duplicateDevice(c, 1));
    expect(copy.at).toBe(1);
    expect(copy.device.name).toBe("Sine 2");
    expect(copy.device.on).toBe(false);
  });

  // @req US-187, FR-546
  it("saves the chain of a column as a preset", () => {
    expect(savePresetMessage("Front", "Pulse")).toEqual({
      type: "SavePreset",
      column: "Front",
      name: "Pulse",
    });
  });
});

describe("Previews (US-188)", () => {
  // @req US-188, FR-469
  it("draws two cycles of the shape with one dot per fixture at its point of the spread", () => {
    const points = shapePoints(sine({ depth: 100 }), 9);
    expect(must(points[0])[0]).toBe(0);
    expect(must(points[8])[0]).toBe(2);
    expect(must(points[2])[1]).toBeCloseTo(1, 5);
    const dots = fixtureDots(sine({ spread: 50 }), 0, 2);
    expect(dots).toHaveLength(2);
    expect(must(dots[0]).x).toBeCloseTo(0, 5);
    expect(must(dots[1]).x).toBeCloseTo(0.75, 5);
  });

  // @req US-188, FR-470
  it("draws the path of a movement at its size", () => {
    const path = movementPath("Circle", 40, 8);
    const radius = Math.hypot(must(path[0])[0] - 50, must(path[0])[1] - 50);
    expect(radius).toBeCloseTo(40, 1);
    expect(movementPath("Line", 20, 8).every(([, tilt]) => Math.abs(tilt - 50) < 1e-6)).toBe(true);
  });

  // @req US-188, FR-471
  it("shows how an effect changes a value", () => {
    const cap = effectPreview(limit({ limit: 40 }));
    expect(cap.type).toBe("transfer");
    expect(must(cap.points.at(-1))[1]).toBeCloseTo(40, 5);
    const strobe = effectPreview(device("Strobe", kind("Strobe"), { rate: 2, on_time: 50 }));
    expect(strobe.type).toBe("time");
    const ons = strobe.points.filter(
      ([, v], i, all) => v > 0 && (i === 0 || all[i - 1]?.[1] === 0),
    );
    expect(ons).toHaveLength(8);
    const smooth = effectPreview(device("Smooth", kind("Smooth"), { glide_ms: 500 }));
    expect(smooth.type).toBe("time");
    expect(effectPreview(device("Flicker", kind("Flicker"))).type).toBe("time");
  });

  // @req US-188, FR-488
  it("shows what the whole chain sends over the last 2 bars, one line per fixture", () => {
    const c = chain([sine({ depth: 100, layer: "Absolute" }), limit({ limit: 40 })]);
    const result = chainResult(state({ Front: c }), "Front", "Intensity", 0, 33);
    expect(result.fixtures.map((f) => f.name)).toEqual(["Par 1", "Par 2"]);
    expect(result.bars).toEqual([0, 0.5, 1]);
    for (const line of result.fixtures) {
      expect(Math.max(...line.points)).toBeLessThanOrEqual(40.0001);
      expect(line.now).toBe(line.points.at(-1));
    }
  });
});

describe("Parameters (US-189)", () => {
  // @req US-189, FR-472
  it("writes a speed in parts of a beat, beats or bars and keeps the beats when the tempo changes", () => {
    expect(speedLabel({ Beats: 0.5 })).toBe("1/2 beat");
    expect(speedLabel({ Beats: 1 })).toBe("1 beat");
    expect(speedLabel({ Beats: 2 })).toBe("2 beats");
    expect(speedLabel({ Beats: 4 })).toBe("1 bar");
    expect(speedLabel({ Beats: 8 })).toBe("2 bars");
    expect(speedLabel({ Seconds: 1.5 })).toBe("1.5 s");
    expect(cycleSeconds({ Beats: 2 }, 120)).toBe(1);
    expect(cycleSeconds({ Beats: 2 }, 60)).toBe(2);
    expect(cycleSeconds({ Seconds: 3 }, 60)).toBe(3);
  });

  // @req US-189, FR-043
  it("warns when a strobe or a square flashes more than 3 times per second", () => {
    expect(flashWarning(device("Strobe", kind("Strobe"), { rate: 2 }), 120)).toBe(true);
    expect(flashWarning(device("Strobe", kind("Strobe"), { rate: 1 }), 120)).toBe(false);
    expect(flashWarning(device("Square", kind("Square"), { speed: { Beats: 0.125 } }), 120)).toBe(
      true,
    );
    expect(flashWarning(sine({ speed: { Beats: 0.125 } }), 120)).toBe(false);
  });

  // @req US-189, FR-473
  it("offers the parameters of each kind of device and the fade times under more", () => {
    const names = (d: Device) => parameters(d).map((p) => p.label);
    expect(names(sine())).toEqual(["Speed", "Depth", "Spread", "Fade in", "Fade out"]);
    expect(names(device("Circle", kind("Circle")))).toEqual([
      "Speed",
      "Size",
      "Spread",
      "Fade in",
      "Fade out",
    ]);
    expect(names(device("Strobe", kind("Strobe")))).toEqual([
      "Flashes per beat",
      "On time",
      "Fade in",
      "Fade out",
    ]);
    expect(names(device("Flicker", kind("Flicker")))).toEqual(["Amount", "Fade in", "Fade out"]);
    expect(names(device("Noise", kind("Noise")))).toEqual([
      "Amount",
      "Changes per beat",
      "Fade in",
      "Fade out",
    ]);
    expect(names(device("Smooth", kind("Smooth")))).toEqual(["Glide", "Fade in", "Fade out"]);
    expect(names(limit())).toEqual(["Highest", "Fade in", "Fade out"]);
    expect(names(device("Curve", kind("Curve")))).toEqual(["Strength", "Fade in", "Fade out"]);
    expect(
      parameters(sine())
        .filter((p) => p.more)
        .map((p) => p.label),
    ).toEqual(["Fade in", "Fade out"]);
    const strobe = must(parameters(device("Strobe", kind("Strobe")))[0]);
    expect([strobe.min, strobe.max]).toEqual([1, 8]);
  });
});

describe("Acts on (US-190)", () => {
  // @req US-190, FR-474, FR-475
  it("turns the picker's choice into targets and drops channels a ticked group channel covers", () => {
    const st = state();
    const group = (n: string): Link => ({ type: "GroupChannel", group: "Front", channel: n });
    const par2 = must(st.fixtures.find((f) => f.id === 2));
    const at = (a: string) => par2.address + par2.channels.indexOf(a as never);
    expect(
      linksToTargets(
        [
          group("Intensity"),
          { type: "Channel", universe: par2.universe, channel: at("Intensity") },
          { type: "Channel", universe: par2.universe, channel: at("Red") },
        ],
        st,
        "Front",
        false,
      ),
    ).toEqual([
      { type: "GroupChannel", channel: "Intensity" },
      { type: "Channel", fixture: 2, attribute: "Red" },
    ]);
    const targets: ChainTarget[] = [
      { type: "GroupChannel", channel: "Red" },
      { type: "Channel", fixture: 2, attribute: "Red" },
    ];
    expect(linksToTargets(targetsToLinks(targets, st, "Front"), st, "Front", false)).toEqual([
      { type: "GroupChannel", channel: "Red" },
    ]);
  });

  // @req US-190, FR-550
  it("gives a movement the group and fixtures and no single channels", () => {
    const st = state();
    const links: Link[] = [
      { type: "Group", name: "Heads" },
      { type: "Fixture", fixture: 1 },
      { type: "Channel", universe: 1, channel: 1 },
    ];
    expect(linksToTargets(links, st, "Heads", true)).toEqual([
      { type: "Group" },
      { type: "Fixture", fixture: 1 },
    ]);
    expect(targetsToLinks([{ type: "Group" }], st, "Heads")).toEqual([
      { type: "Group", name: "Heads" },
    ]);
  });

  // @req US-190, FR-476, US-191, FR-478
  it("says what a device without target does and offers adds or replaces only with a target", () => {
    expect(actsOnNothing(sine({ acts_on: [] }))).toBe("only modulates other devices");
    expect(actsOnNothing(limit({ acts_on: [] }))).toBe("acts on nothing");
    expect(actsOnNothing(sine())).toBeNull();
    expect(offersLayer(sine())).toBe(true);
    expect(offersLayer(sine({ acts_on: [] }))).toBe(false);
    expect(offersLayer(limit())).toBe(false);
  });
});

describe("Modulation (US-192)", () => {
  // @req US-192, FR-483, FR-484
  it("shows the source and amount at a modulated parameter", () => {
    const saw = sine({
      id: 3,
      name: "Slow saw",
      acts_on: [],
      modulations: [{ target: 2, param: "Limit", amount: -30 }],
    });
    const c = chain([saw, limit()]);
    expect(modulationsOf(c, 2, "Limit")).toEqual([
      { source: 3, amount: -30, label: "~ Slow saw ± 30 %" },
    ]);
    expect(modulationsOf(c, 2, "Depth")).toEqual([]);
  });

  // @req US-192, FR-549
  it("finds a modulation loop and names its devices", () => {
    const a = sine({ id: 1, name: "A", modulations: [{ target: 2, param: "Depth", amount: 30 }] });
    const b = sine({ id: 2, name: "B" });
    const c = chain([a, b]);
    expect(loopPath(c, 2, 1)).toEqual(["B", "A", "B"]);
    expect(loopPath(c, 1, 1)).toEqual(["A", "A"]);
    expect(loopPath(c, 1, 2)).toBeNull();
  });
});

describe("Macros (US-193, US-194)", () => {
  // @req US-193, FR-485
  it("lists what a macro sets or 'Not mapped yet'", () => {
    const c = chain(
      [limit()],
      [
        { name: "Energy", value: 50, mappings: [{ device: 2, param: "Limit", low: 20, high: 60 }] },
        { name: "Empty", value: 0, mappings: [] },
      ],
    );
    expect(macroLabel(must(c.macros[0]), c)).toBe("Highest of Limit 20–60");
    expect(macroLabel(must(c.macros[1]), c)).toBe("Not mapped yet");
    expect(setMacroMessage("Front", "Energy", 30)).toEqual({
      type: "SetMacro",
      column: "Front",
      name: "Energy",
      value: 30,
    });
  });

  // @req US-193, FR-487
  it("shows which control on which page drives a macro", () => {
    const control: Control = {
      name: "Energy",
      kind: "Fader",
      x: 1,
      y: 1,
      w: 1,
      h: 4,
      link: { type: "Macro", column: "Front", name: "Energy" },
    };
    const s = state(
      {},
      {
        layouts: [
          { name: "Show", columns: 8, rows: 6, pages: [{ name: "Main", controls: [control] }] },
        ],
      },
    );
    expect(macroDrivers(s, "Front", "Energy")).toEqual(["Fader Energy on Main"]);
    expect(macroDrivers(s, "Front", "Other")).toEqual([]);
  });

  // @req US-194, FR-458
  it("launches clips and rows, stops columns and moves macros from controls on other pages", () => {
    const s = state();
    const button = (link: Control["link"]): Control => ({
      name: "B",
      kind: "Button",
      x: 1,
      y: 1,
      w: 1,
      h: 1,
      link,
    });
    expect(
      pressMessages(button({ type: "Clip", column: "Front", scene: "Chorus" }), s, []),
    ).toEqual([
      {
        type: "Launch",
        column: "Front",
        scene: "Chorus",
      },
    ]);
    expect(pressMessages(button({ type: "Row", scene: "Chorus" }), s, [])).toEqual([
      {
        type: "LaunchRow",
        scene: "Chorus",
      },
    ]);
    expect(pressMessages(button({ type: "StopColumn", column: "Front" }), s, [])).toEqual([
      {
        type: "StopColumn",
        column: "Front",
      },
    ]);
    const fader: Control = {
      ...button({ type: "Macro", column: "Front", name: "Energy" }),
      kind: "Fader",
    };
    expect(levelMessages(fader, s, [], 70)).toEqual([
      {
        type: "SetMacro",
        column: "Front",
        name: "Energy",
        value: 70,
      },
    ]);
  });
});

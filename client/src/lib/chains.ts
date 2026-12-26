// The device chain of a Session column on the Animations screen (ADR-0061).
// The server computes the output, the modulation and the macros; this module
// builds the messages and what the screen shows, so that it can be tested
// without the DOM. The previews here only draw: they never reach the output.
import type { Attribute } from "../protocol/Attribute";
import type { Chain } from "../protocol/Chain";
import type { ChainTarget } from "../protocol/ChainTarget";
import type { ClientMessage } from "../protocol/ClientMessage";
import type { Device } from "../protocol/Device";
import type { DeviceKind } from "../protocol/DeviceKind";
import type { Link } from "../protocol/Link";
import type { Macro } from "../protocol/Macro";
import type { MoveShape } from "../protocol/MoveShape";
import type { Param } from "../protocol/Param";
import type { Shape } from "../protocol/Shape";
import type { Speed } from "../protocol/Speed";
import { channelName } from "./channelnames";
import { cloneData } from "./clone";
import { compile, formulaError } from "./expression";
import { groupChannelLabel } from "./mixing";
import type { Spread } from "../protocol/Spread";
import type { State } from "../protocol/State";

/** At most this many devices, mappings per device and macros (FR-554). */
export const MAX_DEVICES = 16;
export const MAX_MAPPINGS = 4;
export const MAX_MACROS = 8;
/** Beats in one bar. */
const BAR = 4;

/** The formula of a new expression device (FR-490). */
export const STARTING_FORMULA = "0.5 + 0.5*sin(beat/4*TAU + i/n*TAU)";

export interface BrowserItem {
  label: string;
  kind: DeviceKind | null;
  /** False for devices that are not available yet. */
  available: boolean;
}

/** The device browser, section by section (FR-462). */
// @req FR-462
export const BROWSER: { section: string; items: BrowserItem[] }[] = [
  {
    section: "Animations",
    items: [
      { label: "Sine", kind: { type: "Animation", shape: "Sine", steps: 0 }, available: true },
      { label: "Saw", kind: { type: "Animation", shape: "Sawtooth", steps: 0 }, available: true },
      {
        label: "Triangle",
        kind: { type: "Animation", shape: "Triangle", steps: 0 },
        available: true,
      },
      { label: "Square", kind: { type: "Animation", shape: "Square", steps: 0 }, available: true },
      { label: "Steps", kind: { type: "Animation", shape: "Sawtooth", steps: 4 }, available: true },
      { label: "Random", kind: { type: "Animation", shape: "Random", steps: 0 }, available: true },
    ],
  },
  {
    section: "Movements",
    items: [
      { label: "Circle", kind: { type: "Movement", figure: "Circle" }, available: true },
      { label: "Figure eight", kind: { type: "Movement", figure: "FigureEight" }, available: true },
      { label: "Line", kind: { type: "Movement", figure: "Line" }, available: true },
    ],
  },
  {
    section: "Effects",
    items: (["Strobe", "Flicker", "Noise", "Smooth", "Limit", "Curve"] as const).map((effect) => ({
      label: effect,
      kind: { type: "Effect", effect },
      available: true,
    })),
  },
  {
    section: "Scripts",
    items: [
      {
        label: "Expression",
        kind: { type: "Expression", formula: STARTING_FORMULA, last_valid: STARTING_FORMULA },
        available: true,
      },
    ],
  },
];

const EMPTY: Chain = { devices: [], macros: [] };

/** The chain of `column`; an empty one for a column without devices (FR-460). */
// @req FR-460
export function chainOf(state: State, column: string): Chain {
  return state.session?.chains?.[column] ?? EMPTY;
}

/** The group channels of the group of `column`, in their order. */
function groupChannels(state: State, column: string) {
  return state.group_channels?.find((g) => g.group === column)?.channels ?? [];
}

/** The fixtures of the group of `column`. */
function columnFixtures(state: State, column: string) {
  const ids = state.groups.find((g) => g.name === column)?.fixtures ?? [];
  return ids
    .map((id) => state.fixtures.find((f) => f.id === id))
    .filter((f): f is State["fixtures"][number] => f !== undefined);
}

/** `name`, or `name 2`, `name 3` … if a device of `chain` has it. */
function freeName(chain: Chain, name: string): string {
  const base = name.replace(/ \d+$/, "");
  const taken = new Set(chain.devices.map((d) => d.name));
  if (!taken.has(name)) return name;
  for (let n = 2; ; n++) if (!taken.has(`${base} ${n}`)) return `${base} ${n}`;
}

/** A new device with the starting settings of FR-463: on the first group
 * channel of the column (the pan and tilt pair for a movement), relative, 2
 * beats, 50 % and no spread. The engine gives it its id. */
// @req FR-463, FR-103
export function newDevice(label: string, kind: DeviceKind, state: State, column: string): Device {
  const channels = groupChannels(state, column);
  let acts_on: ChainTarget[] = [];
  if (kind.type === "Movement") {
    const names = channels.map((c) => c.attribute);
    if (names.includes("Pan") && names.includes("Tilt")) acts_on = [{ type: "Group" }];
  } else if (channels[0]) {
    acts_on = [{ type: "GroupChannel", channel: channels[0].name }];
  }
  return {
    id: 0,
    name: freeName(chainOf(state, column), label),
    on: true,
    kind,
    acts_on,
    // A formula usually describes the whole value, so a new expression
    // device is absolute; `value` is there for relative use (FR-463).
    layer: kind.type === "Expression" ? "Absolute" : "Relative",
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
  };
}

/** The kind of a device in words (FR-467). */
// @req FR-467
export function kindLabel(device: Device): "animation" | "movement" | "effect" | "script" {
  switch (device.kind.type) {
    case "Animation":
      return "animation";
    case "Movement":
      return "movement";
    case "Effect":
      return "effect";
    case "Expression":
      return "script";
  }
}

const PARAM_LABELS: Record<Param, string> = {
  Speed: "Speed",
  Depth: "Depth",
  Spread: "Spread",
  Amount: "Amount",
  Rate: "Rate",
  OnTime: "On time",
  Glide: "Glide",
  Limit: "Highest",
  Strength: "Strength",
};

/** The name of `param` as `device` shows it. */
export function paramLabel(device: Device | undefined, param: Param): string {
  if (!device) return PARAM_LABELS[param];
  return parameters(device).find((p) => p.param === param)?.label ?? PARAM_LABELS[param];
}

// @req FR-714
function targetLabel(target: ChainTarget, state: State, column: string): string {
  const fixture = (id: number) => state.fixtures.find((f) => f.id === id)?.name ?? `Fixture ${id}`;
  switch (target.type) {
    case "GroupChannel":
      return groupChannelLabel(state, column, target.channel);
    case "Channel":
      return `${channelName(state, target.fixture, target.attribute)} of ${fixture(target.fixture)}`;
    case "Fixture":
      return fixture(target.fixture);
    case "Group":
      return "Pan and tilt";
  }
}

/** What a device does: the attributes it acts on, the parameters it
 * modulates, or "not mapped" (FR-467). */
// @req FR-467
export function describe(device: Device, chain: Chain, state: State, column = ""): string {
  if (device.acts_on.length > 0) {
    return device.acts_on.map((t) => targetLabel(t, state, column)).join(", ");
  }
  if (device.modulations.length > 0) {
    return device.modulations
      .map((m) => {
        const target = chain.devices.find((d) => d.id === m.target);
        return `${paramLabel(target, m.param)} of ${target?.name ?? "?"}`;
      })
      .join(", ");
  }
  return "not mapped";
}

export type Join =
  "adds" | "replaces" | "sets" | "processes" | "modulates" | "acts on nothing" | "off";

/** How the device at `index` joins the chain (FR-468). */
// @req FR-468
export function joinLabel(chain: Chain, index: number): Join {
  const device = chain.devices[index];
  if (!device?.on) return "off";
  if (device.acts_on.length === 0) {
    return device.modulations.length > 0 ? "modulates" : "acts on nothing";
  }
  if (device.kind.type === "Effect") return "processes";
  if (device.layer === "Relative") return "adds";
  const same = (a: ChainTarget, b: ChainTarget) => JSON.stringify(a) === JSON.stringify(b);
  const before = chain.devices
    .slice(0, index)
    .some((d) => d.on && d.acts_on.some((t) => device.acts_on.some((u) => same(t, u))));
  return before ? "replaces" : "sets";
}

/** The shape value (0 to 1) of an animation `kind` at `phase` cycles. */
export function shapeValue(kind: DeviceKind, phase: number, seed = 1): number {
  if (kind.type !== "Animation") return 0.5;
  const p = ((phase % 1) + 1) % 1;
  let value: number;
  const shape: Shape = kind.shape;
  switch (shape) {
    case "Sine":
      value = 0.5 - 0.5 * Math.cos(p * 2 * Math.PI);
      break;
    case "Sawtooth":
      value = p;
      break;
    case "Triangle":
      value = 1 - Math.abs(2 * p - 1);
      break;
    case "Square":
      value = p < 0.5 ? 1 : 0;
      break;
    case "Random": {
      const x = Math.sin((Math.floor(phase) + 1) * 12.9898 * seed) * 43758.5453;
      value = x - Math.floor(x);
      break;
    }
  }
  if (kind.steps >= 2)
    value = Math.min(Math.floor(value * kind.steps), kind.steps - 1) / (kind.steps - 1);
  return value;
}

/** The lag (in cycles) of each of `count` fixtures in `order` at a spread of
 * `spread` percent of a cycle (FR-018). */
export function lags(order: Spread, count: number, spread: number): number[] {
  const last = Math.max(count - 1, 0);
  const distance = (i: number) => Math.min(i, last - i);
  const furthest = Math.max(0, ...Array.from({ length: count }, (_, i) => distance(i)));
  const steps = Array.from({ length: count }, (_, i) => {
    switch (order) {
      case "Forward":
      case "Random":
        return i;
      case "Reverse":
        return last - i;
      case "CentreOut":
        return furthest - distance(i);
      case "OutsideIn":
      case "Mirrored":
        return distance(i);
    }
  });
  return steps.map((s) => (s * spread) / 100 / Math.max(count, 1));
}

/** Two cycles of the shape of an animation at its depth, as `samples`
 * points [x in cycles 0 to 2, y 0 to 1] (FR-469). */
// @req FR-469
export function shapePoints(device: Device, samples = 64): [number, number][] {
  return Array.from({ length: samples }, (_, k) => {
    const x = (2 * k) / (samples - 1);
    return [x, (shapeValue(device.kind, x) * device.depth) / 100] as [number, number];
  });
}

/** One dot per fixture at the point of the shape where it is at `phase`
 * (FR-469): x in cycles 0 to 1, y 0 to 1. */
// @req FR-469
export function fixtureDots(
  device: Device,
  phase: number,
  count: number,
): { x: number; y: number }[] {
  return lags(device.order, count, device.spread).map((lag) => {
    const at = phase - lag;
    const x = ((at % 1) + 1) % 1;
    return { x, y: (shapeValue(device.kind, at) * device.depth) / 100 };
  });
}

/** Pan and tilt (percent) of `figure` at `size` at `phase` cycles, around 50 %. */
function movementAt(figure: MoveShape, size: number, phase: number): [number, number] {
  const a = phase * 2 * Math.PI;
  switch (figure) {
    case "Circle":
      return [50 + size * Math.cos(a), 50 + size * Math.sin(a)];
    case "FigureEight":
      return [50 + size * Math.sin(a), 50 + (size / 2) * Math.sin(2 * a)];
    case "Line":
      return [50 + size * Math.sin(a), 50];
  }
}

/** The path of a movement at its size as `samples` points [pan, tilt] (FR-470). */
// @req FR-470
export function movementPath(figure: MoveShape, size: number, samples = 64): [number, number][] {
  return Array.from({ length: samples }, (_, k) => movementAt(figure, size, k / samples));
}

/** One dot per fixture on the path of a movement at `phase` (FR-470). */
// @req FR-470
export function movementDots(device: Device, phase: number, count: number): [number, number][] {
  const figure = device.kind.type === "Movement" ? device.kind.figure : "Circle";
  return lags(device.order, count, device.spread).map((lag) =>
    movementAt(figure, device.depth, phase - lag),
  );
}

/** A stable random number 0 to 1 for a preview. */
function noise(n: number): number {
  const x = Math.sin(n * 78.233 + 1.7) * 43758.5453;
  return x - Math.floor(x);
}

function curveOf(curve: Device["curve"], strength: number, x: number): number {
  const s = strength / 100;
  const f =
    curve === "SCurve"
      ? 3 * x * x - 2 * x * x * x
      : curve === "Square"
        ? x * x
        : curve === "Root"
          ? Math.sqrt(x)
          : x;
  return (1 - s) * x + s * f;
}

export type EffectPreview =
  | { type: "transfer"; points: [number, number][] }
  | { type: "time"; points: [number, number][]; input: [number, number][] };

/** How an effect changes a value (FR-471): limit and curve as output against
 * input (0 to 100); strobe over one bar, flicker and noise over one bar,
 * smooth as a jump with its answer, each as [beats or seconds, value]. */
// @req FR-471
export function effectPreview(device: Device, samples = 129): EffectPreview {
  const effect = device.kind.type === "Effect" ? device.kind.effect : "Limit";
  const steps = Array.from({ length: samples }, (_, k) => k / (samples - 1));
  switch (effect) {
    case "Limit":
      return {
        type: "transfer",
        points: steps.map((x) => [x * 100, Math.min(x * 100, device.limit)]),
      };
    case "Curve":
      return {
        type: "transfer",
        points: steps.map((x) => [x * 100, curveOf(device.curve, device.strength, x) * 100]),
      };
    case "Strobe": {
      const flashes = Math.max(1, Math.min(8, Math.round(device.rate)));
      // One bar from its start up to the start of the next.
      const bar = steps.map((_, k) => k / samples);
      const points = bar.map((t) => {
        const beat = t * BAR;
        const within = (((beat * flashes) % 1) + 1) % 1;
        return [beat, within < device.on_time / 100 ? 100 : 0] as [number, number];
      });
      return { type: "time", points, input: bar.map((t) => [t * BAR, 100]) };
    }
    case "Flicker": {
      const points = steps.map((t) => {
        const slot = Math.floor(t * BAR * 8);
        const dip = noise(slot) < 0.3 ? noise(slot + 99) * device.amount : 0;
        return [t * BAR, 80 * (1 - dip / 100)] as [number, number];
      });
      return { type: "time", points, input: steps.map((t) => [t * BAR, 80]) };
    }
    case "Noise": {
      const points = steps.map((t) => {
        const position = t * BAR * device.rate;
        const k = Math.floor(position);
        const f = position - k;
        const a = noise(k) * 2 - 1;
        const b = noise(k + 1) * 2 - 1;
        const s = f * f * (3 - 2 * f);
        return [t * BAR, Math.max(0, Math.min(100, 50 + (a + (b - a) * s) * device.amount))] as [
          number,
          number,
        ];
      });
      return { type: "time", points, input: steps.map((t) => [t * BAR, 50]) };
    }
    case "Smooth": {
      const glide = device.glide_ms / 1000;
      const span = Math.max(glide * 2, 1);
      const points = steps.map((t) => {
        const s = t * span - span / 4;
        if (s <= 0) return [t * span, 0] as [number, number];
        return [t * span, glide <= 0 ? 100 : Math.min(100, (s / glide) * 100)] as [number, number];
      });
      const input = steps.map((t) => [t * span, t * span < span / 4 ? 0 : 100] as [number, number]);
      return { type: "time", points, input };
    }
  }
}

/** A speed in words: parts of a beat, beats, bars or seconds (FR-472). */
// @req FR-472
export function speedLabel(speed: Speed): string {
  if ("Seconds" in speed) return `${speed.Seconds} s`;
  const beats = speed.Beats;
  if (beats < 1) return `1/${Math.round(1 / beats)} beat`;
  if (beats >= BAR && beats % BAR === 0) {
    const bars = beats / BAR;
    return `${bars} ${bars === 1 ? "bar" : "bars"}`;
  }
  return `${beats} ${beats === 1 ? "beat" : "beats"}`;
}

/** The speeds the beat control steps through (FR-472). */
export const BEAT_STEPS = [0.125, 0.25, 0.5, 1, 2, 4, 8, 16, 32, 64];

/** Seconds of one cycle at the show tempo `bpm` (FR-472). */
// @req FR-472
export function cycleSeconds(speed: Speed, bpm: number): number {
  return "Seconds" in speed ? speed.Seconds : (speed.Beats * 60) / bpm;
}

/** Whether a strobe or a stepped animation flashes more than 3 times per
 * second at the show tempo `bpm`, so that the warning of FR-043 shows. */
// @req FR-043
export function flashWarning(device: Device, bpm: number): boolean {
  if (device.kind.type === "Effect") {
    return device.kind.effect === "Strobe" && (device.rate * bpm) / 60 > 3;
  }
  if (device.kind.type !== "Animation") return false;
  const changes =
    device.kind.steps >= 2 ? device.kind.steps : device.kind.shape === "Square" ? 2 : 0;
  return changes > 0 && changes / 2 / cycleSeconds(device.speed, bpm) > 3;
}

export interface ParamControl {
  param: Param | "FadeIn" | "FadeOut";
  label: string;
  min: number;
  max: number;
  step: number;
  unit: string;
  /** Shown in the section "more" (FR-473). */
  more: boolean;
}

/** The parameters of a device, the fade times last under "more" (FR-473). */
// @req FR-473
export function parameters(device: Device): ParamControl[] {
  const p = (
    param: ParamControl["param"],
    label: string,
    min: number,
    max: number,
    step = 1,
    unit = "%",
  ) => ({
    param,
    label,
    min,
    max,
    step,
    unit,
    more: false,
  });
  const fades = [
    { ...p("FadeIn", "Fade in", 0, 10, 0.1, "s"), more: true },
    { ...p("FadeOut", "Fade out", 0, 10, 0.1, "s"), more: true },
  ];
  const speed =
    "Seconds" in device.speed
      ? p("Speed", "Speed", 0.05, 600, 0.05, "s")
      : p("Speed", "Speed", 0.125, 64, 1, "beats");
  switch (device.kind.type) {
    case "Animation":
      return [speed, p("Depth", "Depth", 0, 100), p("Spread", "Spread", 0, 100), ...fades];
    case "Movement":
      return [speed, p("Depth", "Size", 0, 100), p("Spread", "Spread", 0, 100), ...fades];
    case "Expression":
      return fades;
    case "Effect":
      switch (device.kind.effect) {
        case "Strobe":
          return [
            p("Rate", "Flashes per beat", 1, 8, 1, ""),
            p("OnTime", "On time", 0, 100),
            ...fades,
          ];
        case "Flicker":
          return [p("Amount", "Amount", 0, 100), ...fades];
        case "Noise":
          return [
            p("Amount", "Amount", 0, 100),
            p("Rate", "Changes per beat", 1, 16, 1, ""),
            ...fades,
          ];
        case "Smooth":
          return [p("Glide", "Glide", 0, 10, 0.05, "s"), ...fades];
        case "Limit":
          return [p("Limit", "Highest", 0, 100), ...fades];
        case "Curve":
          return [p("Strength", "Strength", 0, 100), ...fades];
      }
  }
}

/** The value of a parameter control of `device`. */
export function paramValue(device: Device, param: ParamControl["param"]): number {
  switch (param) {
    case "FadeIn":
      return device.fade_in_ms / 1000;
    case "FadeOut":
      return device.fade_out_ms / 1000;
    case "Speed":
      return "Seconds" in device.speed ? device.speed.Seconds : device.speed.Beats;
    case "Depth":
      return device.depth;
    case "Spread":
      return device.spread;
    case "Amount":
      return device.amount;
    case "Rate":
      return device.rate;
    case "OnTime":
      return device.on_time;
    case "Glide":
      return device.glide_ms / 1000;
    case "Limit":
      return device.limit;
    case "Strength":
      return device.strength;
  }
}

/** `device` with a parameter control set to `value`. */
export function withParam(device: Device, param: ParamControl["param"], value: number): Device {
  switch (param) {
    case "FadeIn":
      return { ...device, fade_in_ms: Math.round(value * 1000) };
    case "FadeOut":
      return { ...device, fade_out_ms: Math.round(value * 1000) };
    case "Speed":
      return {
        ...device,
        speed: "Seconds" in device.speed ? { Seconds: value } : { Beats: value },
      };
    case "Depth":
      return { ...device, depth: value };
    case "Spread":
      return { ...device, spread: value };
    case "Amount":
      return { ...device, amount: value };
    case "Rate":
      return { ...device, rate: value };
    case "OnTime":
      return { ...device, on_time: value };
    case "Glide":
      return { ...device, glide_ms: Math.round(value * 1000) };
    case "Limit":
      return { ...device, limit: value };
    case "Strength":
      return { ...device, strength: value };
  }
}

/** The targets of a device as the links the shared target picker shows
 * (FR-474, FR-475, FR-550): the column group, its group channels, fixtures
 * and single channels. */
// @req FR-474, FR-475, FR-550
export function targetsToLinks(targets: ChainTarget[], state: State, column: string): Link[] {
  const out: Link[] = [];
  for (const t of targets) {
    if (t.type === "Group") out.push({ type: "Group", name: column });
    else if (t.type === "GroupChannel")
      out.push({ type: "GroupChannel", group: column, channel: t.channel });
    else if (t.type === "Fixture") out.push({ type: "Fixture", fixture: t.fixture });
    else {
      const f = state.fixtures.find((x) => x.id === t.fixture);
      const i = f ? f.channels.indexOf(t.attribute) : -1;
      if (f && i >= 0) out.push({ type: "Channel", universe: f.universe, channel: f.address + i });
    }
  }
  return out;
}

/** The targets the picker chose, as the device stores them (FR-474, FR-475,
 * FR-550). A movement acts on the group or on fixtures; any other device on
 * group channels or single channels, so a group or fixture becomes its
 * channels. A group other than the column becomes its fixtures. */
// @req FR-474, FR-475, FR-550
export function linksToTargets(
  links: Link[],
  state: State,
  column: string,
  movement: boolean,
): ChainTarget[] {
  const out: ChainTarget[] = [];
  const fixture = (id: number) => {
    const f = state.fixtures.find((x) => x.id === id);
    if (!f) return;
    if (movement) out.push({ type: "Fixture", fixture: id });
    else for (const attribute of f.channels) out.push({ type: "Channel", fixture: id, attribute });
  };
  for (const l of links) {
    if (l.type === "Group") {
      if (l.name === column) {
        if (movement) out.push({ type: "Group" });
        else
          for (const c of groupChannels(state, column))
            out.push({ type: "GroupChannel", channel: c.name });
      } else {
        for (const id of state.groups.find((g) => g.name === l.name)?.fixtures ?? []) fixture(id);
      }
    } else if (l.type === "GroupChannel") {
      if (!movement && l.group === column) out.push({ type: "GroupChannel", channel: l.channel });
    } else if (l.type === "Fixture") fixture(l.fixture);
    else if (l.type === "Channel" && !movement) {
      const f = state.fixtures.find(
        (x) =>
          x.universe === l.universe &&
          l.channel >= x.address &&
          l.channel < x.address + x.channels.length,
      );
      const attribute = f?.channels[l.channel - (f?.address ?? 0)];
      if (f && attribute) out.push({ type: "Channel", fixture: f.id, attribute });
    }
  }
  return normaliseTargets(out, state, column);
}

/** The targets without the channels a ticked group channel covers (FR-475). */
// @req FR-475
export function normaliseTargets(
  targets: ChainTarget[],
  state: State,
  column: string,
): ChainTarget[] {
  const channels = groupChannels(state, column);
  const covered = new Set<string>();
  for (const target of targets) {
    if (target.type !== "GroupChannel") continue;
    for (const route of channels.find((c) => c.name === target.channel)?.routes ?? []) {
      if (route.attribute) covered.add(`${route.fixture}:${route.attribute}`);
    }
  }
  const out: ChainTarget[] = [];
  for (const target of targets) {
    if (target.type === "Channel" && covered.has(`${target.fixture}:${target.attribute}`)) continue;
    if (!out.some((t) => JSON.stringify(t) === JSON.stringify(target))) out.push(target);
  }
  return out;
}

/** What a device without target says about itself (FR-476). */
// @req FR-476
export function actsOnNothing(device: Device): string | null {
  if (device.acts_on.length > 0) return null;
  return device.kind.type === "Animation" ? "only modulates other devices" : "acts on nothing";
}

/** Whether a device offers "Adds" or "Replaces" (FR-478). */
// @req FR-478
export function offersLayer(device: Device): boolean {
  return device.kind.type !== "Effect" && device.acts_on.length > 0;
}

/** The modulations that reach `param` of the device `id` (FR-484). */
// @req FR-484
export function modulationsOf(
  chain: Chain,
  id: number,
  param: Param,
): { source: number; amount: number; label: string }[] {
  return chain.devices.flatMap((d) =>
    d.modulations
      .filter((m) => m.target === id && m.param === param)
      .map((m) => ({
        source: d.id,
        amount: m.amount,
        label: `~ ${d.name} ± ${Math.abs(m.amount)} %`,
      })),
  );
}

/** The value a modulated parameter has now, for the colour of FR-484: the
 * setting swung by its modulators at their phase `phases[id]`. Only drawn. */
// @req FR-484
export function modulatedNow(
  chain: Chain,
  device: Device,
  param: Param,
  phases: Map<number, number>,
): number {
  const base = paramValue(device, param);
  let swing = 0;
  for (const m of modulationsOf(chain, device.id, param)) {
    const source = chain.devices.find((d) => d.id === m.source);
    if (!source) continue;
    const value = shapeValue(source.kind, phases.get(source.id) ?? 0);
    swing += (value - 0.5) * 2 * (source.depth / 100) * (m.amount / 100);
  }
  if (param === "Speed") return base * Math.pow(2, swing);
  const control = parameters(device).find((p) => p.param === param);
  const [min, max] = [control?.min ?? 0, control?.max ?? 100];
  return Math.max(min, Math.min(max, base + swing * (max - min)));
}

/** The device names of the loop a new mapping `source → target` would close,
 * or null (FR-549). */
// @req FR-549
export function loopPath(chain: Chain, source: number, target: number): string[] | null {
  const name = (id: number) => chain.devices.find((d) => d.id === id)?.name ?? "?";
  if (source === target) return [name(source), name(source)];
  const stack: [number, number[]][] = [[target, [source, target]]];
  const seen = new Set([target]);
  for (let next = stack.pop(); next; next = stack.pop()) {
    const [at, path] = next;
    for (const m of chain.devices.find((d) => d.id === at)?.modulations ?? []) {
      if (m.target === source) return [...path, source].map(name);
      if (!seen.has(m.target)) {
        seen.add(m.target);
        stack.push([m.target, [...path, m.target]]);
      }
    }
  }
  return null;
}

/** The message naming a limit the next device, mapping of device `source` or
 * macro would pass, or null (FR-554). */
// @req FR-554
export function limitError(
  chain: Chain,
  what: "device" | "mapping" | "macro",
  source?: number,
): string | null {
  if (what === "device" && chain.devices.length >= MAX_DEVICES) {
    return `A column holds at most ${MAX_DEVICES} devices.`;
  }
  if (what === "macro" && chain.macros.length >= MAX_MACROS) {
    return `A column holds at most ${MAX_MACROS} macros.`;
  }
  if (what === "mapping") {
    const device = chain.devices.find((d) => d.id === source);
    if (device && device.modulations.length >= MAX_MAPPINGS) {
      return `A device has at most ${MAX_MAPPINGS} mappings.`;
    }
  }
  return null;
}

/** What a macro sets, or "Not mapped yet" (FR-485). */
// @req FR-485
export function macroLabel(macro: Macro, chain: Chain): string {
  if (macro.mappings.length === 0) return "Not mapped yet";
  return macro.mappings
    .map((m) => {
      const device = chain.devices.find((d) => d.id === m.device);
      return `${paramLabel(device, m.param)} of ${device?.name ?? "?"} ${m.low}–${m.high}`;
    })
    .join(", ");
}

/** The controls that drive the macro `name` of `column`, as "Fader Energy on
 * Main" (FR-487). */
// @req FR-487
export function macroDrivers(state: State, column: string, name: string): string[] {
  return state.layouts.flatMap((layout) =>
    layout.pages.flatMap((page) =>
      page.controls
        .filter((c) => c.link?.type === "Macro" && c.link.column === column && c.link.name === name)
        .map((c) => `${c.kind === "Button" ? "Button" : "Fader"} ${c.name} on ${page.name}`),
    ),
  );
}

/** The column whose chain Map opens from a Live control (FR-489). */
// @req FR-489
export function mapColumnOfLink(link: Link | null): string | undefined {
  if (!link) return undefined;
  switch (link.type) {
    case "Macro":
    case "StopColumn":
    case "Clip":
      return link.column;
    case "Attribute":
    case "Palette":
    case "GroupChannel":
      return link.group;
    case "Group":
      return link.name;
    default:
      return undefined;
  }
}

/** The column whose chain Map opens from a group channel (FR-489). */
// @req FR-489
export function mapColumnOfGroupChannel(state: State, group: string): string | undefined {
  return state.session?.columns.some((c) => c.name === group) ? group : undefined;
}

/** Changes to chains that Undo takes back, newest last (FR-547). */
// @req FR-547
export class ChainHistory {
  private steps: { column: string; before: Chain; label: string }[] = [];

  /** Notes the chain of `column` as it was before the change `label`. */
  record(column: string, before: Chain, label: string): void {
    this.steps.push({ column, before: cloneData(before), label });
    if (this.steps.length > 50) this.steps.shift();
  }

  /** The label of the change Undo takes back. */
  last(): string | undefined {
    return this.steps.at(-1)?.label;
  }

  /** The message that returns the chain to its state before the last change. */
  undo(): ClientMessage | undefined {
    const step = this.steps.pop();
    return step ? { type: "SetChain", column: step.column, chain: step.before } : undefined;
  }
}

/** The settings that can be pasted, in groups (FR-548, as FR-147). */
export type DeviceSetting =
  "shape" | "size" | "speed" | "spread" | "mode" | "fades" | "targets" | "effect";

/** `target` with the chosen settings of `from`, keeping its id and name;
 * the shape only between animations (FR-548, FR-147). */
// @req FR-548
export function pasteSettings(target: Device, from: Device, chosen: DeviceSetting[]): Device {
  const out: Device = { ...target };
  for (const setting of chosen) {
    switch (setting) {
      case "shape":
        if (target.kind.type === from.kind.type && target.kind.type !== "Effect")
          out.kind = from.kind;
        break;
      case "size":
        out.depth = from.depth;
        break;
      case "speed":
        out.speed = from.speed;
        break;
      case "spread":
        out.spread = from.spread;
        out.order = from.order;
        break;
      case "mode":
        out.layer = from.layer;
        break;
      case "fades":
        out.fade_in_ms = from.fade_in_ms;
        out.fade_out_ms = from.fade_out_ms;
        break;
      case "targets":
        if ((target.kind.type === "Movement") === (from.kind.type === "Movement"))
          out.acts_on = from.acts_on;
        break;
      case "effect":
        out.amount = from.amount;
        out.rate = from.rate;
        out.on_time = from.on_time;
        out.glide_ms = from.glide_ms;
        out.limit = from.limit;
        out.curve = from.curve;
        out.strength = from.strength;
        break;
    }
  }
  return out;
}

/** A switched-off copy of the device `id` with the next free number, to be
 * added right after it (FR-548, FR-148). */
// @req FR-548
export function duplicateDevice(
  chain: Chain,
  id: number,
): { device: Device; at: number } | undefined {
  const index = chain.devices.findIndex((d) => d.id === id);
  const original = chain.devices[index];
  if (!original) return undefined;
  const base = original.name.replace(/ \d+$/, "");
  const taken = new Set(chain.devices.map((d) => d.name));
  let n = 2;
  while (taken.has(`${base} ${n}`)) n++;
  return {
    device: {
      ...cloneData(original),
      id: 0,
      name: `${base} ${n}`,
      on: false,
      modulations: [],
    },
    at: index + 1,
  };
}

/** What the whole chain sends on `attribute`: per fixture of the column, the
 * value over the last 2 bars ending at `beatNow`, with bar lines (FR-488).
 * A drawing of the chain from the State; the server computes the output. */
// @req FR-488
export function chainResult(
  state: State,
  column: string,
  attribute: Attribute,
  beatNow: number,
  samples = 65,
): { fixtures: { name: string; points: number[]; now: number }[]; bars: number[] } {
  const chain = chainOf(state, column);
  const fixtures = columnFixtures(state, column).filter((f) => f.channels.includes(attribute));
  const bpm = state.show_tempo ?? 120;
  const span = 2 * BAR;
  const channels = groupChannels(state, column);
  const reaches = (device: Device, fixture: number) =>
    device.acts_on.some((t) => {
      if (t.type === "Channel") return t.fixture === fixture && t.attribute === attribute;
      if (t.type === "GroupChannel") {
        return channels
          .find((c) => c.name === t.channel)
          ?.routes.some((r) => r.fixture === fixture && r.attribute === attribute);
      }
      return false;
    });
  const lines = fixtures.map((fixture, index) => {
    const base = fixture.levels[attribute] ?? 0;
    const points = Array.from({ length: samples }, (_, k) => {
      const beat = beatNow - span + (span * k) / (samples - 1);
      let value = base;
      for (const device of chain.devices) {
        if (!device.on || !reaches(device, fixture.id)) continue;
        if (device.kind.type === "Animation") {
          const cycle = cycleSeconds(device.speed, bpm) * (bpm / 60);
          const lag = lags(device.order, fixtures.length, device.spread)[index] ?? 0;
          const v = shapeValue(device.kind, beat / cycle - lag);
          const depth = device.depth / 100;
          if (device.layer === "Absolute") value = depth * 100 * v;
          else if (attribute === "Intensity") value = value * (1 - depth * v);
          else value = Math.max(0, Math.min(100, value + depth * 100 * (v - 0.5)));
        } else if (device.kind.type === "Expression") {
          const program = compile(runningFormula(device.kind));
          const result = program.ok
            ? program.formula.level({
                t: (beat * 60) / bpm,
                beat,
                i: index,
                n: fixtures.length,
                value: value / 100,
              })
            : null;
          if (result !== null) {
            value =
              device.layer === "Absolute"
                ? result * 100
                : Math.max(0, Math.min(100, value + (result - 0.5) * 100));
          }
        } else if (device.kind.type === "Effect") {
          const effect = device.kind.effect;
          if (effect === "Limit") value = Math.min(value, device.limit);
          else if (effect === "Curve")
            value = curveOf(device.curve, device.strength, value / 100) * 100;
          else if (effect === "Strobe") {
            const within = (((beat * Math.round(device.rate)) % 1) + 1) % 1;
            if (within >= device.on_time / 100) value = 0;
          }
        }
      }
      return value;
    });
    return { name: fixture.name, points, now: points.at(-1) ?? base };
  });
  return { fixtures: lines, bars: [0, 0.5, 1] };
}

// ---- expression device ------------------------------------------------------

/** The device `device` with the formula text `text`: a valid text is also
 * the last valid formula, a refused one is kept beside the last valid
 * formula, which keeps running (FR-494, FR-495, FR-551). */
// @req FR-494, FR-495, FR-551
export function withFormula(device: Device, text: string): Device {
  if (device.kind.type !== "Expression") return device;
  const valid = compile(text).ok ? text : device.kind.last_valid;
  return { ...device, kind: { type: "Expression", formula: text, last_valid: valid } };
}

/** The message under the formula field, empty for a valid text (FR-494). */
export function formulaMessage(device: Device): string {
  return device.kind.type === "Expression" ? formulaError(device.kind.formula) : "";
}

/** The formula of `kind` that runs: the text, or the last valid one
 * while the text is refused (FR-495). */
export function runningFormula(kind: { formula: string; last_valid: string }): string {
  return compile(kind.formula).ok ? kind.formula : kind.last_valid;
}

export interface FormulaPlot {
  /** One line per fixture the device acts on, 0 to 1 at each point; a
   * point where the formula gives no number is null (FR-496). */
  lines: (number | null)[][];
  /** Time of the points in beats, from 0 to 2 bars. */
  beats: number[];
}

/** The result of a formula over 2 bars at `bpm`, one line per fixture
 * (FR-497). A device that is relative shows the value 0.5 on its left. */
// @req FR-497
export function formulaPlot(
  formula: string,
  fixtures: number,
  bpm: number,
  samples = 64,
  left = 0.5,
): FormulaPlot {
  const compiled = compile(formula);
  const n = Math.max(1, fixtures);
  const beats = Array.from({ length: samples }, (_, k) => (2 * BAR * k) / (samples - 1));
  if (!compiled.ok) return { lines: [], beats };
  const lines = Array.from({ length: n }, (_, i) =>
    beats.map((beat) => compiled.formula.level({ t: (beat * 60) / bpm, beat, i, n, value: left })),
  );
  return { lines, beats };
}

// ---- messages ---------------------------------------------------------------

// @req FR-462
export function addDeviceMessage(
  column: string,
  device: Device,
  at: number | null = null,
): ClientMessage {
  return { type: "AddDevice", column, device, at };
}

// @req FR-464, FR-473
export function updateDeviceMessage(column: string, device: Device): ClientMessage {
  return { type: "UpdateDevice", column, device };
}

// @req FR-465
export function moveDeviceMessage(column: string, id: number, to: number): ClientMessage {
  return { type: "MoveDevice", column, id, to };
}

// @req FR-466
export function removeDeviceMessage(column: string, id: number): ClientMessage {
  return { type: "RemoveDevice", column, id };
}

// @req FR-483
export function modulationMessage(
  column: string,
  source: number,
  target: number,
  param: Param,
  amount: number | null,
): ClientMessage {
  return { type: "SetModulation", column, source, target, param, amount };
}

// @req FR-485
export function setMacroMessage(column: string, name: string, value: number): ClientMessage {
  return { type: "SetMacro", column, name, value };
}

// @req FR-546
export function savePresetMessage(column: string, name: string): ClientMessage {
  return { type: "SavePreset", column, name };
}

// @req FR-546
export function addPresetMessage(column: string, name: string): ClientMessage {
  return { type: "AddPreset", column, name };
}

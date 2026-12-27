// The logic of the effect definition editor (docs/prototypes/effects): the
// catalogue of steps, the lanes of a definition, its edits, the cells of the
// lanes area, the collapsed summaries, the curves and the instances. Free of
// the DOM; the server checks every definition again.
//
// @req FR-800, FR-801, FR-805, FR-807, FR-808, FR-809, FR-810, FR-811
// @req FR-812, FR-813, FR-960, FR-961, FR-816, FR-823, FR-824, FR-825, FR-827, FR-978
// @req FR-977, FR-831, FR-834, FR-835, FR-979
import { channelChoice, drivesGroupChannel, instanceChannels, instanceLanes } from "./mixing";
import type { Attribute } from "../protocol/Attribute";
import type { ClientMessage } from "../protocol/ClientMessage";
import type { Control } from "../protocol/Control";
import type { Layout } from "../protocol/Layout";
import type { EffectConnection } from "../protocol/EffectConnection";
import type { EffectDefinition } from "../protocol/EffectDefinition";
import type { EffectInstance } from "../protocol/EffectInstance";
import type { EffectPreviewReport } from "../protocol/EffectPreviewReport";
import type { EffectSetting } from "../protocol/EffectSetting";
import type { EffectStep } from "../protocol/EffectStep";
import type { EffectChannel } from "../protocol/EffectChannel";
import type { EffectChoice } from "../protocol/EffectChoice";
import type { EffectTarget } from "../protocol/EffectTarget";
import type { EffectWrite } from "../protocol/EffectWrite";
import type { LaneType } from "../protocol/LaneType";
import type { State } from "../protocol/State";
import type { StepKind } from "../protocol/StepKind";

export const MAX_STEPS = 16;
export const MAX_LANES = 24;
/** The most lanes a Random step writes. */
export const MAX_RANDOM_WRITES = 8;

export type Result<T> = { value: T } | { error: string };

// ---- the catalogue of steps ---------------------------------------------

export interface SettingSpec {
  name: string;
  label: string;
  range: "Number" | "Time" | "Switch" | "Choice";
  default: number;
  low?: number;
  high?: number;
  choices?: string[];
}

export type StepGroup = "Make" | "Change" | "Distribute" | "Time" | "Script";

export interface StepInfo {
  title: string;
  group: StepGroup;
  what: string;
  /** What it writes, in the words of the step library. */
  result: string;
  /** How many lanes it writes; null for any number. */
  writes: number | null;
  /** The names of the lanes it adds. */
  lanes: string[];
  settings: SettingSpec[];
}

const label = (name: string) => (name.charAt(0).toUpperCase() + name.slice(1)).replace("_", " ");
const span = (name: string, low: number, high: number, value: number): SettingSpec => ({
  name,
  label: label(name),
  range: "Number",
  low,
  high,
  default: value,
});
const share = (name: string, value = 0) => span(name, 0, 1, value);
const time = (name: string, low: number, high: number, value: number): SettingSpec => ({
  ...span(name, low, high, value),
  range: "Time",
});
const choice = (name: string, choices: string[]): SettingSpec => ({
  name,
  label: label(name),
  range: "Choice",
  choices,
  default: 0,
});
const toggle = (name: string): SettingSpec => ({
  name,
  label: label(name),
  range: "Switch",
  default: 0,
});
const CLOCKS = ["Beats", "Seconds"];
const info = (
  title: string,
  group: StepGroup,
  what: string,
  result: string,
  lanes: string[],
  settings: SettingSpec[],
  writes: number | null = lanes.length,
): StepInfo => ({ title, group, what, result, lanes, settings, writes });

/** The steps of the engine; `tests/data/effect-steps.json` holds both to the same list. */
export const STEPS: Record<StepKind, StepInfo> = {
  Clock: info(
    "Clock",
    "Make",
    "A phase from 0 to 1 that repeats: the heartbeat of most effects.",
    "+ Phase · Number 0–1",
    ["Phase"],
    [
      time("cycle", 0.05, 64, 4),
      choice("clock", CLOCKS),
      choice("direction", ["Forward", "Backward", "Ping-pong"]),
      share("offset"),
    ],
  ),
  Wave: info(
    "Wave",
    "Make",
    "Turns a phase into a shape: sine, triangle, ramp up or down, square, pulse.",
    "+ Wave · Number 0–1",
    ["Wave"],
    [
      share("phase"),
      choice("shape", ["Sine", "Triangle", "Ramp up", "Ramp down", "Square", "Pulse"]),
      share("duty", 0.5),
    ],
  ),
  Steps: info(
    "Steps",
    "Make",
    "Steps through a list of values, like a small sequencer.",
    "+ Steps · DMX 8",
    ["Steps"],
    [share("phase"), share("glide")],
  ),
  Random: info(
    "Random",
    "Make",
    "A new random value per beat or per cycle, different per fixture.",
    "+ Random · Number 0–1",
    ["Random"],
    [
      span("rate", 0, 16, 1),
      choice("clock", CLOCKS),
      share("smooth"),
      { name: "per_fixture", label: "Per fixture", range: "Switch", default: 1 },
    ],
    // One lane when it is added; more can be chosen (FR-918).
    null,
  ),
  ColourList: info(
    "Colour list",
    "Make",
    "Colours over the phase, cut or faded.",
    "+ Colour · R G B",
    ["Red", "Green", "Blue"],
    [share("phase"), choice("blend", ["Cut", "Fade"]), share("mix", 1)],
  ),
  Hue: info(
    "Hue",
    "Make",
    "Rainbow: turns a number into a colour around the colour wheel.",
    "+ Colour · R G B",
    ["Red", "Green", "Blue"],
    [share("hue"), share("saturation", 1), share("brightness", 1)],
  ),
  Shape: info(
    "Shape",
    "Make",
    "A movement figure: circle, eight, line, square, triangle.",
    "+ Pan, + Tilt · DMX 16",
    ["Pan", "Tilt"],
    [
      share("phase"),
      choice("figure", ["Circle", "Eight", "Line", "Square", "Triangle"]),
      share("size", 0.5),
      share("centre_pan", 0.5),
      share("centre_tilt", 0.5),
      share("rotation"),
    ],
  ),
  Value: info(
    "Value",
    "Make",
    "A fixed value as a new lane, e.g. a gobo while the effect runs.",
    "+ Value · DMX 8",
    ["Value"],
    [share("value")],
  ),
  Map: info(
    "Map",
    "Change",
    "Input on X, output on Y: draw any curve with points; presets for ease, S-curve, steps.",
    "changes In, or + new lane",
    ["Map"],
    [share("in"), choice("mode", ["Smooth", "Linear", "Steps"])],
  ),
  Range: info(
    "Range",
    "Change",
    "Maps 0–1 between Low and High; swap them to invert.",
    "changes In, or + new lane",
    ["Range"],
    [share("in"), share("low"), share("high", 1)],
  ),
  Curve: info(
    "Curve",
    "Change",
    "Bends the response: ease in, ease out, S-curve, exponential.",
    "changes In, or + new lane",
    ["Curve"],
    [
      share("in"),
      choice("curve", ["Ease in", "Ease out", "S-curve", "Exponential"]),
      share("strength", 0.5),
    ],
  ),
  Math: info(
    "Math",
    "Change",
    "Add, subtract, multiply, min, max or average of two lanes.",
    "changes A, or + new lane",
    ["Math"],
    [
      share("a"),
      share("b"),
      choice("operation", ["Add", "Subtract", "Multiply", "Minimum", "Maximum", "Average"]),
    ],
  ),
  Smooth: info(
    "Smooth",
    "Change",
    "Glides changes over time, so jumps become fades.",
    "changes In, or + new lane",
    ["Smooth"],
    [share("in"), time("up", 0, 60, 0), time("down", 0, 60, 0)],
  ),
  Blend: info(
    "Blend",
    "Change",
    "Crossfades between two lanes, e.g. two colours.",
    "+ new lane",
    ["Blend"],
    [share("a"), share("b"), share("amount", 0.5)],
  ),
  Limit: info(
    "Limit",
    "Change",
    "Keeps a lane between a lowest and a highest value.",
    "changes In, or + new lane",
    ["Limit"],
    [share("in"), share("lowest"), share("highest", 1)],
  ),
  Snap: info(
    "Snap",
    "Change",
    "Rounds to a number of levels, e.g. 4 steps.",
    "changes In, or + new lane",
    ["Snap"],
    [share("in"), span("levels", 2, 256, 4)],
  ),
  Pattern: info(
    "Pattern",
    "Distribute",
    "Picks fixtures: odd or even, every n-th, halves, blocks.",
    "+ Mask · Switch per fixture",
    ["Mask"],
    [
      choice("pattern", ["Odd", "Even", "Every n-th", "Halves", "Blocks"]),
      span("size", 1, 32, 2),
      toggle("invert"),
    ],
  ),
  Spread: info(
    "Spread",
    "Distribute",
    "Gives each fixture its own phase offset.",
    "Phase per fixture",
    ["Spread"],
    [share("phase"), share("amount", 1), span("wings", 1, 8, 1)],
  ),
  Hold: info(
    "Hold",
    "Time",
    "Keeps a value until a trigger or the next beat or bar.",
    "changes In, or + new lane",
    ["Hold"],
    [share("in"), choice("when", ["Next beat", "Next bar", "Trigger"]), toggle("trigger")],
  ),
  Delay: info(
    "Delay",
    "Time",
    "Delays a lane by beats or seconds; with Spread it echoes.",
    "changes In, or + new lane",
    ["Delay"],
    [share("in"), time("time", 0, 16, 1), choice("clock", CLOCKS)],
  ),
  Trigger: info(
    "Trigger",
    "Time",
    "A Switch on each beat or bar, or when a lane passes a level.",
    "+ Trigger · Switch",
    ["Trigger"],
    [share("in"), choice("every", ["Beat", "Bar", "Level"]), share("level", 0.5)],
  ),
  Envelope: info(
    "Envelope",
    "Time",
    "A hit that rises and falls when a Switch fires, e.g. a button.",
    "+ Envelope · Number",
    ["Envelope"],
    [
      toggle("trigger"),
      time("attack", 0, 60, 0.1),
      time("hold", 0, 60, 0.2),
      time("release", 0, 60, 0.5),
    ],
  ),
  Script: info(
    "Script",
    "Script",
    "One formula per lane, when no step fits.",
    "one formula per lane",
    ["Script"],
    [],
    null,
  ),
};

// ---- lanes --------------------------------------------------------------

export interface Lane {
  name: string;
  kind: LaneType;
}

const UNIT: LaneType = { type: "Number", low: 0, high: 1 };

const steps = (d: EffectDefinition): EffectStep[] => d.steps ?? [];

/** The type of the lane a step adds, as the server derives it (FR-804). */
export function addedType(step: EffectStep, lanes: Lane[]): LaneType {
  const read = (setting: string) =>
    lanes.find((l) => l.name === step.settings?.[setting]?.lane)?.kind;
  switch (step.kind) {
    case "Steps":
    case "ColourList":
    case "Hue":
    case "Value":
      return { type: "Dmx8" };
    case "Shape":
      return { type: "Dmx16" };
    case "Pattern":
    case "Trigger":
      return { type: "Switch" };
    case "Spread":
      return read("phase") ?? UNIT;
    case "Map":
    case "Range":
    case "Curve":
    case "Smooth":
    case "Limit":
    case "Snap":
    case "Hold":
    case "Delay":
      return read("in") ?? UNIT;
    case "Math":
    case "Blend":
      return read("a") ?? UNIT;
    default:
      return UNIT;
  }
}

/** The lanes before the step at `place`; the number of steps gives all. */
export function lanesAt(d: EffectDefinition, place: number): Lane[] {
  const lanes: Lane[] = d.inputs.map((i) => ({ name: i.name, kind: i.kind }));
  for (const step of steps(d).slice(0, place)) {
    const before = [...lanes];
    for (const write of step.writes) {
      if (write.new && write.lane !== null) {
        lanes.push({ name: write.lane, kind: write.kind ?? addedType(step, before) });
      }
    }
  }
  return lanes;
}

const allLanes = (d: EffectDefinition) => lanesAt(d, steps(d).length);

export function typeText(kind: LaneType): string {
  switch (kind.type) {
    case "Dmx8":
      return "DMX 8";
    case "Dmx16":
      return "DMX 16";
    case "Number":
      return `Number ${kind.low}–${kind.high}`;
    case "Time":
      return `Time · ${kind.unit.toLowerCase()}`;
    default:
      return "Switch";
  }
}

/** The colour of a lane's line (prototype: DMX, Number, Time). */
export function laneColour(kind: LaneType): string {
  switch (kind.type) {
    case "Dmx8":
      return "#8ab8ff";
    case "Dmx16":
      return "#6f9cf0";
    case "Number":
      return "#c792ea";
    case "Time":
      return "#5fd4c4";
    default:
      return "#a0a8b4";
  }
}

export function range(kind: LaneType): [number, number] {
  switch (kind.type) {
    case "Dmx8":
      return [0, 255];
    case "Dmx16":
      return [0, 65535];
    case "Number":
      return [kind.low, kind.high];
    case "Time":
      return [0, 64];
    default:
      return [0, 1];
  }
}

export function normalise(kind: LaneType, value: number): number {
  const [low, high] = range(kind);
  return high === low ? 0 : Math.min(1, Math.max(0, (value - low) / (high - low)));
}

/** A live value of a lane as the lanes area writes it. */
export function valueText(kind: LaneType, value: number): string {
  if (kind.type === "Switch") return value > 0.5 ? "on" : "off";
  if (kind.type === "Dmx8" || kind.type === "Dmx16") return String(Math.round(value));
  return Math.abs(value) < 10 ? value.toFixed(2) : String(Math.round(value));
}

// ---- settings -----------------------------------------------------------

export function specOf(step: EffectStep, setting: string): SettingSpec | undefined {
  return STEPS[step.kind].settings.find((s) => s.name === setting);
}

/** The fixed value of a setting of a step, or its default. */
export function fixedValue(step: EffectStep, spec: SettingSpec): number {
  return step.settings?.[spec.name]?.value ?? spec.default;
}

/** The fixed value of a setting in the words of the step header. */
export function fixedText(step: EffectStep, spec: SettingSpec): string {
  const value = fixedValue(step, spec);
  if (spec.range === "Choice") return spec.choices?.[Math.round(value)] ?? String(value);
  if (spec.range === "Switch") return value > 0.5 ? "on" : "off";
  if (spec.range === "Time") {
    const clock = STEPS[step.kind].settings.find((s) => s.name === "clock");
    const beats =
      (step.kind === "Clock" || step.kind === "Delay") &&
      clock &&
      Math.round(fixedValue(step, clock)) === 0;
    return `${value} ${beats ? "beats" : "s"}`;
  }
  if (spec.low === 0 && spec.high === 1) return `${Math.round(value * 100)} %`;
  return String(value);
}

/** The steps with the step at `place` changed by `change`. */
function changeStep(
  d: EffectDefinition,
  place: number,
  change: (step: EffectStep) => EffectStep,
): EffectDefinition {
  return { ...d, steps: steps(d).map((s, k) => (k === place ? change(s) : s)) };
}

function withSetting(
  d: EffectDefinition,
  place: number,
  setting: string,
  make: (current: EffectSetting) => EffectSetting,
): EffectDefinition {
  return changeStep(d, place, (step) => {
    const spec = specOf(step, setting);
    const current = step.settings?.[setting] ?? { value: spec?.default ?? 0 };
    return { ...step, settings: { ...step.settings, [setting]: make(current) } };
  });
}

/** A new fixed value; a lane that is read stays. */
export function setFixed(
  d: EffectDefinition,
  place: number,
  setting: string,
  value: number,
): EffectDefinition {
  return withSetting(d, place, setting, ({ lane }) =>
    lane === undefined ? { value } : { value, lane },
  );
}

/** Lets the setting read `lane`, or its kept fixed value with null (FR-805). */
export function setSource(
  d: EffectDefinition,
  place: number,
  setting: string,
  lane: string | null,
): EffectDefinition {
  return withSetting(d, place, setting, ({ value }) =>
    lane === null ? { value } : { value, lane },
  );
}

export interface SourceOption {
  lane: string;
  type: string;
  colour: string;
  current: boolean;
}

/** The lanes a setting of the step at `place` can read (FR-805). */
export function sourceOptions(d: EffectDefinition, place: number, setting: string): SourceOption[] {
  const current = steps(d)[place]?.settings?.[setting]?.lane;
  return lanesAt(d, place).map((l) => ({
    lane: l.name,
    type: typeText(l.kind),
    colour: laneColour(l.kind),
    current: l.name === current,
  }));
}

export interface SettingRef {
  step: number;
  setting: string;
}

/** Every setting that can read `lane` at its place (FR-807). */
export function dropSettings(d: EffectDefinition, lane: string): SettingRef[] {
  return steps(d).flatMap((step, k) =>
    lanesAt(d, k).some((l) => l.name === lane)
      ? STEPS[step.kind].settings.map((s) => ({ step: k, setting: s.name }))
      : [],
  );
}

/** The lanes that the port of a setting can be dragged to. */
export function moveDropLanes(d: EffectDefinition, place: number, setting: string): string[] {
  const current = steps(d)[place]?.settings?.[setting]?.lane;
  return lanesAt(d, place)
    .map((l) => l.name)
    .filter((n) => n !== current);
}

// ---- inputs -------------------------------------------------------------

const RESERVED = [
  "t",
  "beat",
  "i",
  "n",
  "value",
  "pi",
  "PI",
  "TAU",
  "sin",
  "cos",
  "abs",
  "min",
  "max",
  "floor",
  "sqrt",
  "pow",
  "clamp",
  "noise",
  "if",
];

/** Why `name` cannot be a new lane, or an empty string. */
export function laneNameError(d: EffectDefinition, name: string): string {
  if (!name.trim()) return "a lane needs a name";
  if (RESERVED.includes(name))
    return `'${name}' is a word of the formulas; choose another lane name`;
  if (allLanes(d).some((l) => l.name === name)) return `there is already a lane '${name}'`;
  return "";
}

/** `base`, or `base 2`, `base 3` … where it is taken. */
export function freeName(taken: string[], base: string): string {
  let name = base;
  for (let k = 2; taken.includes(name); k++) name = `${base} ${k}`;
  return name;
}

export function newDefinition(name: string): EffectDefinition {
  return {
    name,
    inputs: [{ name: "Value", kind: { type: "Dmx8" }, default: 0 }],
    outputs: [{ name: "Value", lane: "Value" }],
  };
}

/** An input under a name no other lane has (FR-801). */
export function addInput(
  d: EffectDefinition,
  name: string,
  kind: LaneType,
  value = 0,
): Result<EffectDefinition> {
  const trimmed = name.trim();
  const error = laneNameError(d, trimmed);
  if (error) return { error };
  if (kind.type === "Number" && !(kind.low < kind.high))
    return { error: "the lowest value has to be below the highest" };
  const [low, high] = range(kind);
  const input = { name: trimmed, kind, default: Math.min(high, Math.max(low, value)) };
  return { value: { ...d, inputs: [...d.inputs, input] } };
}

export type BuiltInChoice = "Tempo" | "Fixture" | "Position" | "Before";

/** The built-in inputs, added by hand; Fixture brings index and count (FR-979). */
export function addBuiltin(d: EffectDefinition, which: BuiltInChoice): Result<EffectDefinition> {
  const inputs =
    which === "Tempo"
      ? [
          {
            name: "Tempo",
            kind: { type: "Number" as const, low: 40, high: 240 },
            default: 120,
            builtin: "Tempo" as const,
          },
        ]
      : which === "Before"
        ? [
            {
              name: "Before",
              kind: { type: "Dmx8" as const },
              default: 0,
              builtin: "Before" as const,
            },
          ]
        : which === "Position"
          ? [
              {
                name: "Position",
                kind: { type: "Number" as const, low: 0, high: 1 },
                default: 0,
                builtin: "Position" as const,
              },
            ]
          : (["Fixture", "Count"] as const).map((name) => ({
            name,
            kind: { type: "Number" as const, low: 0, high: 255 },
            default: 0,
            builtin: name,
          }));
  if (inputs.some((i) => d.inputs.some((other) => other.builtin === i.builtin)))
    return { error: `the input ${which} is there already` };
  for (const input of inputs) {
    const error = laneNameError(d, input.name);
    if (error) return { error };
  }
  return { value: { ...d, inputs: [...d.inputs, ...inputs] } };
}

/** A new input named after the setting, holding its fixed value, and read by it. */
export function promoteSetting(
  d: EffectDefinition,
  place: number,
  setting: string,
): EffectDefinition {
  const step = steps(d)[place];
  const spec = step && specOf(step, setting);
  if (!step || !spec) return d;
  const name = freeName(
    allLanes(d).map((l) => l.name),
    spec.label,
  );
  const kind: LaneType =
    spec.range === "Switch"
      ? { type: "Switch" }
      : spec.range === "Time"
        ? { type: "Time", unit: fixedText(step, spec).endsWith("beats") ? "Beats" : "Seconds" }
        : {
            type: "Number",
            low: spec.low ?? 0,
            high: spec.high ?? Math.max(1, (spec.choices?.length ?? 2) - 1),
          };
  const added = addInput(d, name, kind, fixedValue(step, spec));
  return "error" in added ? d : setSource(added.value, place, setting, name);
}

// ---- steps --------------------------------------------------------------

const RED = { Colour: { red: 100, green: 0, blue: 0 } };
const BLUE = { Colour: { red: 0, green: 0, blue: 100 } };

/** A new step at the end, with lanes of its own. */
export function addStep(d: EffectDefinition, kind: StepKind): EffectDefinition {
  const list = steps(d);
  if (list.length >= MAX_STEPS) return d;
  const taken = allLanes(d).map((l) => l.name);
  const writes: EffectWrite[] = STEPS[kind].lanes.map((base) => {
    const lane = freeName([...taken, ...RESERVED], base);
    taken.push(lane);
    const write: EffectWrite = { lane, new: true };
    return kind === "Script" ? { ...write, formula: { text: "0", last_valid: "0" } } : write;
  });
  const step: EffectStep = {
    id: list.reduce((max, s) => Math.max(max, s.id), 0) + 1,
    kind,
    writes,
  };
  if (kind === "Map") {
    step.points = [
      [0, 0],
      [1, 1],
    ];
  }
  if (kind === "Steps") step.values = [0, 1];
  if (kind === "ColourList") step.colours = [RED, BLUE];
  return { ...d, steps: [...list, step] };
}

export function removeStep(d: EffectDefinition, place: number): EffectDefinition {
  const removed = steps(d)[place];
  if (!removed) return d;
  const gone = removed.writes.flatMap((w) => (w.new && w.lane !== null ? [w.lane] : []));
  const rest = { ...d, steps: steps(d).filter((_, k) => k !== place) };
  return gone.reduce(unsetLane, rest);
}

/** Marks every use of a lane that is gone as unset, as the server does (FR-808). */
function unsetLane(d: EffectDefinition, lane: string): EffectDefinition {
  return {
    ...d,
    steps: steps(d).map((step) => ({
      ...step,
      settings: Object.fromEntries(
        Object.entries(step.settings ?? {}).map(([name, s]) => [
          name,
          s && s.lane === lane ? { value: s.value, unset: true } : (s as EffectSetting),
        ]),
      ),
      writes: step.writes.map((w) => (w.lane === lane ? { ...w, lane: null, new: false } : w)),
    })),
    outputs: d.outputs.map((o) => (o.lane === lane ? { ...o, lane: null } : o)),
  };
}

export function moveStep(d: EffectDefinition, from: number, to: number): EffectDefinition {
  const list = [...steps(d)];
  const [step] = list.splice(from, 1);
  if (!step) return d;
  list.splice(to, 0, step);
  return { ...d, steps: list };
}

export function toggleBypass(d: EffectDefinition, place: number): EffectDefinition {
  return changeStep(d, place, ({ bypass, ...step }) => (bypass ? step : { ...step, bypass: true }));
}

export function patchStep(
  d: EffectDefinition,
  place: number,
  patch: Partial<EffectStep>,
): EffectDefinition {
  return changeStep(d, place, (step) => ({ ...step, ...patch }));
}

/** The lane a step writes: an existing one, or with `add` a new one of that name. */
export function setWrite(
  d: EffectDefinition,
  place: number,
  index: number,
  lane: string,
  add: boolean,
): EffectDefinition {
  return changeStep(d, place, (step) => ({
    ...step,
    writes: step.writes.map((w, k) => {
      if (k !== index) return w;
      const next: EffectWrite = { ...w, lane };
      delete next.new;
      if (!add) delete next.kind;
      return add ? { ...next, new: true } : next;
    }),
  }));
}

// ---- the lanes a Random step writes (FR-918) ------------------------------

/** The name of the new lane that the write at `index` adds, if it adds one. */
export function addedByWrite(d: EffectDefinition, place: number, index: number): string | null {
  const write = steps(d)[place]?.writes[index];
  return write?.new ? write.lane : null;
}

/** The lanes before the step that no other write of it takes. */
export function writeOptions(d: EffectDefinition, place: number, index: number): string[] {
  const others = steps(d)[place]?.writes.filter((_, k) => k !== index) ?? [];
  return lanesAt(d, place)
    .map((l) => l.name)
    .filter((name) => !others.some((w) => !w.new && w.lane === name));
}

/** A free name for another lane that a Random step adds. */
function randomName(d: EffectDefinition): string {
  return freeName([...allLanes(d).map((l) => l.name), ...RESERVED], "Random");
}

/** One more new lane for a Random step, while it has room. */
// @req FR-918
export function addWrite(d: EffectDefinition, place: number): EffectDefinition {
  const step = steps(d)[place];
  if (!step || step.writes.length >= MAX_RANDOM_WRITES) return d;
  const writes = [...step.writes, { lane: randomName(d), new: true }];
  return patchStep(d, place, { writes });
}

/** Writes `choice`, a lane before the step or "+new", at `index`. A lane that
 *  the write added before is gone, and its uses are unset (FR-808). */
// @req FR-918
export function chooseWrite(
  d: EffectDefinition,
  place: number,
  index: number,
  choice: string,
): EffectDefinition {
  const gone = addedByWrite(d, place, index);
  if (choice === "+new") {
    return gone === null ? setWrite(d, place, index, randomName(d), true) : d;
  }
  const next = setWrite(d, place, index, choice, false);
  return gone === null ? next : unsetLane(next, gone);
}

/** Stops writing one lane; a step keeps at least one. */
// @req FR-918
export function removeWrite(d: EffectDefinition, place: number, index: number): EffectDefinition {
  const step = steps(d)[place];
  if (!step || step.writes.length < 2) return d;
  const gone = addedByWrite(d, place, index);
  const next = patchStep(d, place, { writes: step.writes.filter((_, k) => k !== index) });
  return gone === null ? next : unsetLane(next, gone);
}

/** Renames the lane a step adds, and everything that reads it. */
export function renameLane(
  d: EffectDefinition,
  from: string,
  to: string,
): Result<EffectDefinition> {
  const name = to.trim();
  if (name === from) return { value: d };
  const error = laneNameError(d, name);
  if (error) return { error };
  const swap = (lane: string | null) => (lane === from ? name : lane);
  return {
    value: {
      ...d,
      inputs: d.inputs.map((i) => (i.name === from ? { ...i, name } : i)),
      steps: steps(d).map((step) => ({
        ...step,
        settings: Object.fromEntries(
          Object.entries(step.settings ?? {}).map(([key, s]) => [
            key,
            s && s.lane === from ? { ...s, lane: name } : (s as EffectSetting),
          ]),
        ),
        writes: step.writes.map((w) => ({ ...w, lane: swap(w.lane) })),
      })),
      outputs: d.outputs.map((o) => ({ ...o, lane: swap(o.lane) })),
    },
  };
}

// ---- outputs ------------------------------------------------------------

function nameTaken(d: EffectDefinition, lane: string, name: string): string {
  const other = d.outputs.find((o) => o.name === name && o.lane !== lane);
  return other
    ? `the output name '${name}' is already used by the output of lane '${other.lane ?? "<unset>"}'`
    : "";
}

/** Publishes `lane` under `name` (FR-809). */
export function publishLane(
  d: EffectDefinition,
  lane: string,
  name: string,
): Result<EffectDefinition> {
  if (!name.trim()) return { error: "an output needs a name" };
  const error = nameTaken(d, lane, name.trim());
  if (error) return { error };
  return { value: { ...d, outputs: [...d.outputs, { name: name.trim(), lane }] } };
}

export function renameOutput(
  d: EffectDefinition,
  lane: string,
  name: string,
): Result<EffectDefinition> {
  if (!name.trim()) return { error: "an output needs a name" };
  const error = nameTaken(d, lane, name.trim());
  if (error) return { error };
  return {
    value: {
      ...d,
      outputs: d.outputs.map((o) => (o.lane === lane ? { ...o, name: name.trim() } : o)),
    },
  };
}

export function unpublish(d: EffectDefinition, lane: string): EffectDefinition {
  return { ...d, outputs: d.outputs.filter((o) => o.lane !== lane) };
}

/** Removes an output whose lane is gone. */
export function removeOutput(d: EffectDefinition, name: string): EffectDefinition {
  return { ...d, outputs: d.outputs.filter((o) => o.name !== name) };
}

// ---- uses and warnings --------------------------------------------------

function formulaReads(write: EffectWrite, lane: string): boolean {
  return (write.formula?.last_valid ?? "").split(/[^A-Za-z0-9_]+/).includes(lane);
}

/** Every place that uses a lane, in the words of the server (FR-808). */
export function usesOf(d: EffectDefinition, lane: string): string[] {
  const uses: string[] = [];
  steps(d).forEach((step, k) => {
    for (const [setting, s] of Object.entries(step.settings ?? {}).sort()) {
      if (s?.lane === lane) uses.push(`setting ${setting} of step ${k + 1}`);
    }
    if (step.writes.some((w) => !w.new && w.lane === lane)) uses.push(`step ${k + 1}`);
    if (step.writes.some((w) => formulaReads(w, lane))) uses.push(`a formula of step ${k + 1}`);
  });
  for (const output of d.outputs) {
    if (output.lane === lane) uses.push(`output ${output.name}`);
  }
  return uses;
}

/** What a step lacks because a lane was removed. */
export function stepWarnings(d: EffectDefinition, place: number): string[] {
  const step = steps(d)[place];
  if (!step) return [];
  const settings = STEPS[step.kind].settings
    .filter((s) => step.settings?.[s.name]?.unset)
    .map((s) => `${s.label} unset`);
  return step.writes.some((w) => w.lane === null) ? [...settings, "Writes unset"] : settings;
}

/** The number of unset places of a definition, shown on it and its instances. */
export function unsetCount(d: EffectDefinition): number {
  return (
    steps(d).reduce((sum, _, k) => sum + stepWarnings(d, k).length, 0) +
    d.outputs.filter((o) => o.lane === null).length
  );
}

// ---- the lanes area -----------------------------------------------------

export type CellKind = "in" | "pass" | "read" | "new" | "mod" | "out" | "end" | "none";

export interface Port {
  step: number;
  setting: string;
  label: string;
}

export interface Cell {
  kind: CellKind;
  /** The settings of the step that read the lane here. */
  ports: Port[];
  /** A formula of the step reads the lane. */
  formula: boolean;
  /** The published name, in the output column. */
  output?: string;
}

export interface LaneRow {
  lane: string;
  kind: LaneType;
  builtin: boolean;
  input: boolean;
  /** Something reads, changes or publishes it; other lanes fold. */
  used: boolean;
  /** The first column with a value per fixture, from which the line is thick. */
  spreadFrom: number | null;
  /** The input column, one per step and the output column. */
  cells: Cell[];
}

export function laneGrid(d: EffectDefinition): LaneRow[] {
  const list = steps(d);
  const perFixture = new Map<string, number>();
  d.inputs.forEach((i) => {
    if (i.builtin === "Fixture" || i.builtin === "Position" || i.builtin === "Before")
      perFixture.set(i.name, 0);
  });
  list.forEach((step, k) => {
    const random = step.kind === "Random" && (step.settings?.per_fixture?.value ?? 1) > 0.5;
    const reads = [...perFixture.keys()].some(
      (name) =>
        Object.values(step.settings ?? {}).some((s) => s?.lane === name) ||
        step.writes.some((w) => formulaReads(w, name)),
    );
    if (random || reads || step.kind === "Spread" || step.kind === "Pattern") {
      for (const w of step.writes) {
        if (w.lane !== null && !perFixture.has(w.lane)) perFixture.set(w.lane, k + 1);
      }
    }
  });
  return allLanes(d).map(({ name, kind }) => {
    const input = d.inputs.find((i) => i.name === name);
    let exists = input !== undefined;
    let used = false;
    const cell = (kind: CellKind): Cell => ({ kind, ports: [], formula: false });
    const cells: Cell[] = [cell(input ? "in" : "none")];
    list.forEach((step, k) => {
      if (step.writes.some((w) => w.new && w.lane === name)) {
        exists = true;
        cells.push(cell("new"));
        return;
      }
      if (!exists) {
        cells.push(cell("none"));
        return;
      }
      const ports = STEPS[step.kind].settings
        .filter((s) => step.settings?.[s.name]?.lane === name)
        .map((s) => ({ step: k, setting: s.name, label: s.label }));
      const writes = step.writes.some((w) => !w.new && w.lane === name);
      const formula = step.writes.some((w) => formulaReads(w, name));
      const reads = ports.length > 0 || formula;
      used ||= reads || writes;
      cells.push({ kind: writes ? "mod" : reads ? "read" : "pass", ports, formula });
    });
    const output = d.outputs.find((o) => o.lane === name);
    used ||= output !== undefined;
    cells.push(
      input?.builtin && !output
        ? cell("end")
        : { ...cell("out"), ...(output ? { output: output.name } : {}) },
    );
    return {
      lane: name,
      kind,
      builtin: input?.builtin !== undefined,
      input: input !== undefined,
      used,
      spreadFrom: perFixture.get(name) ?? null,
      cells,
    };
  });
}

/** The halves of a cell in which the line of its lane runs, folded or not. */
// @req FR-800, FR-804
export function lineEnds(kind: CellKind): { left: boolean; right: boolean } {
  return {
    left: ["pass", "read", "mod", "out", "end"].includes(kind),
    right: ["in", "pass", "read", "mod", "new"].includes(kind),
  };
}

/** How high a row is: folded away, holding a test slider or holding ports. */
// @req FR-801, FR-812
export function rowSize(row: LaneRow): "fold" | "slider" | "ports" {
  if (!row.used) return "fold";
  return row.input && !row.builtin ? "slider" : "ports";
}

/** No lane at all: nothing hangs below the headers, so the cards close. */
// @req FR-801, FR-811
export function bareBoard(d: EffectDefinition): boolean {
  return !(d.collapsed ?? false) && laneGrid(d).length === 0;
}

// ---- the collapsed lanes ------------------------------------------------

export interface Summary {
  firstLabel: string;
  first: string;
  secondLabel: string;
  second: string;
  warn: string;
  bypass: boolean;
}

/** One line per column while the lanes are collapsed (FR-811). */
export function summaries(d: EffectDefinition): Summary[] {
  const line = (
    firstLabel: string,
    first: string,
    secondLabel: string,
    second: string,
    warn = "",
    bypass = false,
  ): Summary => ({ firstLabel, first, secondLabel, second, warn, bypass });
  const columns = steps(d).map((step, k) => {
    const reads = lanesAt(d, k)
      .map((l) => l.name)
      .filter(
        (name) =>
          Object.values(step.settings ?? {}).some((s) => s?.lane === name) ||
          step.writes.some((w) => formulaReads(w, name)),
      );
    const written = step.writes.flatMap((w) => (w.lane === null ? [] : [w.lane]));
    const adds = step.writes.some((w) => w.new);
    return line(
      "reads",
      reads.join(", ") || "nothing",
      adds ? "adds" : "changes",
      written.join(", ") || "nothing",
      stepWarnings(d, k).join(", "),
      step.bypass === true,
    );
  });
  const outputs = d.outputs.filter((o) => o.lane !== null).map((o) => o.name);
  const unset = d.outputs.filter((o) => o.lane === null).map((o) => `${o.name} unset`);
  return [
    line("in", d.inputs.map((i) => i.name).join(", ") || "none", "test", "sliders on"),
    ...columns,
    line("publishes", "", "", outputs.join(", ") || "nothing", unset.join(", ")),
  ];
}

/** The definition with the lanes area collapsed or shown; kept with it (FR-811). */
// @req FR-811
export function setCollapsed(d: EffectDefinition, collapsed: boolean): EffectDefinition {
  const next: EffectDefinition = { ...d, collapsed: true };
  if (!collapsed) delete next.collapsed;
  return next;
}

/** The value of a test slider or input at `share`, 0 to 1, of its range. */
// @req FR-825
export function testValue(kind: LaneType, share: number): number {
  if (kind.type === "Switch") return share > 0.5 ? 1 : 0;
  const [low, high] = range(kind);
  const value = low + share * (high - low);
  return kind.type === "Dmx8" || kind.type === "Dmx16"
    ? Math.round(value)
    : Math.round(value * 100) / 100;
}

// ---- curves -------------------------------------------------------------

export type MapMode = "Smooth" | "Linear" | "Steps";
export type Point = [number, number];

export const MAP_MODES: MapMode[] = ["Smooth", "Linear", "Steps"];

export const MAP_PRESETS: { label: string; mode: MapMode; points: Point[] }[] = [
  {
    label: "Linear",
    mode: "Linear",
    points: [
      [0, 0],
      [1, 1],
    ],
  },
  {
    label: "Ease in",
    mode: "Smooth",
    points: [
      [0, 0],
      [0.55, 0.15],
      [1, 1],
    ],
  },
  {
    label: "Ease out",
    mode: "Smooth",
    points: [
      [0, 0],
      [0.45, 0.85],
      [1, 1],
    ],
  },
  {
    label: "S-curve",
    mode: "Smooth",
    points: [
      [0, 0],
      [0.35, 0.12],
      [0.65, 0.88],
      [1, 1],
    ],
  },
  {
    label: "Invert",
    mode: "Linear",
    points: [
      [0, 1],
      [1, 0],
    ],
  },
  {
    label: "4 levels",
    mode: "Steps",
    points: [
      [0, 0],
      [0.25, 0.33],
      [0.5, 0.66],
      [0.75, 1],
      [1, 1],
    ],
  },
  {
    label: "Threshold",
    mode: "Steps",
    points: [
      [0, 0],
      [0.5, 1],
      [1, 1],
    ],
  },
  {
    label: "Bump",
    mode: "Smooth",
    points: [
      [0, 0],
      [0.5, 1],
      [1, 0],
    ],
  },
];

function tangents(p: Point[]): number[] {
  const n = p.length;
  const d: number[] = [];
  for (let k = 0; k < n - 1; k++) {
    d.push(
      ((p[k + 1] as Point)[1] - (p[k] as Point)[1]) /
        Math.max(1e-6, (p[k + 1] as Point)[0] - (p[k] as Point)[0]),
    );
  }
  const m = new Array<number>(n).fill(0);
  m[0] = d[0] as number;
  m[n - 1] = d[n - 2] as number;
  for (let k = 1; k < n - 1; k++) {
    m[k] =
      (d[k - 1] as number) * (d[k] as number) <= 0
        ? 0
        : ((d[k - 1] as number) + (d[k] as number)) / 2;
  }
  for (let k = 0; k < n - 1; k++) {
    if (d[k] === 0) {
      m[k] = 0;
      m[k + 1] = 0;
      continue;
    }
    const a = (m[k] as number) / (d[k] as number);
    const b = (m[k + 1] as number) / (d[k] as number);
    const sum = a * a + b * b;
    if (sum > 9) {
      const tau = 3 / Math.sqrt(sum);
      m[k] = tau * a * (d[k] as number);
      m[k + 1] = tau * b * (d[k] as number);
    }
  }
  return m;
}

/** The output of a Map step at `x`, as the engine computes it (FR-827). */
export function mapCurve(points: Point[], mode: MapMode, x: number): number {
  if (points.length < 2) return Math.min(1, Math.max(0, x));
  let k = 0;
  while (k < points.length - 2 && x > (points[k + 1] as Point)[0]) k++;
  const [x0, y0] = points[k] as Point;
  const [x1, y1] = points[k + 1] as Point;
  const h = Math.max(1e-6, x1 - x0);
  const t = Math.min(1, Math.max(0, (x - x0) / h));
  let y: number;
  if (mode === "Steps") y = x >= x1 ? y1 : y0;
  else if (mode === "Linear") y = y0 + (y1 - y0) * t;
  else {
    const m = tangents(points);
    const t2 = t * t;
    const t3 = t2 * t;
    y =
      (2 * t3 - 3 * t2 + 1) * y0 +
      (t3 - 2 * t2 + t) * h * (m[k] as number) +
      (-2 * t3 + 3 * t2) * y1 +
      (t3 - t2) * h * (m[k + 1] as number);
  }
  return Math.min(1, Math.max(0, y));
}

export function pointsOf(step: EffectStep): Point[] {
  return step.points?.length
    ? (step.points as Point[])
    : [
        [0, 0],
        [1, 1],
      ];
}

export function modeOf(step: EffectStep): MapMode {
  return MAP_MODES[Math.round(step.settings?.mode?.value ?? 0)] ?? "Smooth";
}

const clamp = (v: number, low: number, high: number) => Math.min(high, Math.max(low, v));

/** Moves point `index`; the end points move only up and down. */
export function movePoint(points: Point[], index: number, x: number, y: number): Point[] {
  const last = points.length - 1;
  const nx =
    index === 0
      ? 0
      : index === last
        ? 1
        : clamp(x, (points[index - 1] as Point)[0] + 0.01, (points[index + 1] as Point)[0] - 0.01);
  return points.map((p, k) => (k === index ? [Math.round(nx * 100) / 100, clamp(y, 0, 1)] : p));
}

/** Adds a point between its neighbours; unchanged where there is no room. */
export function insertPoint(points: Point[], x: number, y: number): Point[] {
  const at = points.findIndex((p) => p[0] >= x);
  const before = points[at - 1];
  const after = points[at];
  if (!before || !after || x - before[0] <= 0.01 || after[0] - x <= 0.01) return points;
  if (points.length >= 32) return points;
  const point: Point = [Math.round(x * 100) / 100, clamp(y, 0, 1)];
  return [...points.slice(0, at), point, ...points.slice(at)];
}

/** A new point in the middle of the widest gap. */
export function addMiddlePoint(points: Point[], mode: MapMode): Point[] {
  let best = 0;
  for (let k = 1; k < points.length - 1; k++) {
    if (
      (points[k + 1] as Point)[0] - (points[k] as Point)[0] >
      (points[best + 1] as Point)[0] - (points[best] as Point)[0]
    )
      best = k;
  }
  const x = ((points[best] as Point)[0] + (points[best + 1] as Point)[0]) / 2;
  return insertPoint(points, x, mapCurve(points, mode, x));
}

export function removePoint(points: Point[], index: number): Point[] {
  return index > 0 && index < points.length - 1 ? points.filter((_, k) => k !== index) : points;
}

function wave(shape: number, x: number, duty: number): number {
  // The end of the input shows the end of the cycle, not its start again.
  const p = x >= 1 ? 0.999999 : x;
  switch (shape) {
    case 0:
      return 0.5 - 0.5 * Math.cos(p * 2 * Math.PI);
    case 1:
      return 1 - Math.abs(2 * p - 1);
    case 2:
      return p;
    case 3:
      return 1 - p;
    case 4:
      return p < duty ? 1 : 0;
    default:
      return p < duty ? Math.sin((Math.PI * p) / duty) : 0;
  }
}

function bend(kind: number, x: number, strength: number): number {
  const k = 1 + 3 * strength;
  if (kind === 0) return x ** k;
  if (kind === 1) return 1 - (1 - x) ** k;
  if (kind === 2) return x ** k / (x ** k + (1 - x) ** k);
  const a = 6 * strength;
  return a <= 0 ? x : Math.expm1(a * x) / Math.expm1(a);
}

/**
 * The response of a Map, Curve, Range or Wave step to the input `x` from 0 to
 * 1, from its fixed values; null for the other steps (FR-834).
 */
export function response(step: EffectStep, x: number): number | null {
  const value = (name: string) => {
    const spec = specOf(step, name);
    return spec ? fixedValue(step, spec) : 0;
  };
  switch (step.kind) {
    case "Map":
      return mapCurve(pointsOf(step), modeOf(step), x);
    case "Range":
      return value("low") + x * (value("high") - value("low"));
    case "Curve":
      return bend(Math.round(value("curve")), x, value("strength"));
    case "Wave":
      return wave(Math.round(value("shape")), x, value("duty"));
    default:
      return null;
  }
}

/** The path of a response in a box of `w` by `h`. */
export function curvePath(at: (x: number) => number, w: number, h: number, samples = 40): string {
  let path = "";
  for (let k = 0; k <= samples; k++) {
    const x = k / samples;
    path += `${k ? " L" : "M"}${(x * w).toFixed(1)} ${((1 - at(x)) * h).toFixed(1)}`;
  }
  return path;
}

// ---- test run -----------------------------------------------------------

export interface Mover {
  /** The offsets from the resting place, -1 to 1. */
  dx: number;
  dy: number;
  colour: string;
}

/** The six movers of the preview, from the published outputs (FR-812). */
export function previewMovers(report: EffectPreviewReport, d: EffectDefinition): Mover[] {
  const lanes = allLanes(d);
  const read = (values: number[], ...names: string[]): number | undefined => {
    const output = d.outputs.find((o) => names.includes(o.name.toLowerCase()) && o.lane !== null);
    if (!output) return undefined;
    const at = report.lanes.indexOf(output.lane ?? "");
    const kind = lanes.find((l) => l.name === output.lane)?.kind;
    return at < 0 || !kind ? undefined : normalise(kind, values[at] ?? 0);
  };
  return report.values.map((values) => {
    const pan = read(values, "pan");
    const tilt = read(values, "tilt");
    const rgb = [read(values, "red"), read(values, "green"), read(values, "blue")];
    let level = read(values, "intensity", "dimmer", "white");
    let base = rgb.map((c) => (c ?? 0) * 255);
    if (rgb.every((c) => c === undefined)) {
      base = [200, 200, 200];
      // Another single output shows as brightness.
      if (level === undefined && pan === undefined && tilt === undefined) {
        const first = d.outputs.find((o) => o.lane !== null);
        level = first ? read(values, first.name.toLowerCase()) : undefined;
      }
    }
    const colour = base.map((c) => Math.round(c * (level ?? 1))).join(",");
    return {
      dx: pan === undefined ? 0 : (pan - 0.5) * 2,
      dy: tilt === undefined ? 0 : (tilt - 0.5) * 2,
      colour: `rgb(${colour})`,
    };
  });
}

// ---- instances ----------------------------------------------------------

/** What an input of an instance is connected to, in words. */
export function connectionText(connection: EffectConnection | undefined, unset: number): string {
  switch (connection?.from) {
    case "Fixed":
      return String(connection.value);
    case "Control":
      return `control ${connection.control}`;
    case "GroupChannel":
      return `${connection.group} › ${connection.channel}`;
    case "Output":
      return `${connection.instance} › ${connection.output}`;
    default:
      return `default ${unset}`;
  }
}

export interface Used {
  name: string;
  group: string;
  inputs: string;
  outputs: string;
  /** The unset places of the definition (FR-808). */
  warn: number;
  running: boolean;
  /** It switches light more than 3 times per second (FR-838). */
  flashing: boolean;
  instance: EffectInstance;
}

/** What shows next to an instance or a preview that flashes fast. */
// @req FR-838
export const FLASH_WARNING =
  "Flashes faster than 3 times per second can cause seizures in photosensitive people.";

const flashes = (show: State, name: string) => show.flashing_effects?.includes(name) ?? false;

/** The targets of an instance by name. */
// @req FR-960
export function targetsText(show: State, instance: EffectInstance): string {
  return (instance.targets ?? [])
    .map((t) => {
      if (t.type === "Group") return t.group;
      if (t.type === "GroupChannel") return `${t.group} › ${t.channel}`;
      return show.fixtures?.find((f) => f.id === t.fixture)?.name ?? `Fixture ${t.fixture}`;
    })
    .join(", ");
}

/** The group of the first target that has one. */
export function instanceGroup(instance: EffectInstance): string {
  for (const t of instance.targets ?? []) if (t.type !== "Fixture") return t.group;
  return "";
}

/** Whether a lane drives anything by a choice or, without one, by its name. */
function connected(show: State, instance: EffectInstance, lane: string): boolean {
  const choices = instance.channels?.[lane];
  if (choices) return choices.some((c) => c.channels.length > 0);
  return (show.fixtures ?? []).some((f) =>
    instanceChannels(show, { ...instance, channels: { [lane]: [] } }, f).some(
      (a) => a.toLowerCase() === lane.toLowerCase(),
    ),
  );
}

/** The instances of a definition and what each is connected to (FR-813). */
export function instancesOf(show: State, definition: string): Used[] {
  const found = show.effects?.definitions?.find((d) => d.name === definition);
  return (show.effects?.instances ?? [])
    .filter((i) => i.definition === definition)
    .map((instance) => {
      const inputs = (found?.inputs ?? [])
        .filter((i) => !i.builtin)
        .map((i) => `${i.name} ← ${connectionText(instance.inputs?.[i.name], i.default)}`);
      const outputs = instanceLanes(show, instance).filter((l) => connected(show, instance, l));
      const targets = targetsText(show, instance);
      return {
        name: instance.name,
        group: targets,
        inputs: inputs.join(" · ") || "no inputs",
        outputs: outputs.length ? `${outputs.join(", ")} → ${targets}` : "no output connected",
        warn: found ? unsetCount(found) : 0,
        running: show.running_effects?.includes(instance.name) ?? false,
        flashing: flashes(show, instance.name),
        instance,
      };
    });
}

/** The running instances with their targets, in the order they started. */
export function runningInstances(show: State): { name: string; group: string }[] {
  return (show.running_effects ?? []).map((name) => {
    const found = show.effects?.instances?.find((i) => i.name === name);
    return { name, group: found ? targetsText(show, found) : "" };
  });
}

/** The attributes and group channels of a group that an output can drive. */
export function targetsOfGroup(
  show: State,
  group: string,
): { label: string; target: EffectChannel }[] {
  const found = show.groups.find((g) => g.name === group);
  if (!found) return [];
  const attributes: Attribute[] = [];
  for (const fixture of show.fixtures) {
    if (!found.fixtures.includes(fixture.id)) continue;
    for (const a of fixture.channels) if (!attributes.includes(a)) attributes.push(a);
  }
  return [
    ...attributes.map((attribute) => ({
      label: attribute,
      target: { to: "Attribute" as const, attribute },
    })),
    ...(found.channels ?? []).map((c) => ({
      label: `Group channel ${c.name}`,
      target: { to: "Channel" as const, channel: c.name },
    })),
  ];
}

/**
 * An instance with the fade time typed into its field, in whole milliseconds;
 * what is not a positive number means no fade (FR-818).
 */
export function withFade(instance: EffectInstance, text: string): EffectInstance {
  const ms = Math.round(Number(text));
  // The engine keeps the time in 32 bits.
  return { ...instance, fade_ms: Number.isFinite(ms) && ms > 0 ? Math.min(ms, 0xffffffff) : 0 };
}

/** The names of the faders and knobs of the Live pages. */
export function faderNames(show: State): string[] {
  const names = show.layouts.flatMap((layout) =>
    layout.pages.flatMap((page) =>
      page.controls.filter((c) => c.kind === "Fader" || c.kind === "Knob").map((c) => c.name),
    ),
  );
  return [...new Set(names)];
}

/** The buttons of all pages, which can feed a Switch input. */
// @req FR-846
export function buttonNames(show: State): string[] {
  const names = show.layouts.flatMap((layout) =>
    layout.pages.flatMap((page) =>
      page.controls.filter((c) => c.kind === "Button").map((c) => c.name),
    ),
  );
  return [...new Set(names)];
}

const sameJson = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b);

/** The channel of the instance's group that an output drives, or none. */
// @req FR-962
export function outputOf(
  show: State,
  instance: EffectInstance,
  output: string,
): EffectChannel | undefined {
  const group = instanceGroup(instance);
  for (const t of instance.targets ?? []) {
    if (t.type === "GroupChannel" && drivesGroupChannel(instance, output, t)) {
      return { to: "Channel", channel: t.channel };
    }
  }
  const set = channelChoice(instance, output);
  if (set) return set[0];
  return targetsOfGroup(show, group)
    .map((t) => t.target)
    .find((t) => t.to === "Attribute" && t.attribute.toLowerCase() === output.toLowerCase());
}

/**
 * The instance with the output set to one channel of its group for all
 * targets, or to nothing; a group channel becomes a further target that the
 * other outputs leave alone.
 */
// @req FR-960, FR-963
export function withOutput(
  show: State,
  instance: EffectInstance,
  output: string,
  channel: EffectChannel | undefined,
): EffectInstance {
  const group = instanceGroup(instance);
  const channels: Record<string, EffectChoice[]> = {};
  for (const [lane, choices] of Object.entries(instance.channels ?? {})) {
    if (choices) channels[lane] = choices;
  }
  let targets = [...(instance.targets ?? [])];
  const further: EffectTarget | undefined =
    channel?.to === "Channel"
      ? { type: "GroupChannel", group, channel: channel.channel }
      : undefined;
  if (further && !targets.some((t) => sameJson(t, further))) targets = [...targets, further];
  channels[output] = [{ channels: channel?.to === "Attribute" ? [channel] : [] }];
  if (further && channel) channels[output].push({ for: further, channels: [channel] });
  // A group channel target is there only for the outputs that drive it.
  const next = { ...instance, targets, channels };
  const lanes = instanceLanes(show, next);
  for (const t of targets) {
    if (t.type !== "GroupChannel") continue;
    for (const lane of lanes) {
      const own = channels[lane]?.some((c) => sameJson(c.for, t));
      if (!own && lane !== output && drivesGroupChannel(next, lane, t)) {
        // Only what was chosen for the group channel keeps driving it.
        channels[lane] = [...(channels[lane] ?? []), { for: t, channels: [] }];
      }
    }
  }
  const used = targets.filter(
    (t) => t.type !== "GroupChannel" || lanes.some((l) => drivesGroupChannel(next, l, t)),
  );
  for (const [lane, choices] of Object.entries(channels)) {
    channels[lane] = choices.filter((c) => !c.for || used.some((t) => sameJson(t, c.for)));
  }
  return { ...next, targets: used };
}

/**
 * A new instance on a group (FR-960): its lanes drive the channels of the
 * same name, or else the group channel of that name.
 */
export function newInstance(show: State, d: EffectDefinition, group: string): EffectInstance {
  const offered = targetsOfGroup(show, group);
  let instance: EffectInstance = {
    name: freeName(
      (show.effects?.instances ?? []).map((i) => i.name),
      `${d.name} · ${group}`,
    ),
    definition: d.name,
    targets: [{ type: "Group", group }],
  };
  for (const output of d.outputs) {
    const name = output.name.toLowerCase();
    if (offered.some((t) => t.target.to === "Attribute" && t.label.toLowerCase() === name)) {
      continue;
    }
    const own = offered.find(
      (t) => t.target.to === "Channel" && t.target.channel.toLowerCase() === name,
    );
    if (own) instance = withOutput(show, instance, output.name, own.target);
  }
  return instance;
}

// ---- instance cards on a phone ------------------------------------------

export interface FixedInput {
  name: string;
  kind: LaneType;
  value: number;
}

export interface Card {
  name: string;
  definition: string;
  group: string;
  running: boolean;
  /** It switches light more than 3 times per second (FR-838). */
  flashing: boolean;
  /** The unset places of the definition (FR-808). */
  warn: number;
  inputs: FixedInput[];
  instance: EffectInstance;
}

/** One card per instance with the inputs connected to fixed values (FR-823). */
// @req FR-823
export function phoneCards(show: State): Card[] {
  return (show.effects?.instances ?? []).map((instance) => {
    const found = show.effects?.definitions?.find((d) => d.name === instance.definition);
    return {
      name: instance.name,
      definition: instance.definition,
      group: targetsText(show, instance),
      running: show.running_effects?.includes(instance.name) ?? false,
      flashing: flashes(show, instance.name),
      warn: found ? unsetCount(found) : 0,
      inputs: (found?.inputs ?? []).flatMap((input) => {
        const connection = instance.inputs?.[input.name];
        return !input.builtin && connection?.from === "Fixed"
          ? [{ name: input.name, kind: input.kind, value: connection.value }]
          : [];
      }),
      instance,
    };
  });
}

/** The instance with a fixed value at one input. */
// @req FR-823
export function setFixedInput(
  instance: EffectInstance,
  input: string,
  value: number,
): EffectInstance {
  return {
    ...instance,
    inputs: { ...instance.inputs, [input]: { from: "Fixed", value } },
  };
}

// ---- buttons on Switch inputs --------------------------------------------

/** The Switch inputs of the instances, which a Flash or Toggle button can feed. */
// @req FR-846
export function switchInputs(show: State): { instance: string; input: string }[] {
  return (show.effects?.instances ?? []).flatMap((instance) =>
    (show.effects?.definitions?.find((d) => d.name === instance.definition)?.inputs ?? [])
      .filter((i) => !i.builtin && i.kind.type === "Switch")
      .map((i) => ({ instance: instance.name, input: i.name })),
  );
}

/** The Switch inputs the button `control` feeds. */
// @req FR-846
export function fedSwitches(show: State, control: string): { instance: string; input: string }[] {
  return switchInputs(show).filter((s) => {
    const from = show.effects?.instances?.find((i) => i.name === s.instance)?.inputs?.[s.input];
    return from?.from === "Control" && from.control === control;
  });
}

/**
 * Connects the Switch input to the button `control`; a button that is neither
 * Flash nor Toggle becomes a Toggle.
 */
// @req FR-846
export function linkSwitch(
  show: State,
  control: string,
  instance: string,
  input: string,
): ClientMessage[] {
  const found = show.effects?.instances?.find((i) => i.name === instance);
  if (!found) return [];
  const inputs = { ...found.inputs, [input]: { from: "Control", control } as const };
  // Linked copies of a control share their behaviour (FR-718).
  const plain = (c: Control) =>
    c.name === control &&
    c.kind === "Button" &&
    c.behaviour !== "Flash" &&
    c.behaviour !== "Toggle";
  const layouts = show.layouts
    .filter((l) => l.pages.some((p) => p.controls.some(plain)))
    .map((layout): ClientMessage => ({
      type: "SetLayout",
      layout: {
        ...layout,
        pages: layout.pages.map((p) => ({
          ...p,
          controls: p.controls.map((c) => (plain(c) ? { ...c, behaviour: "Toggle" } : c)),
        })),
      },
    }));
  return [...layouts, { type: "SetEffectInstance", instance: { ...found, inputs } }];
}

/** Takes the connection of an input of an instance away. */
// @req FR-846
export function unlinkSwitch(show: State, instance: string, input: string): ClientMessage[] {
  const found = show.effects?.instances?.find((i) => i.name === instance);
  if (!found) return [];
  const inputs = Object.fromEntries(
    Object.entries(found.inputs ?? {}).filter(([name]) => name !== input),
  );
  return [{ type: "SetEffectInstance", instance: { ...found, inputs } }];
}

// ---- controls made from an instance -------------------------------------

/**
 * What "Make controls" sends (FR-824): a new page of the first layout with a
 * start and stop button and one fader per input of the instance, the faders
 * where the inputs are now, and the instance connected to them.
 */
// @req FR-824
export function makeControls(show: State, name: string): ClientMessage[] {
  const instance = show.effects?.instances?.find((i) => i.name === name);
  const definition = show.effects?.definitions?.find((d) => d.name === instance?.definition);
  if (!instance || !definition) return [];
  const layout: Layout = show.layouts[0] ?? { name: "Live", columns: 8, rows: 6, pages: [] };
  // Fader positions are kept by control name, over all layouts.
  const taken = show.layouts.flatMap((l) => l.pages.flatMap((p) => p.controls.map((c) => c.name)));
  const unique = (base: string) => {
    const free = freeName(taken, base);
    taken.push(free);
    return free;
  };
  const button: Control = {
    name: unique(`${name} · start`),
    label: name,
    kind: "Button",
    behaviour: "Toggle",
    targets: [{ type: "Effect", name }],
    x: 1,
    y: 1,
    w: 2,
    h: 1,
  };
  const inputs: NonNullable<EffectInstance["inputs"]> = {};
  const levels: ClientMessage[] = [];
  const faders = definition.inputs
    .filter((input) => !input.builtin)
    .map((input, i): Control => {
      const connection = instance.inputs?.[input.name];
      const now =
        connection?.from === "Control"
          ? show.control_levels?.find((c) => c.control === connection.control)?.level
          : undefined;
      const value = connection?.from === "Fixed" ? connection.value : input.default;
      const control = unique(`${name} · ${input.name}`);
      levels.push({
        type: "SetControlLevel",
        control,
        level: now ?? Math.round(normalise(input.kind, value) * 1000) / 10,
      });
      inputs[input.name] = { from: "Control", control };
      return {
        name: control,
        label: input.name,
        kind: "Fader",
        x: (i % 8) + 1,
        y: 2,
        w: 1,
        h: 5,
      };
    });
  const pageNames = layout.pages.map((p) => p.name);
  const pages = Array.from({ length: Math.max(1, Math.ceil(faders.length / 8)) }, (_, i) => {
    const title = freeName(pageNames, name);
    pageNames.push(title);
    const onPage = faders.slice(i * 8, i * 8 + 8);
    return { name: title, controls: i === 0 ? [button, ...onPage] : onPage };
  });
  return [
    { type: "SetLayout", layout: { ...layout, pages: [...layout.pages, ...pages] } },
    ...levels,
    { type: "SetEffectInstance", instance: { ...instance, inputs } },
  ];
}

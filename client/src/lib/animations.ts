// Running, editing, copying and pasting animations (US-057 to US-062), and
// the editor of animations (US-011, US-040 to US-047).
import type { Animation as WireAnimation } from "../protocol/Animation";
import type { MoveShape } from "../protocol/MoveShape";
import type { Pattern } from "../protocol/Pattern";
import type { Shape } from "../protocol/Shape";
import type { Spread } from "../protocol/Spread";
import type { Step } from "../protocol/Step";

export type Kind = "intensity" | "colour" | "move";

export interface Animation {
  id: number;
  name: string;
  group: string;
  kind: Kind;
  shape: string;
  steps: string[];
  size: number;
  /** Cycle time in seconds. */
  cycle: number;
  spread: number;
  order: string;
  mode: "relative" | "absolute";
  fadeIn: number;
  fadeOut: number;
  running: boolean;
  /** The selected fixtures the animation runs on when it has no group. */
  fixtures?: number[];
  /** Share of each step spent changing to the next one, 0 to 1 (FR-100). */
  transition?: number;
}

/** The settings that can be pasted, in groups. */
export type SettingGroup = "pattern" | "size" | "speed" | "spread" | "mode" | "fades" | "group";

/** Where the clipboard of this device is kept, e.g. `localStorage`. */
export interface ClipStore {
  getItem(key: string): string | null;
  setItem(key: string, value: string): void;
}

/** Number and list of the running animations. */
// @req FR-141
export function runningSummary(animations: Animation[]): {
  count: number;
  items: { id: number; name: string; group: string }[];
} {
  const items = animations
    .filter((a) => a.running)
    .map((a) => ({ id: a.id, name: a.name, group: a.group }));
  return { count: items.length, items };
}

/** A stop request for every running animation, each with its own fade-out time. */
// @req FR-142
export function stopAll(animations: Animation[]): { id: number; fadeOut: number }[] {
  return animations.filter((a) => a.running).map((a) => ({ id: a.id, fadeOut: a.fadeOut }));
}

export interface EditSession {
  before: Animation;
  isNew: boolean;
}

// @req FR-143
export function beginEdit(animation: Animation, isNew: boolean): EditSession {
  return { before: structuredClone(animation), isNew };
}

/** What Cancel does: settings to restore at once, and whether the animation fades out or is removed. */
// @req FR-143
export function cancelEdit(
  session: EditSession,
  edited: Animation,
): { restore: Animation | null; keepPhase: boolean; fadeOut: boolean; remove: boolean } {
  if (session.isNew) {
    return { restore: null, keepPhase: false, fadeOut: edited.running, remove: true };
  }
  const { before } = session;
  return {
    restore: before,
    keepPhase: before.running && edited.running,
    fadeOut: !before.running && edited.running,
    remove: false,
  };
}

/** The running animations a scene does not contain, offered unticked when it is saved. */
// @req FR-144
export function offerOnSave(
  sceneAnimations: string[],
  running: Animation[],
): { name: string; ticked: boolean }[] {
  return running
    .filter((a) => a.running && !sceneAnimations.includes(a.name))
    .map((a) => ({ name: a.name, ticked: false }));
}

/** How long a tap control lights up at the start of each cycle, in seconds. */
const FLASH_SECONDS = 0.15;

/** What a tap control shows for its animation at `phase` (0 to 1) of the cycle. */
// @req FR-145
export function tapDisplay(animation: Animation, phase: number): { text: string; flash: boolean } {
  const text = `${Number(animation.cycle.toFixed(2))} s`;
  const flash = animation.running && phase * animation.cycle < FLASH_SECONDS;
  return { text, flash };
}

/** The key of the clipboard in the storage of this device. */
const CLIPBOARD = "dmx-studio.animation-clipboard";

// @req FR-146
export function copyAnimation(animation: Animation, store: ClipStore): void {
  store.setItem(CLIPBOARD, JSON.stringify(animation));
}

function copied(store: ClipStore): Animation | null {
  const text = store.getItem(CLIPBOARD);
  if (text === null) return null;
  try {
    return JSON.parse(text) as Animation;
  } catch {
    return null;
  }
}

/** The name of the copied animation on this device, or `null`. */
// @req FR-146
export function clipboardName(store: ClipStore): string | null {
  return copied(store)?.name ?? null;
}

/** Whether Paste settings can be chosen on this device. */
// @req FR-146
export function canPaste(store: ClipStore): boolean {
  return copied(store) !== null;
}

/** The targets with the chosen settings of the copied animation, and the names skipped for shape or steps. */
// @req FR-147
export function pasteSettings(
  store: ClipStore,
  targets: Animation[],
  groups: SettingGroup[],
): { result: Animation[]; skipped: string[] } {
  const source = copied(store);
  if (source === null) return { result: targets, skipped: [] };
  const skipped: string[] = [];
  const result = targets.map((target) => {
    const next = { ...target };
    for (const group of groups) {
      switch (group) {
        case "pattern":
          if (target.kind === source.kind) {
            next.shape = source.shape;
            next.steps = [...source.steps];
          } else {
            skipped.push(target.name);
          }
          break;
        case "size":
          next.size = source.size;
          break;
        case "speed":
          next.cycle = source.cycle;
          break;
        case "spread":
          next.spread = source.spread;
          next.order = source.order;
          break;
        case "mode":
          next.mode = source.mode;
          break;
        case "fades":
          next.fadeIn = source.fadeIn;
          next.fadeOut = source.fadeOut;
          break;
        case "group":
          next.group = source.group;
          break;
      }
    }
    return next;
  });
  return { result, skipped };
}

/** The name without a trailing copy number: "Chase 2" gives "Chase". */
function baseName(name: string): string {
  return name.replace(/ \d+$/, "");
}

/** The list with a stopped copy of each animation in `ids`, next to its original. */
// @req FR-148
export function duplicate(animations: Animation[], ids: number[], nextId: number): Animation[] {
  const names = new Set(animations.map((a) => a.name));
  let id = nextId;
  const list: Animation[] = [];
  for (const animation of animations) {
    list.push(animation);
    if (!ids.includes(animation.id)) continue;
    const base = baseName(animation.name);
    let number = 2;
    while (names.has(`${base} ${number}`)) number += 1;
    const name = `${base} ${number}`;
    names.add(name);
    list.push({ ...structuredClone(animation), id, name, running: false });
    id += 1;
  }
  return list;
}

/** Remembers the animations before a paste or duplicate and gives them back within `windowMs`. */
// @req FR-149
export function createUndo(windowMs: number): {
  record(before: Animation[], at: number): void;
  undo(at: number): Animation[] | null;
} {
  let saved: { before: Animation[]; at: number } | null = null;
  return {
    record(before, at) {
      saved = { before: structuredClone(before), at };
    },
    undo(at) {
      if (saved === null || at - saved.at > windowMs) return null;
      const { before } = saved;
      saved = null;
      return before;
    },
  };
}

/** Flashes per second above which the editor warns (FR-043). */
const SAFE_FLASHES = 3;

/** Flashes per second of an intensity or colour animation: one per cycle, or one per change between steps. */
function flashesPerSecond(animation: Animation): number {
  if (animation.cycle <= 0) return Infinity;
  const changes = animation.steps.length > 1 ? animation.steps.length : 1;
  return changes / animation.cycle;
}

/** Whether to warn about photosensitive seizures for this animation; the setting is applied anyway. */
// @req FR-043
export function flashWarning(animation: Animation): boolean {
  if (animation.kind === "move") return false;
  return flashesPerSecond(animation) > SAFE_FLASHES + 1e-9;
}

/** The speed of a cycle time in seconds, in seconds and in beats per minute. */
// @req FR-104
export function speedText(cycle: number): { seconds: string; bpm: string } {
  const bpm = cycle > 0 ? Math.round(60 / cycle) : 0;
  return { seconds: `${cycle.toFixed(1)} s`, bpm: `${bpm} BPM` };
}

/** The cycle time in seconds of a speed in beats per minute. */
// @req FR-104
export function cycleFromBpm(bpm: number): number {
  return bpm > 0 ? 60 / bpm : 0;
}

/** A pause between two taps after which counting starts again, in milliseconds. */
const TAP_RESET_MS = 2000;
/** How many of the last intervals the tap tempo averages. */
const TAP_INTERVALS = 4;

/** A tap-tempo control: each tap at `at` milliseconds gives the new cycle time in seconds, or `null` after a first tap. */
// @req FR-105
export function createTapTempo(): { tap(at: number): number | null } {
  let taps: number[] = [];
  return {
    tap(at) {
      const last = taps[taps.length - 1];
      if (last !== undefined && at - last > TAP_RESET_MS) taps = [];
      taps.push(at);
      taps = taps.slice(-(TAP_INTERVALS + 1));
      if (taps.length < 2) return null;
      const first = taps[0] ?? at;
      const latest = taps[taps.length - 1] ?? at;
      return (latest - first) / (taps.length - 1) / 1000;
    },
  };
}

/** The presets a new animation starts from. */
// @req FR-114
export const PRESETS: readonly string[] = [
  "Pulse",
  "Chase",
  "Rainbow",
  "Circle",
  "Figure eight",
  "Pan sweep",
  "Palette steps",
  "Strobe",
];

type PresetSettings = Pick<Animation, "kind" | "shape" | "steps" | "cycle" | "spread"> & {
  transition?: number;
};

const PULSE: PresetSettings = { kind: "intensity", shape: "sine", steps: [], cycle: 2, spread: 0 };

const PRESET_SETTINGS: Record<string, PresetSettings> = {
  Pulse: PULSE,
  Chase: { kind: "intensity", shape: "square", steps: [], cycle: 2, spread: 0.25 },
  Rainbow: {
    kind: "colour",
    shape: "steps",
    steps: ["#ff0000", "#ffff00", "#00ff00", "#00ffff", "#0000ff", "#ff00ff"],
    cycle: 6,
    spread: 0,
    transition: 1,
  },
  Circle: { kind: "move", shape: "circle", steps: [], cycle: 4, spread: 0 },
  "Figure eight": { kind: "move", shape: "figure eight", steps: [], cycle: 4, spread: 0 },
  "Pan sweep": { kind: "move", shape: "line", steps: [], cycle: 4, spread: 0 },
  "Palette steps": {
    kind: "colour",
    shape: "steps",
    steps: [],
    cycle: 4,
    spread: 0,
    transition: 0,
  },
  Strobe: { kind: "intensity", shape: "square", steps: [], cycle: 0.5, spread: 0 },
};

/** The default fade-in and fade-out time in seconds (FR-113). */
const DEFAULT_FADE = 0.5;

/** A new, stopped animation from the preset `preset` on the group `group`: relative for intensity and movement, absolute for colour. */
// @req FR-114, FR-103, FR-113
export function fromPreset(preset: string, group: string, id: number): Animation {
  const settings = PRESET_SETTINGS[preset] ?? PULSE;
  return {
    id,
    name: preset,
    group,
    kind: settings.kind,
    shape: settings.shape,
    steps: [...settings.steps],
    size: 100,
    cycle: settings.cycle,
    spread: settings.spread,
    order: "forward",
    mode: settings.kind === "colour" ? "absolute" : "relative",
    fadeIn: DEFAULT_FADE,
    fadeOut: DEFAULT_FADE,
    running: false,
    transition: settings.transition,
  };
}

/** A time in seconds as the server sends durations. */
export function duration(seconds: number): { secs: number; nanos: number } {
  const total = Math.max(0, Number.isFinite(seconds) ? seconds : 0);
  let secs = Math.floor(total);
  let nanos = Math.round((total - secs) * 1e9);
  if (nanos >= 1e9) {
    secs += 1;
    nanos = 0;
  }
  return { secs, nanos };
}

/** A duration of the server in seconds. */
export function seconds(value: { secs: number; nanos: number }): number {
  return value.secs + value.nanos / 1e9;
}

const SHAPES: Record<string, Shape> = {
  sine: "Sine",
  sawtooth: "Sawtooth",
  triangle: "Triangle",
  square: "Square",
};

const MOVES: Record<string, MoveShape> = {
  circle: "Circle",
  "figure eight": "FigureEight",
  line: "Line",
};

const ORDERS: Record<string, Spread> = {
  forward: "Forward",
  reverse: "Reverse",
  "centre out": "CentreOut",
  "outside in": "OutsideIn",
  mirrored: "Mirrored",
  random: "Random",
};

/** The orders of a spread that the editor offers. */
export const SPREAD_ORDERS: readonly string[] = Object.keys(ORDERS);

/** A step written as `#rrggbb` or as `palette/colour`. */
function stepOf(text: string): Step | null {
  const hex = /^#([0-9a-f]{2})([0-9a-f]{2})([0-9a-f]{2})$/i.exec(text.trim());
  if (hex) {
    const level = (part: string) => Math.round((parseInt(part, 16) / 255) * 1000) / 10;
    return {
      Colour: {
        red: level(hex[1] ?? "00"),
        green: level(hex[2] ?? "00"),
        blue: level(hex[3] ?? "00"),
      },
    };
  }
  const slash = text.indexOf("/");
  if (slash > 0) {
    return { Palette: { palette: text.slice(0, slash), colour: text.slice(slash + 1) } };
  }
  return null;
}

/** A step as the editor writes it. */
function stepText(step: Step): string {
  if ("Palette" in step) return `${step.Palette.palette}/${step.Palette.colour}`;
  const part = (level: number) =>
    Math.round((Math.min(Math.max(level, 0), 100) / 100) * 255)
      .toString(16)
      .padStart(2, "0");
  const { red, green, blue } = step.Colour;
  return `#${part(red)}${part(green)}${part(blue)}`;
}

/** The complete animation that the editor sends to the server (ADR-0048). */
// @req FR-016, FR-017, FR-053, FR-100, FR-101, FR-102, FR-115
export function toWire(animation: Animation): WireAnimation {
  const pattern: Pattern =
    animation.kind === "move"
      ? { type: "Movement", shape: MOVES[animation.shape] ?? "Circle" }
      : animation.kind === "colour"
        ? {
            type: "Steps",
            steps: animation.steps.flatMap((s) => stepOf(s) ?? []),
            transition: Math.min(Math.max(animation.transition ?? 0, 0), 1),
          }
        : { type: "Shape", shape: SHAPES[animation.shape] ?? "Sine", attribute: "Intensity" };
  return {
    name: animation.name.trim(),
    target:
      animation.group !== "" ? { Group: animation.group } : { Fixtures: animation.fixtures ?? [] },
    pattern,
    size: Math.min(Math.max(animation.size, 0), 100),
    cycle: duration(animation.cycle),
    offset: Math.min(Math.max(animation.spread, 0), 1),
    spread: ORDERS[animation.order] ?? "Forward",
    layer: animation.mode === "relative" ? "Relative" : "Absolute",
    fade_in: duration(animation.fadeIn),
    fade_out: duration(animation.fadeOut),
  };
}

/** The animation of the server as the editor shows it. */
export function fromWire(wire: WireAnimation, id: number, running: boolean): Animation {
  const key = <T extends string>(map: Record<string, T>, value: T, fallback: string) =>
    Object.entries(map).find(([, v]) => v === value)?.[0] ?? fallback;
  const pattern = wire.pattern;
  const base = {
    id,
    name: wire.name,
    group: "Group" in wire.target ? wire.target.Group : "",
    fixtures: "Fixtures" in wire.target ? wire.target.Fixtures : undefined,
    size: wire.size,
    cycle: seconds(wire.cycle),
    spread: wire.offset,
    order: key(ORDERS, wire.spread, "forward"),
    mode: wire.layer === "Relative" ? ("relative" as const) : ("absolute" as const),
    fadeIn: seconds(wire.fade_in),
    fadeOut: seconds(wire.fade_out),
    running,
  };
  switch (pattern.type) {
    case "Movement":
      return { ...base, kind: "move", shape: key(MOVES, pattern.shape, "circle"), steps: [] };
    case "Steps":
      return {
        ...base,
        kind: "colour",
        shape: "steps",
        steps: pattern.steps.map(stepText),
        transition: pattern.transition,
      };
    case "Shape":
      return { ...base, kind: "intensity", shape: key(SHAPES, pattern.shape, "sine"), steps: [] };
  }
}

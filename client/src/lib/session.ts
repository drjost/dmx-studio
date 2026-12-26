// The Session page (ADR-0061): columns of groups and free columns, rows of
// scenes, one clip per column, launches on the beat of the show tempo. The
// server times every launch; this module only shows the State and builds
// messages, so that it can be tested without the DOM.
import type { Animation } from "../protocol/Animation";
import type { Attribute } from "../protocol/Attribute";
import type { Cell } from "../protocol/Cell";
import type { Layer } from "../protocol/Layer";
import type { Macro } from "../protocol/Macro";
import type { Script } from "../protocol/Script";
import { compile } from "./expression";
import type { ClientMessage } from "../protocol/ClientMessage";
import type { ColumnState } from "../protocol/ColumnState";
import type { Quantise } from "../protocol/Quantise";
import type { Scene } from "../protocol/Scene";
import type { SessionState } from "../protocol/SessionState";
import type { State } from "../protocol/State";

/** The panels the toolbar of Live opens; scenes are edited there and have
 * no navigation item of their own (FR-525). */
// @req FR-525
export const LIVE_PANELS = ["Scenes", "Palettes"] as const;
export type LivePanel = (typeof LIVE_PANELS)[number];

/** Beats in one bar (FR-455). */
export const BEATS_PER_BAR = 4;

/** What a cell of the grid holds. */
export type CellKind = "empty" | "look" | "animation" | "script" | "effect" | "stop";

export interface GridCell {
  kind: CellKind;
  /** Length in beats; 0 for a look that holds. */
  lengthBeats: number;
  animations: Animation[];
  /** The script of a script clip (FR-442). */
  script?: Script;
  /** The effect instance of an effect clip (FR-837). */
  instance?: string;
}

/** The choices of the launch quantisation, in menu order (FR-444). */
// @req FR-444
export const QUANTISE_OPTIONS: { value: Quantise; label: string }[] = [
  { value: "None", label: "At once" },
  { value: "Beat", label: "Next beat" },
  { value: "Bar", label: "Next bar" },
  { value: "TwoBars", label: "Next 2 bars" },
];

const EMPTY: SessionState = { quantise: "Bar", beat: 0, at_ms: 0, columns: [] };

/** The one show tempo in beats per minute (FR-381), shared with Live. */
export function tempoOf(state: State): number {
  return state.show_tempo ?? 120;
}

/** The Session page of the State; an empty one from an older server. */
export function sessionOf(state: State): SessionState {
  return state.session ?? EMPTY;
}

/** The columns: groups first, then free columns (FR-441). */
// @req FR-441
export function columnsOf(state: State): ColumnState[] {
  return sessionOf(state).columns;
}

/** Every animation of the clips of `scene`. */
// @req FR-442
export function sceneAnimations(scene: Scene): Animation[] {
  return Object.values(scene.clips ?? {}).flatMap((cell) =>
    cell?.type === "Clip" ? (cell.animations ?? []) : [],
  );
}

/** The cell of `scene` in `column`: a stop mark, an animation clip, the look
 * of the scene for the fixtures of the column's group, or nothing. */
// @req FR-441, FR-442, FR-520
export function cellOf(state: State, scene: Scene, column: ColumnState): GridCell {
  const cell = scene.clips?.[column.name];
  if (cell?.type === "Stop") return { kind: "stop", lengthBeats: 0, animations: [] };
  // @req FR-837
  if (cell?.type === "Effect") {
    return { kind: "effect", lengthBeats: 0, animations: [], instance: cell.instance };
  }
  const animations = cell?.type === "Clip" ? (cell.animations ?? []) : [];
  if (cell?.type === "Clip" && cell.script) {
    return { kind: "script", lengthBeats: cell.length_beats, animations, script: cell.script };
  }
  if (animations.length > 0 && cell?.type === "Clip") {
    return { kind: "animation", lengthBeats: cell.length_beats, animations };
  }
  const fixtures = column.group
    ? (state.groups.find((g) => g.name === column.name)?.fixtures ?? [])
    : [];
  const look = scene.values.some((v) => fixtures.includes(v.fixture));
  if (look || cell?.type === "Clip") return { kind: "look", lengthBeats: 0, animations: [] };
  return { kind: "empty", lengthBeats: 0, animations: [] };
}

/** Whether a cell holds a clip that can be launched. */
export function launchable(cell: GridCell): boolean {
  return cell.kind !== "empty" && cell.kind !== "stop";
}

/** The kind and length of a clip, e.g. "Animation · 2 bars" (FR-453). */
// @req FR-453
export function lengthLabel(cell: GridCell): string {
  switch (cell.kind) {
    case "look":
      return "Look · holds";
    case "stop":
      return "Stop";
    case "effect":
      return "Effect · holds";
    case "empty":
      return "Keeps running";
    case "script":
      return cell.lengthBeats > 0 ? `Script · ${cell.lengthBeats} beats` : "Script · holds";
    case "animation": {
      const beats = cell.lengthBeats;
      if (beats > 0 && beats % BEATS_PER_BAR === 0) {
        const bars = beats / BEATS_PER_BAR;
        return `Animation · ${bars} ${bars === 1 ? "bar" : "bars"}`;
      }
      return `Animation · ${beats} ${beats === 1 ? "beat" : "beats"}`;
    }
  }
}

/** The beat at `nowMs` at `bpm`, counted on from the State (ADR-0061). */
// @req FR-455
export function beatNow(session: SessionState, bpm: number, nowMs: number): number {
  return session.beat + ((nowMs - session.at_ms) / 60000) * bpm;
}

/** The bar (from 1) and the beat of 4 (from 1) of `beat` (FR-455). */
// @req FR-455
export function barAndBeat(beat: number): { bar: number; beat: number } {
  const whole = Math.floor(beat + 1e-6);
  const bar = Math.floor(whole / BEATS_PER_BAR) + 1;
  const inBar = (((whole % BEATS_PER_BAR) + BEATS_PER_BAR) % BEATS_PER_BAR) + 1;
  return { bar, beat: inBar };
}

/** Where a clip stands; a clip that waits to start or to stop is "waiting". */
export type ClipState = "playing" | "waiting" | "stopped";

/** The state of the clip of `scene` in `column` (FR-446). */
// @req FR-446
export function clipState(column: ColumnState, scene: string): ClipState {
  const queued = column.queued;
  if (queued && queued.scene === scene) return "waiting";
  if (column.playing === scene) return queued && queued.scene === null ? "waiting" : "playing";
  return "stopped";
}

/** "bar 3" or "bar 3, beat 2" for a moment counted from beat 0. */
function moment(beat: number): string {
  const at = barAndBeat(beat);
  return at.beat === 1 ? `bar ${at.bar}` : `bar ${at.bar}, beat ${at.beat}`;
}

/** The description of a waiting clip: when it starts or stops (FR-446). */
// @req FR-446
export function waitText(column: ColumnState, scene: string): string | undefined {
  const queued = column.queued;
  if (!queued) return undefined;
  if (queued.scene === scene) {
    return `${column.playing === scene ? "Restarts" : "Starts"} at ${moment(queued.beat)}`;
  }
  if (queued.scene === null && column.playing === scene) return `Stops at ${moment(queued.beat)}`;
  return undefined;
}

/** The position of a playing clip within its length, 0 to 1, starting again
 * at each repeat; a playing look is full (FR-452). */
// @req FR-452
export function progress(
  session: SessionState,
  bpm: number,
  column: ColumnState,
  scene: string,
  cell: GridCell,
  nowMs: number,
): number {
  if (column.playing !== scene) return 0;
  if (cell.kind === "look" || cell.lengthBeats <= 0) return 1;
  const played = Math.max(0, beatNow(session, bpm, nowMs) - (column.started_beat ?? 0));
  return (played % cell.lengthBeats) / cell.lengthBeats;
}

/** The head of a row: "playing" when all of its clips play, "waiting" when
 * some wait, otherwise how many clips it holds (FR-454). */
// @req FR-454
export function rowState(state: State, scene: Scene): string {
  const columns = columnsOf(state);
  const clips = columns.filter((c) => launchable(cellOf(state, scene, c)));
  if (clips.some((c) => clipState(c, scene.name) === "waiting")) return "waiting";
  if (clips.length > 0 && clips.every((c) => clipState(c, scene.name) === "playing")) {
    return "playing";
  }
  return `${clips.length} ${clips.length === 1 ? "clip" : "clips"}`;
}

/** The head of a column: whether it plays, waits to stop or is stopped (FR-454). */
// @req FR-454
export function columnState(column: ColumnState): "playing" | "waiting to stop" | "stopped" {
  if (column.playing === null) return "stopped";
  return column.queued?.scene === null ? "waiting to stop" : "playing";
}

/** Whether a clip plays or waits anywhere, so that Stop all has work. */
// @req FR-451
export function sessionActive(state: State): boolean {
  return columnsOf(state).some((c) => c.playing !== null || c.queued !== null);
}

// @req FR-445
export function launchMessage(column: string, scene: string): ClientMessage {
  return { type: "Launch", column, scene };
}

// @req FR-448
export function launchRowMessage(scene: string): ClientMessage {
  return { type: "LaunchRow", scene };
}

// @req FR-450
export function stopColumnMessage(column: string): ClientMessage {
  return { type: "StopColumn", column };
}

// @req FR-451
export function stopAllMessage(): ClientMessage {
  return { type: "StopAll" };
}

// @req FR-444
export function quantiseMessage(quantise: Quantise): ClientMessage {
  return { type: "SetQuantise", quantise };
}

/** The tempo field of the Session page; values outside 40 to 240 BPM are
 * not sent. It sets the one show tempo that Tap sets on Live. */
// @req FR-445
export function tempoMessage(bpm: number): ClientMessage | undefined {
  return Number.isFinite(bpm) && bpm >= 40 && bpm <= 240
    ? { type: "SetShowTempo", bpm, beat_one: false }
    : undefined;
}

/** What the chain strip of a column shows (FR-457): the playing clip, its
 * animations, the devices of its chain, the fixtures of the column and its
 * macros. */
// @req FR-457
export function columnChain(
  state: State,
  column: ColumnState,
): {
  clip: string | null;
  animations: string[];
  fixtures: string[];
  devices: string[];
  macros: Macro[];
} {
  const scene = state.scenes.find((s) => s.name === column.playing);
  const animations = scene ? cellOf(state, scene, column).animations.map((a) => a.name) : [];
  const ids = column.group
    ? (state.groups.find((g) => g.name === column.name)?.fixtures ?? [])
    : [];
  const fixtures = ids.map(
    (id) => state.fixtures.find((f) => f.id === id)?.name ?? `Fixture ${String(id)}`,
  );
  const chain = state.session?.chains?.[column.name];
  return {
    clip: column.playing,
    animations,
    fixtures,
    devices: chain?.devices.map((d) => d.name) ?? [],
    macros: chain?.macros ?? [],
  };
}

/** The column shown on the phone after a step of `delta`, kept in range (FR-507). */
// @req FR-507
export function stepColumn(index: number, count: number, delta: number): number {
  if (count <= 0) return 0;
  return Math.min(count - 1, Math.max(0, index + delta));
}

/** The step of a sideways swipe of `dx` pixels: left shows the next column (FR-507). */
// @req FR-507
export function swipeStep(dx: number, threshold = 40): -1 | 0 | 1 {
  if (dx <= -threshold) return 1;
  if (dx >= threshold) return -1;
  return 0;
}

/** How often the beat display changes: every frame, or with reduced motion
 * at most once per beat (NFR-051). */
// @req NFR-051
export function refreshMs(bpm: number, reduced: boolean): number | "frame" {
  return reduced ? 60000 / bpm : "frame";
}

/** The attributes a script clip can drive (FR-442). */
export const SCRIPT_ATTRIBUTES: Attribute[] = ["Intensity", "Red", "Green", "Blue", "Pan", "Tilt"];

/** The cell for a script clip with `formula`; a refused text keeps the last
 * valid formula of `before` beside it (FR-494, FR-551). */
// @req FR-442, FR-494, FR-551
export function scriptCell(
  before: Script | undefined,
  formula: string,
  attribute: Attribute,
  layer: Layer,
): Cell {
  const last_valid = compile(formula).ok ? formula : (before?.last_valid ?? "");
  return {
    type: "Clip",
    length_beats: 0,
    script: { formula, last_valid, attribute, layer },
  };
}

/** The cell that holds the effect instance `name` (FR-837). */
// @req FR-837
export function instanceCell(name: string): Cell {
  return { type: "Effect", instance: name };
}

/** Puts `cell` into the cell of `scene` in `column`, or empties it (FR-442). */
export function setClipMessage(scene: string, column: string, cell: Cell | null): ClientMessage {
  return { type: "SetClip", scene, column, cell };
}

/** The name a clip cell shows: its first animation, "Script", or the scene of a look (board Session). */
// @req FR-442, FR-453
export function clipName(cell: GridCell, scene: string): string {
  if (cell.kind === "animation") return cell.animations[0]?.name ?? scene;
  if (cell.kind === "script") return "Script";
  if (cell.kind === "effect") return cell.instance ?? scene;
  return scene;
}

/** The kind and length under the name of a clip: "animation · 4 bars", "look · holds" (FR-453). */
// @req FR-453
export function clipSub(cell: GridCell): string {
  const text = lengthLabel(cell);
  return text.charAt(0).toLowerCase() + text.slice(1);
}

/** The outline of the icon of a clip kind (a 24 × 24 path). */
export const CLIP_ICON: Record<CellKind, string> = {
  animation: "M2 12c2.5-7 5-7 7.5 0s5 7 7.5 0 3.5-5 5-3",
  look: "M4 5h16v14H4zM4 12h16",
  script:
    "M9 4c-3 0-3 3-3 5s-1 3-3 3c2 0 3 1 3 3s0 5 3 5M15 4c3 0 3 3 3 5s1 3 3 3c-2 0-3 1-3 3s0 5-3 5",
  effect: "M13 2L4 14h7l-1 8 9-12h-7z",
  stop: "M5 5h14v14H5z",
  empty: "M5 12h14",
};

/** The number of devices in the chain of a column, "2 devices" (board Session). */
// @req FR-457, FR-460
export function deviceCount(state: State, column: ColumnState): string {
  const n = state.session?.chains?.[column.name]?.devices.length ?? 0;
  return `${String(n)} ${n === 1 ? "device" : "devices"}`;
}

/** What the Stop button of a column says: Stop, stopping… or stopped (FR-450, FR-454). */
// @req FR-450, FR-454
export function stopText(column: ColumnState): string {
  const state = columnState(column);
  return state === "playing" ? "Stop" : state === "stopped" ? "stopped" : "stopping…";
}

/** The sentence under a launch button: "playing", "waiting…" or the number of clips (FR-454). */
export function rowSub(state: State, scene: Scene): string {
  const text = rowState(state, scene);
  return text === "waiting" ? "waiting…" : text;
}

/** The icon outline and the colour of a device card of the chain strip (board Session). */
// @req FR-457, FR-467
export function deviceLook(kind: "animation" | "movement" | "effect" | "script"): {
  icon: string;
  colour: string;
} {
  switch (kind) {
    case "animation":
      return { icon: CLIP_ICON.animation, colour: "#3fb8af" };
    case "movement":
      return { icon: "M12 12c-3-4-8-4-8 0s5 4 8 0 8-4 8 0-5 4-8 0z", colour: "#b57cf0" };
    case "effect":
      return { icon: "M13 2L4 14h7l-1 8 9-12h-7z", colour: "#ff7a90" };
    case "script":
      return { icon: CLIP_ICON.script, colour: "#e0c341" };
  }
}

/** The colour of a clip kind on the grid (board Session). */
export function clipColour(kind: CellKind): string {
  if (kind === "effect") return "#ff7a90";
  return kind === "animation" ? "#3fb8af" : kind === "script" ? "#e0c341" : "#e8a33d";
}

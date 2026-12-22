// Running, editing, copying and pasting animations (US-057 to US-062).
/* eslint-disable @typescript-eslint/no-unused-vars -- stubs until US-057 to US-062 are implemented */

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
}

/** The settings that can be pasted, in groups. */
export type SettingGroup = "pattern" | "size" | "speed" | "spread" | "mode" | "fades" | "group";

/** Where the clipboard of this device is kept, e.g. `localStorage`. */
export interface ClipStore {
  getItem(key: string): string | null;
  setItem(key: string, value: string): void;
}

/** Number and list of the running animations. */
export function runningSummary(_animations: Animation[]): {
  count: number;
  items: { id: number; name: string; group: string }[];
} {
  throw new Error("not implemented yet");
}

/** A stop request for every running animation, each with its own fade-out time. */
export function stopAll(_animations: Animation[]): { id: number; fadeOut: number }[] {
  throw new Error("not implemented yet");
}

export interface EditSession {
  before: Animation;
  isNew: boolean;
}

export function beginEdit(_animation: Animation, _isNew: boolean): EditSession {
  throw new Error("not implemented yet");
}

/** What Cancel does: settings to restore at once, and whether the animation fades out or is removed. */
export function cancelEdit(
  _session: EditSession,
  _edited: Animation,
): { restore: Animation | null; keepPhase: boolean; fadeOut: boolean; remove: boolean } {
  throw new Error("not implemented yet");
}

/** The running animations a scene does not contain, offered unticked when it is saved. */
export function offerOnSave(
  _sceneAnimations: string[],
  _running: Animation[],
): { name: string; ticked: boolean }[] {
  throw new Error("not implemented yet");
}

/** What a tap control shows for its animation at `phase` (0 to 1) of the cycle. */
export function tapDisplay(
  _animation: Animation,
  _phase: number,
): { text: string; flash: boolean } {
  throw new Error("not implemented yet");
}

export function copyAnimation(_animation: Animation, _store: ClipStore): void {
  throw new Error("not implemented yet");
}

/** The name of the copied animation on this device, or `null`. */
export function clipboardName(_store: ClipStore): string | null {
  throw new Error("not implemented yet");
}

/** Whether Paste settings can be chosen on this device. */
export function canPaste(_store: ClipStore): boolean {
  throw new Error("not implemented yet");
}

/** The targets with the chosen settings of the copied animation, and the names skipped for shape or steps. */
export function pasteSettings(
  _store: ClipStore,
  _targets: Animation[],
  _groups: SettingGroup[],
): { result: Animation[]; skipped: string[] } {
  throw new Error("not implemented yet");
}

/** The list with a stopped copy of each animation in `ids`, next to its original. */
export function duplicate(_animations: Animation[], _ids: number[], _nextId: number): Animation[] {
  throw new Error("not implemented yet");
}

/** Remembers the animations before a paste or duplicate and gives them back within `windowMs`. */
export function createUndo(_windowMs: number): {
  record(before: Animation[], at: number): void;
  undo(at: number): Animation[] | null;
} {
  throw new Error("not implemented yet");
}

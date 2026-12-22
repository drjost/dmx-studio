// Running, editing, copying and pasting animations (US-057 to US-062).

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

/** Whether to warn about photosensitive seizures for this animation; not implemented yet. */
export function flashWarning(animation: Animation): boolean {
  void animation;
  return false;
}

/** The speed of a cycle time in seconds, in seconds and in beats per minute; not implemented yet. */
export function speedText(cycle: number): { seconds: string; bpm: string } {
  void cycle;
  return { seconds: "", bpm: "" };
}

/** The cycle time in seconds of a speed in beats per minute; not implemented yet. */
export function cycleFromBpm(bpm: number): number {
  void bpm;
  return 0;
}

/** A tap-tempo control: each tap at `at` milliseconds gives the new cycle time in seconds, or `null`; not implemented yet. */
export function createTapTempo(): { tap(at: number): number | null } {
  return {
    tap(at) {
      void at;
      return null;
    },
  };
}

/** The presets a new animation starts from; not implemented yet. */
export const PRESETS: readonly string[] = [];

/** A new, stopped animation from the preset `preset` on the group `group`; not implemented yet. */
export function fromPreset(preset: string, group: string, id: number): Animation {
  void [preset, group];
  return {
    id,
    name: "",
    group: "",
    kind: "intensity",
    shape: "",
    steps: [],
    size: 0,
    cycle: 0,
    spread: 0,
    order: "forward",
    mode: "absolute",
    fadeIn: 0,
    fadeOut: 0,
    running: false,
  };
}

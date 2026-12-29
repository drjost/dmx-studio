// The editor of the press and release lists of a button (FR-1070, ADR-0125):
// one table entry per action type with its name and fields, and the edits of
// the lists. Free of the DOM.
import type { Action } from "../protocol/Action";
import type { Control } from "../protocol/Control";
import type { Layout } from "../protocol/Layout";
import type { Link } from "../protocol/Link";
import type { State } from "../protocol/State";
import type { Switching } from "../protocol/Switching";
import { releaseOfToggle, toActions } from "./actions";
import { FUNCTIONS, targetName } from "./pages";
import { changeOf, DEFAULT_CHANGE } from "./palettes";
import { columnsOf } from "./session";

/** What the fields of an action choose from. */
export interface Context {
  show: State;
  layout: Layout;
  control: Control;
}

export interface Option {
  value: string;
  label: string;
}

/** One value of an action and how it is shown and set. */
export type Field = {
  label: string;
  /** Whether the action has this value at all. */
  when?: (action: Action) => boolean;
} & (
  | {
      input: "choice";
      options: (context: Context) => Option[];
      get: (action: Action) => string;
      set: (action: Action, value: string, context: Context) => Action;
    }
  | {
      input: "number";
      min: number;
      max: number;
      step: number;
      get: (action: Action) => number | undefined;
      set: (action: Action, value: number | undefined) => Action;
    }
  | {
      input: "ids";
      options: (context: Context) => Option[];
      get: (action: Action) => number[];
      set: (action: Action, value: number[]) => Action;
    }
);

export interface ActionKind {
  name: string;
  group: "Scenes" | "Effects" | "Flash" | "Channels" | "Palettes" | "Session" | "Show" | "Tempo";
  fields: Field[];
  /** Kept for shows that hold such an action, offered to no one (FR-1261). */
  session?: boolean;
  /** The action as it is added; `null` where the show has nothing for it. */
  make: (context: Context) => Action | null;
}

type Of<T extends Action["type"]> = Extract<Action, { type: T }>;
type Names = (context: Context) => string[];

const options = (names: string[]): Option[] => names.map((n) => ({ value: n, label: n }));

const scenes: Names = (c) => c.show.scenes.map((s) => s.name);
const instances: Names = (c) => (c.show.effects?.instances ?? []).map((i) => i.name);
const groups: Names = (c) => c.show.groups.map((g) => g.name);
const palettes: Names = (c) => c.show.palettes.map((p) => p.name);
const columns: Names = (c) => columnsOf(c.show).map((col) => col.name);
const pages: Names = (c) => c.layout.pages.map((p) => p.name);

/** A choice among names of the show, kept in `key`. */
function named(label: string, key: string, names: Names): Field {
  return {
    label,
    input: "choice",
    options: (c) => options(names(c)),
    get: (a) => String((a as unknown as Record<string, unknown>)[key] ?? ""),
    set: (a, value) => ({ ...a, [key]: value }) as Action,
  };
}

/** A number kept in `key`. */
function number(label: string, key: string, min: number, max: number, step = 1): Field {
  return {
    label,
    input: "number",
    min,
    max,
    step,
    get: (a) => (a as unknown as Record<string, number | undefined>)[key],
    set: (a, value) =>
      ({ ...a, [key]: Math.min(max, Math.max(min, value ?? min)) }) as unknown as Action,
  };
}

const level = (max = 100) => number("Level %", "level", 0, max);
const universe = number("Universe", "universe", 1, 32_767);
const channel = number("Channel", "channel", 1, 512);

/** An entry for an action that names one thing of the show, maybe with a level. */
function ofName<T extends Action["type"]>(
  name: string,
  group: ActionKind["group"],
  label: string,
  key: string,
  names: Names,
  start: (first: string) => Of<T>,
  more: Field[] = [],
): ActionKind {
  return {
    name,
    group,
    fields: [named(label, key, names), ...more],
    make: (c) => {
      const first = names(c)[0];
      return first === undefined ? null : start(first);
    },
  };
}

/** An entry for an action without values. */
const plain = (name: string, group: ActionKind["group"], action: Action): ActionKind => ({
  name,
  group,
  fields: [],
  make: () => action,
});

const MODES: Switching[] = ["On", "Off", "Toggle"];
const mode: Field = {
  label: "Switch",
  input: "choice",
  options: () => options(MODES),
  get: (a) => (a as Of<"Blackout">).mode,
  set: (a, value) => ({ ...a, mode: value as Switching }) as Action,
};

const fixtureOptions = (c: Context): Option[] =>
  c.show.fixtures.map((f) => ({ value: String(f.id), label: f.name }));

/** The channel a Set channel action writes: a group channel, or a raw DMX channel. */
const RAW = "Channel value";
const groupChannels = (c: Context): Link[] =>
  (c.show.group_channels ?? []).flatMap((g) =>
    g.channels.map((ch): Link => ({ type: "GroupChannel", group: g.group, channel: ch.name })),
  );
const channelTarget = (a: Action) => (a as Of<"SetChannel">).target;
const isRaw = (a: Action) => channelTarget(a).type === "Channel";
const linkValue = (link: Link) =>
  link.type === "GroupChannel" ? JSON.stringify([link.group, link.channel]) : RAW;
const rawPart = (label: string, key: "universe" | "channel", max: number): Field => ({
  label,
  input: "number",
  min: 1,
  max,
  step: 1,
  when: isRaw,
  get: (a) => {
    const t = channelTarget(a);
    return t.type === "Channel" ? t[key] : undefined;
  },
  set: (a, value) =>
    ({
      ...a,
      target: { ...channelTarget(a), [key]: Math.min(max, Math.max(1, value ?? 1)) },
    }) as Action,
});
const setChannelTarget: Field = {
  label: "Channel of",
  input: "choice",
  options: (c) => [
    ...groupChannels(c).map((l) => ({ value: linkValue(l), label: targetName(l, c.show) })),
    { value: RAW, label: RAW },
  ],
  get: (a) => linkValue(channelTarget(a)),
  set: (a, value, c) => {
    const current = channelTarget(a);
    const target: Link | undefined =
      value === RAW
        ? current.type === "Channel"
          ? current
          : { type: "Channel", universe: c.show.universes[0]?.universe ?? 1, channel: 1 }
        : groupChannels(c).find((l) => linkValue(l) === value);
    return target ? ({ ...a, target } as Action) : a;
  },
};

const change = (a: Action) => (a as Of<"MasterPalette">).change;

/**
 * Every action a button can run (FR-1054 to FR-1067). A new action type is
 * one entry here; the type checker asks for it.
 */
// @req FR-1070, FR-1054
export const ACTION_KINDS: Record<Action["type"], ActionKind> = {
  RecallScene: ofName("Recall scene", "Scenes", "Scene", "name", scenes, (name) => ({
    type: "RecallScene",
    name,
  })),
  // @req FR-1063, FR-1064, FR-1065
  PreviousScene: plain("Previous scene", "Scenes", { type: "PreviousScene" }),
  DefaultScene: plain("Default scene", "Scenes", { type: "DefaultScene" }),
  SaveScene: plain("Save current scene", "Scenes", { type: "SaveScene" }),
  // @req FR-1411, FR-1509
  SaveState: plain("Save state", "Scenes", { type: "SaveState" }),
  RecallState: plain("Recall state", "Scenes", { type: "RecallState" }),
  NoScene: plain("No scene", "Scenes", { type: "NoScene" }),
  FlashScene: ofName("Flash scene", "Flash", "Scene", "name", scenes, (name) => ({
    type: "FlashScene",
    name,
  })),
  StartEffect: ofName("Start effect", "Effects", "Effect", "name", instances, (name) => ({
    type: "StartEffect",
    name,
  })),
  StopEffect: ofName("Stop effect", "Effects", "Effect", "name", instances, (name) => ({
    type: "StopEffect",
    name,
  })),
  ToggleEffect: ofName("Toggle effect", "Effects", "Effect", "name", instances, (name) => ({
    type: "ToggleEffect",
    name,
  })),
  FlashEffect: ofName("Flash effect", "Flash", "Effect", "name", instances, (name) => ({
    type: "FlashEffect",
    name,
  })),
  RestartEffect: ofName("Restart effect", "Effects", "Effect", "name", instances, (name) => ({
    type: "RestartEffect",
    name,
  })),
  EffectSpeed: ofName(
    "Effect speed",
    "Effects",
    "Effect",
    "name",
    instances,
    (name) => ({ type: "EffectSpeed", name, level: 100 }),
    [level(200)],
  ),
  EffectSize: ofName(
    "Effect size",
    "Effects",
    "Effect",
    "name",
    instances,
    (name) => ({ type: "EffectSize", name, level: 100 }),
    [level()],
  ),
  FlashGroup: ofName("Flash group", "Flash", "Group", "group", groups, (group) => ({
    type: "FlashGroup",
    group,
  })),
  FlashFixture: {
    name: "Flash fixture",
    group: "Flash",
    fields: [
      {
        label: "Fixture",
        input: "choice",
        options: fixtureOptions,
        get: (a) => String((a as Of<"FlashFixture">).fixture),
        set: (a, value) => ({ ...a, fixture: Number(value) }) as Action,
      },
    ],
    make: (c) => {
      const first = c.show.fixtures[0];
      return first ? { type: "FlashFixture", fixture: first.id } : null;
    },
  },
  FlashFixtures: {
    name: "Flash fixtures",
    group: "Flash",
    fields: [
      {
        label: "Fixtures",
        input: "ids",
        options: fixtureOptions,
        get: (a) => (a as Of<"FlashFixtures">).fixtures,
        set: (a, fixtures) => ({ ...a, fixtures }) as Action,
      },
    ],
    make: (c) => {
      const first = c.show.fixtures[0];
      return first ? { type: "FlashFixtures", fixtures: [first.id] } : null;
    },
  },
  FlashChannel: {
    name: "Flash channel",
    group: "Flash",
    fields: [universe, channel, level()],
    make: (c) => ({
      type: "FlashChannel",
      universe: c.show.universes[0]?.universe ?? 1,
      channel: 1,
      level: 100,
    }),
  },
  // The hold of the Switch input of an effect the button is linked to (FR-846).
  FlashSwitch: plain("Switch input while held", "Flash", { type: "FlashSwitch" }),
  SetChannel: {
    name: "Set channel",
    group: "Channels",
    fields: [
      setChannelTarget,
      rawPart("Universe", "universe", 32_767),
      rawPart("Channel", "channel", 512),
      level(),
    ],
    make: (c) => ({
      type: "SetChannel",
      target: groupChannels(c)[0] ?? {
        type: "Channel",
        universe: c.show.universes[0]?.universe ?? 1,
        channel: 1,
      },
      level: 100,
    }),
  },
  MasterPalette: ofName(
    "Master palette",
    "Palettes",
    "Palette",
    "palette",
    palettes,
    (palette) => ({ type: "MasterPalette", palette, change: DEFAULT_CHANGE }),
    [
      {
        label: "Change",
        input: "choice",
        options: () => options(["Cut", "Fade"]),
        get: (a) => (change(a).fade ? "Fade" : "Cut"),
        set: (a, value) => ({ ...a, change: { ...change(a), fade: value === "Fade" } }) as Action,
      },
      {
        label: "Fade time in seconds",
        input: "number",
        min: 0.1,
        max: 30,
        step: 0.1,
        when: (a) => change(a).fade,
        get: (a) => change(a).fade_ms / 1000,
        set: (a, value) => ({ ...a, change: changeOf(true, value ?? NaN) }) as Action,
      },
    ],
  ),
  NextPalette: plain("Next palette", "Palettes", { type: "NextPalette" }),
  PreviousPalette: plain("Previous palette", "Palettes", { type: "PreviousPalette" }),
  Blackout: {
    name: "Blackout",
    group: "Show",
    fields: [mode],
    make: () => ({ type: "Blackout", mode: "Toggle" }),
  },
  Freeze: {
    name: "Freeze",
    group: "Show",
    fields: [mode],
    make: () => ({ type: "Freeze", mode: "Toggle" }),
  },
  // @req FR-1261, FR-1262
  LaunchClip: {
    name: "Launch clip",
    group: "Session",
    session: true,
    fields: [named("Scene", "scene", scenes), named("Column", "column", columns)],
    make: (c) => {
      const scene = scenes(c)[0];
      const column = columns(c)[0];
      return scene && column ? { type: "LaunchClip", column, scene } : null;
    },
  },
  LaunchRow: {
    ...ofName("Launch row", "Session", "Scene", "scene", scenes, (scene) => ({
      type: "LaunchRow",
      scene,
    })),
    session: true,
  },
  StopColumn: {
    ...ofName("Stop column", "Session", "Column", "column", columns, (column) => ({
      type: "StopColumn",
      column,
    })),
    session: true,
  },
  Function: {
    name: "Function",
    group: "Show",
    fields: [
      {
        label: "Function",
        input: "choice",
        options: () => FUNCTIONS.map((f) => ({ value: f.function, label: f.name })),
        get: (a) => (a as Of<"Function">).function,
        set: (a, value) => ({ ...a, function: value }) as Action,
      },
    ],
    make: () => ({ type: "Function", function: "NextScene" }),
  },
  GrandMaster: {
    name: "Grand master",
    group: "Show",
    fields: [level()],
    make: () => ({ type: "GrandMaster", level: 100 }),
  },
  TapTempo: plain("Tap tempo", "Tempo", { type: "TapTempo" }),
  DoubleTempo: plain("Double tempo", "Tempo", { type: "DoubleTempo" }),
  HalveTempo: plain("Halve tempo", "Tempo", { type: "HalveTempo" }),
  SetTempo: {
    name: "Set tempo",
    group: "Tempo",
    fields: [number("BPM", "bpm", 40, 240)],
    make: () => ({ type: "SetTempo", bpm: 120 }),
  },
  FadeTime: {
    name: "Fade time",
    group: "Show",
    fields: [
      {
        label: "Seconds (empty: off)",
        input: "number",
        min: 0,
        max: 60,
        step: 0.1,
        get: (a) => (a as Of<"FadeTime">).seconds,
        set: (a, value) =>
          value === undefined ? { type: "FadeTime" } : ({ ...a, seconds: value } as Action),
      },
    ],
    make: () => ({ type: "FadeTime", seconds: 0 }),
  },
  NextRecallInstantly: plain("Next recall instantly", "Show", { type: "NextRecallInstantly" }),
  // @req FR-1271
  NextPage: plain("Next page", "Show", { type: "NextPage" }),
  PreviousPage: plain("Previous page", "Show", { type: "PreviousPage" }),
  GoToPage: {
    name: "Go to page",
    group: "Show",
    fields: [
      {
        label: "Page",
        input: "choice",
        // @req FR-1261: control pages only.
        options: (c) => options(pages(c)),
        get: (a) => (a as Of<"GoToPage">).page ?? "",
        set: (_, page) => (page === "" ? { type: "GoToPage" } : { type: "GoToPage", page }),
      },
    ],
    make: (c) => {
      const page = pages(c)[0];
      return page === undefined ? null : { type: "GoToPage", page };
    },
  },
};

/** Whether the action works on the hidden Session page (FR-1262). */
// @req FR-1262, FR-1553
export function isSessionAction(action: Action): boolean {
  if (action.type === "GoToPage") return action.page === undefined;
  return ACTION_KINDS[action.type].session ?? false;
}

export type Section = "press" | "release";

export interface Place {
  section: Section;
  index: number;
}

/** The button with its lists changed by `edit`. */
function edited(control: Control, edit: (lists: Record<Section, Action[]>) => void): Control {
  const from = toActions(control);
  const lists = { press: [...(from.press ?? [])], release: [...(from.release ?? [])] };
  edit(lists);
  const out: Control = { ...from, ...lists };
  delete out.behaviour;
  if (lists.press.length === 0) delete out.press;
  if (lists.release.length === 0) delete out.release;
  return out;
}

/** The button with the action at the end of the list. */
// @req FR-1070
export const addAction = (control: Control, section: Section, action: Action) =>
  edited(control, (lists) => lists[section].push(action));

export const removeAction = (control: Control, section: Section, index: number) =>
  edited(control, (lists) => lists[section].splice(index, 1));

export const changeAction = (control: Control, section: Section, index: number, action: Action) =>
  edited(control, (lists) => lists[section].splice(index, 1, action));

/** The button with an action dragged to the place `to`, in either list. */
// @req FR-1070
export const moveAction = (control: Control, from: Place, to: Place) =>
  edited(control, (lists) => {
    const [action] = lists[from.section].splice(from.index, 1);
    if (action) lists[to.section].splice(to.index, 0, action);
  });

/**
 * The button set to Latch or not; a new Latch button without a release list
 * gets what the behaviour Toggle did.
 */
// @req FR-1070, FR-1053
export function setLatch(control: Control, latch: boolean): Control {
  const out = edited(control, (lists) => {
    if (latch && lists.release.length === 0) lists.release = releaseOfToggle(lists.press);
  });
  if (latch) return { ...out, latch };
  delete out.latch;
  return out;
}

/** The change that writes the lists of `next` in place of what the control had. */
export function listsChange(next: Control): Partial<Control> {
  return {
    press: next.press,
    release: next.release,
    latch: next.latch,
    targets: next.targets,
    behaviour: undefined,
    link: undefined,
    sends: undefined,
  };
}

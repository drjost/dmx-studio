// The logic of the effects screen (docs/prototypes/effect-targets): the input
// table, the output matrix, the targets, the order and the menu of the
// instances. Free of the DOM; the server checks every change again.
//
// @req FR-960, FR-961, FR-962, FR-963, FR-965, FR-972, FR-975, FR-980
// @req FR-982, FR-984, FR-985, FR-986, FR-987, FR-988, FR-989, FR-996
import {
  STEPS,
  addBuiltin,
  buttonNames,
  faderNames,
  freeName,
  normalise,
  setSource,
  type BuiltInChoice,
} from "./effects";
import { channelChoice, drivesGroupChannel, groupMembers, instanceLanes } from "./mixing";
import type { ClientMessage } from "../protocol/ClientMessage";
import type { Control } from "../protocol/Control";
import type { EffectChannel } from "../protocol/EffectChannel";
import type { EffectConnection } from "../protocol/EffectConnection";
import type { EffectDefinition } from "../protocol/EffectDefinition";
import type { EffectInput } from "../protocol/EffectInput";
import type { EffectInstance } from "../protocol/EffectInstance";
import type { EffectTarget } from "../protocol/EffectTarget";
import type { FixtureState } from "../protocol/FixtureState";
import type { Layout } from "../protocol/Layout";
import type { State } from "../protocol/State";

export type Direction = "LeftToRight" | "RightToLeft" | "Mirror" | "CentreOut" | "SameForAll";

export const DIRECTIONS: { value: Direction; label: string }[] = [
  { value: "LeftToRight", label: "Left to right" },
  { value: "RightToLeft", label: "Right to left" },
  { value: "Mirror", label: "Mirror" },
  { value: "CentreOut", label: "Center out" },
  { value: "SameForAll", label: "Same for all" },
];

/** An instance with the fields of FR-971 and FR-974. */
export type Instance = EffectInstance & { direction?: Direction; each_target?: boolean };

export const directionOf = (i: Instance): Direction => i.direction ?? "LeftToRight";

export const instancesIn = (show: State): Instance[] => show.effects?.instances ?? [];

export const definitionOf = (show: State, i: EffectInstance): EffectDefinition | undefined =>
  show.effects?.definitions?.find((d) => d.name === i.definition);

const sameName = (a: string, b: string) => a.toLowerCase() === b.toLowerCase();
const sameTarget = (a: EffectTarget | undefined, b: EffectTarget | undefined) =>
  JSON.stringify(a ?? null) === JSON.stringify(b ?? null);

type ChannelTarget = EffectTarget & { type: "GroupChannel" };
const isChannel = (t: EffectTarget): t is ChannelTarget => t.type === "GroupChannel";

/** The attributes of a fixture, each once; a fine channel repeats one. */
const attributesOf = (f: FixtureState) => [...new Set(f.channels)];

const fixtureById = (show: State, id: number) => show.fixtures.find((f) => f.id === id);
export const fixtureName = (show: State, id: number) =>
  fixtureById(show, id)?.name ?? `Fixture ${id}`;

/** The group channels a group has of its own, which can be a target. */
export function channelsOfGroup(show: State, group: string) {
  return (show.group_channels?.find((g) => g.group === group)?.channels ?? []).filter(
    (c) => c.kind !== "Automatic",
  );
}

export function channelLabel(show: State, t: ChannelTarget): string {
  const found = show.group_channels
    ?.find((g) => g.group === t.group)
    ?.channels.find((c) => c.name === t.channel);
  return found?.label ?? t.channel;
}

export function targetName(show: State, t: EffectTarget): string {
  if (t.type === "Group") return t.group;
  if (t.type === "Fixture") return fixtureName(show, t.fixture);
  return `${t.group} › ${channelLabel(show, t)}`;
}

// ---- which fixtures an instance reaches ----------------------------------

/** The first targeted group that holds `fixture` (FR-996). */
export function ownerOf(show: State, i: EffectInstance, fixture: number): string | null {
  for (const t of i.targets ?? []) {
    if (t.type === "Group" && groupMembers(show, t.group).includes(fixture)) return t.group;
  }
  return null;
}

/** The fixtures of the targets, each once, in the order of the instance. */
export function orderOf(show: State, i: EffectInstance): number[] {
  const members = [
    ...new Set(
      (i.targets ?? []).flatMap((t) =>
        t.type === "Group" ? groupMembers(show, t.group) : t.type === "Fixture" ? [t.fixture] : [],
      ),
    ),
  ].filter((id) => fixtureById(show, id));
  const ordered = (i.order ?? []).filter((f) => members.includes(f));
  return [...ordered, ...members.filter((f) => !ordered.includes(f))];
}

/** Whether the instance acts on a fixture of `target`, or on the group channel. */
// @req FR-987
export function usesTarget(show: State, i: EffectInstance, target: EffectTarget): boolean {
  if (target.type === "GroupChannel") {
    return (i.targets ?? []).some((t) => sameTarget(t, target));
  }
  const of = target.type === "Group" ? groupMembers(show, target.group) : [target.fixture];
  return orderOf(show, i).some((f) => of.includes(f));
}

// ---- per-fixture lanes and Direction --------------------------------------

/**
 * The outputs of a definition whose value can differ per fixture: a step
 * before them reads Fixture or Position, is a Spread or Pattern, or draws a
 * Random value per fixture (FR-973).
 */
export function perFixtureOutputs(d: EffectDefinition): Set<string> {
  const differs = new Set(
    d.inputs
      .filter((i) => i.builtin !== undefined && !["Tempo", "Before"].includes(i.builtin))
      .map((i) => i.name),
  );
  for (const step of d.steps ?? []) {
    if (step.bypass) continue;
    const own =
      step.kind === "Spread" ||
      step.kind === "Pattern" ||
      (step.kind === "Random" && (step.settings?.per_fixture?.value ?? 1) >= 0.5) ||
      STEPS[step.kind].settings.some((s) => {
        const setting = step.settings?.[s.name];
        return setting?.lane !== undefined && !setting.unset && differs.has(setting.lane);
      });
    for (const write of step.writes) {
      if (write.lane === null) continue;
      const formula = write.formula?.text ?? "";
      const words: string[] = formula.match(/[A-Za-z_][A-Za-z0-9_]*/g) ?? [];
      if (own || words.some((w) => w === "i" || w === "n" || differs.has(w))) {
        differs.add(write.lane);
      }
    }
  }
  return new Set(
    d.outputs.filter((o) => o.lane !== null && differs.has(o.lane)).map((o) => o.name),
  );
}

export const isPhased = (d: EffectDefinition): boolean => perFixtureOutputs(d).size > 0;

/** Whether the row of the instance offers Direction (FR-972). */
export function showDirection(show: State, i: EffectInstance): boolean {
  const d = definitionOf(show, i);
  return d !== undefined && isPhased(d) && (i.targets ?? []).length > 0;
}

/** Whether the lane is per fixture and the instance has not made all the same. */
function varies(show: State, i: Instance, lane: string): boolean {
  const d = definitionOf(show, i);
  return d !== undefined && directionOf(i) !== "SameForAll" && perFixtureOutputs(d).has(lane);
}

/** Whether a per-fixture lane would drive a group channel target (FR-975). */
export function phasedError(show: State, i: Instance): boolean {
  return instanceLanes(show, i).some(
    (lane) =>
      varies(show, i, lane) &&
      (i.targets ?? []).filter(isChannel).some((t) => drivesGroupChannel(i, lane, t)),
  );
}

// ---- the input table -------------------------------------------------------

/** Live values the client does not find in the show. */
export interface LiveLevels {
  /** Percent by "instance:output". */
  outputs?: Record<string, number>;
  /** Percent by "group:channel". */
  groups?: Record<string, number>;
}

export interface InputRow {
  name: string;
  input: EffectInput;
  source: string;
  /** The current level, 0 to 1. */
  share: number;
}

const round = (value: number) => Math.round(value * 100) / 100;

function sourceText(show: State, input: EffectInput, c: EffectConnection | undefined): string {
  switch (c?.from) {
    case "Control":
      return `${buttonNames(show).includes(c.control) ? "Button" : "Fader"} ${c.control}`;
    case "GroupChannel":
      return `Channel ${c.group} › ${c.channel}`;
    case "Output":
      return `${c.instance}:${c.output}`;
    default:
      return `Fixed ${round(c ? c.value : input.default)}`;
  }
}

function shareOf(
  show: State,
  input: EffectInput,
  c: EffectConnection | undefined,
  live: LiveLevels,
): number {
  const fallback = () => normalise(input.kind, input.default);
  let share: number;
  switch (c?.from) {
    case "Control": {
      const level = show.control_levels?.find((l) => l.control === c.control)?.level;
      if (input.kind.type === "Switch") {
        const on = show.switched_on?.includes(c.control) || (level ?? 0) > 50;
        return on ? 1 : 0;
      }
      share = level === undefined ? fallback() : level / 100;
      break;
    }
    case "Output": {
      const level = live.outputs?.[`${c.instance}:${c.output}`];
      share = level === undefined ? fallback() : level / 100;
      break;
    }
    case "GroupChannel": {
      const level = live.groups?.[`${c.group}:${c.channel}`];
      share = level === undefined ? fallback() : level / 100;
      break;
    }
    case "Fixed":
      share = normalise(input.kind, c.value);
      break;
    default:
      share = fallback();
  }
  return Math.min(1, Math.max(0, share));
}

export const connectable = (d: EffectDefinition | undefined) =>
  (d?.inputs ?? []).filter((i) => !i.builtin);

/** Each input of an instance as source, level and name (FR-982). */
export function inputRows(show: State, i: Instance, live: LiveLevels = {}): InputRow[] {
  return connectable(definitionOf(show, i)).map((input) => {
    const c = i.inputs?.[input.name];
    return {
      name: input.name,
      input,
      source: sourceText(show, input, c),
      share: shareOf(show, input, c, live),
    };
  });
}

// ---- where an input gets its value -----------------------------------------

export interface Choice {
  label: string;
  note: string;
  on: boolean;
  messages: ClientMessage[];
}

const save = (instance: EffectInstance): ClientMessage => ({
  type: "SetEffectInstance",
  instance,
});

/** Whether `from` reads `to`, directly or over others, or is it. */
function reaches(show: State, from: string, to: string, seen: string[] = []): boolean {
  if (from === to) return true;
  const found = instancesIn(show).find((i) => i.name === from);
  if (!found || seen.includes(from)) return false;
  return Object.values(found.inputs ?? {}).some(
    (c) => c?.from === "Output" && reaches(show, c.instance, to, [...seen, from]),
  );
}

export function connectMessages(
  show: State,
  i: Instance,
  input: string,
  value: EffectConnection,
): ClientMessage[] {
  const inputs = { ...i.inputs, [input]: value };
  const plain = (c: Control) =>
    value.from === "Control" &&
    c.name === value.control &&
    c.kind === "Button" &&
    c.behaviour !== "Flash" &&
    c.behaviour !== "Toggle";
  // A button that is neither Flash nor Toggle becomes a Toggle (FR-846).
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
  return [...layouts, save({ ...i, inputs })];
}

/** What an input can be connected to besides a fixed value (FR-961). */
export function sourceChoices(show: State, i: Instance, input: string): Choice[] {
  const found = connectable(definitionOf(show, i)).find((x) => x.name === input);
  if (!found) return [];
  const now = i.inputs?.[input];
  const choice = (label: string, note: string, value: EffectConnection): Choice => ({
    label,
    note,
    on: JSON.stringify(now) === JSON.stringify(value),
    messages: connectMessages(show, i, input, value),
  });
  return [
    ...faderNames(show).map((control) => choice(control, "fader", { from: "Control", control })),
    ...(found.kind.type === "Switch" ? buttonNames(show) : []).map((control) =>
      choice(control, "button", { from: "Control", control }),
    ),
    ...show.groups.flatMap((g) =>
      channelsOfGroup(show, g.name).map((c) =>
        choice(`${g.name} › ${c.label ?? c.name}`, "group channel", {
          from: "GroupChannel",
          group: g.name,
          channel: c.name,
        }),
      ),
    ),
    ...instancesIn(show)
      .filter((o) => !reaches(show, o.name, i.name))
      .flatMap((o) =>
        (definitionOf(show, o)?.outputs ?? [])
          .filter((out) => out.lane !== null)
          .map((out) =>
            choice(`${o.name}:${out.name}`, "effect", {
              from: "Output",
              instance: o.name,
              output: out.name,
            }),
          ),
      ),
  ];
}

// ---- the output matrix -----------------------------------------------------

export interface Scope {
  label: string;
  /** None for all targets. */
  target?: EffectTarget;
}

export interface Column {
  key: string;
  /** Empty for a folded group of a phased effect. */
  name: string;
  /** The number or range of numbers in the order; empty where none counts. */
  no: string;
  title: string;
  fixtures: number[];
  channel?: ChannelTarget;
  /** A single fixture that can be dragged to another place. */
  movable: boolean;
  /** The further targeted groups a fixture is in (FR-996). */
  also: string[];
  scopes: Scope[];
}

export interface Head {
  name: string;
  span: number;
  /** A targeted group, which folds. */
  group?: string;
  open: boolean;
}

export interface Cell {
  text: string;
  /** Set by hand (FR-984). */
  hand: boolean;
  /** No fixture of the cell has the channel. */
  missing: boolean;
  error: boolean;
}

export interface Matrix {
  columns: Column[];
  heads: Head[];
  lanes: { name: string; cells: Cell[] }[];
  notes: string[];
}

/** The fixtures that follow each other in the order for the same target. */
function runs(show: State, i: Instance): { group: string | null; fixtures: number[] }[] {
  const out: { group: string | null; fixtures: number[] }[] = [];
  for (const f of orderOf(show, i)) {
    const group = ownerOf(show, i, f);
    const last = out.at(-1);
    if (last && last.group === group) last.fixtures.push(f);
    else out.push({ group, fixtures: [f] });
  }
  return out;
}

const fixtureChannels = (fixture: FixtureState, channels: EffectChannel[]) =>
  channels.flatMap((c) =>
    c.to === "Attribute" ? attributesOf(fixture).filter((a) => a === c.attribute) : [],
  );

/** The channels a lane drives on a targeted fixture: set by hand, else by name. */
function chosenFor(show: State, i: Instance, lane: string, fixture: number) {
  const group = ownerOf(show, i, fixture);
  return (
    channelChoice(i, lane, { type: "Fixture", fixture }) ??
    (group === null ? undefined : channelChoice(i, lane, { type: "Group", group })) ??
    channelChoice(i, lane)
  );
}

/** What one cell says of one fixture. */
function textFor(show: State, i: Instance, lane: string, fixture: number): string {
  const found = fixtureById(show, fixture);
  const set = chosenFor(show, i, lane, fixture);
  if (set && !set.length) return "off";
  const has = found
    ? set
      ? fixtureChannels(found, set)
      : attributesOf(found).filter((a) => sameName(a, lane))
    : [];
  const [first] = has;
  if (first === undefined) return "?";
  return has.length > 1 ? `${first} +${has.length - 1}` : first;
}

function channelCell(show: State, i: Instance, lane: string, t: ChannelTarget): Cell {
  const set = channelChoice(i, lane, t) ?? channelChoice(i, lane);
  const drives = drivesGroupChannel(i, lane, t);
  const error = drives && varies(show, i, lane);
  const text = error ? "Error" : drives ? channelLabel(show, t) : set && !set.length ? "off" : "?";
  return { text, hand: set !== undefined, missing: text === "?", error };
}

function fixtureCell(show: State, i: Instance, lane: string, fixtures: number[]): Cell {
  const texts = [...new Set(fixtures.map((f) => textFor(show, i, lane, f)))];
  const text = texts.length > 1 ? "mixed" : (texts[0] ?? "off");
  const hand = fixtures.some((f) => chosenFor(show, i, lane, f) !== undefined);
  return { text, hand, missing: texts.includes("?"), error: false };
}

/** Whether the groups of an instance start folded (FR-985). */
export const startsFolded = (show: State, i: Instance) => orderOf(show, i).length > 6;

/**
 * The matrix of an instance (FR-984): a column per fixture in order, then per
 * group channel, and a row per output lane. `folds` says what the operator
 * folded or unfolded.
 */
export function matrix(show: State, i: Instance, folds: Record<string, boolean>): Matrix {
  const d = definitionOf(show, i);
  const phased = d !== undefined && isPhased(d);
  const targets = i.targets ?? [];
  const all: Scope[] = targets.length > 1 ? [{ label: "All" }] : [];
  const channels = targets.filter(isChannel);
  const columns: Column[] = [];
  const heads: Head[] = [];
  const counted = new Map<string, number>();
  const parts = runs(show, i);
  let n = 0;
  parts.forEach((part, at) => {
    const key = part.group ?? "";
    if (i.each_target) n = counted.get(key) ?? 0;
    const shut = part.group !== null && (folds[part.group] ?? startsFolded(show, i));
    if (part.group !== null && shut) {
      const range = `${n + 1}–${n + part.fixtures.length}`;
      n += part.fixtures.length;
      columns.push({
        key: `${at}:${part.group}`,
        name: phased ? "" : `${part.fixtures.length}×`,
        no: phased ? range : "",
        title: part.fixtures.map((f) => fixtureName(show, f)).join(", "),
        fixtures: part.fixtures,
        movable: false,
        also: [],
        scopes: [{ label: part.group, target: { type: "Group", group: part.group } }, ...all],
      });
    } else {
      for (const f of part.fixtures) {
        n += 1;
        const name = fixtureName(show, f);
        const also = targets.flatMap((t) =>
          t.type === "Group" && t.group !== part.group && groupMembers(show, t.group).includes(f)
            ? [t.group]
            : [],
        );
        const group: Scope[] =
          part.group === null
            ? []
            : [{ label: part.group, target: { type: "Group", group: part.group } }];
        columns.push({
          key: `f${f}`,
          name,
          no: phased ? String(n) : "",
          title:
            part.group === null
              ? `${name}: drag to move it in the order`
              : `${name}: keeps its place in ${part.group}`,
          fixtures: [f],
          movable: phased && part.group === null,
          also,
          scopes: [{ label: name, target: { type: "Fixture", fixture: f } }, ...group, ...all],
        });
      }
    }
    counted.set(key, n);
    heads.push({
      name:
        part.group === null
          ? part.fixtures.length === 1
            ? "Fixture"
            : "Fixtures"
          : `${shut ? "▸" : "▾"} ${part.group}`,
      span: shut ? 1 : part.fixtures.length,
      ...(part.group === null ? {} : { group: part.group }),
      open: !shut,
    });
  });
  for (const channel of channels) {
    const label = channelLabel(show, channel);
    columns.push({
      key: `c${channel.group}/${channel.channel}`,
      name: label,
      no: "",
      title: `${channel.group} › ${label}: one value for the group`,
      fixtures: [],
      channel,
      movable: false,
      also: [],
      scopes: [{ label: `${channel.group} › ${label}`, target: channel }, ...all],
    });
  }
  if (channels.length) {
    heads.push({
      name: channels.length > 1 ? "Group channels" : "Group ch.",
      span: channels.length,
      open: true,
    });
  }
  const lanes = instanceLanes(show, i).map((lane) => ({
    name: lane,
    cells: columns.map((c) =>
      c.channel ? channelCell(show, i, lane, c.channel) : fixtureCell(show, i, lane, c.fixtures),
    ),
  }));
  const notes = orderOf(show, i).flatMap((f) => {
    const owner = ownerOf(show, i, f);
    const also = targets.flatMap((t) =>
      t.type === "Group" && t.group !== owner && groupMembers(show, t.group).includes(f)
        ? [t.group]
        : [],
    );
    return owner !== null && also.length
      ? [`${fixtureName(show, f)} is also in ${also.join(", ")} and counts only in ${owner}.`]
      : [];
  });
  return { columns, heads, lanes, notes };
}

// ---- the channels of a lane ------------------------------------------------

/** The fixtures and group channels a choice for `target` covers. */
function covered(show: State, i: Instance, target: EffectTarget | undefined) {
  const channels = (i.targets ?? []).filter(isChannel);
  if (!target) return { fixtures: orderOf(show, i), channels };
  if (target.type === "Fixture") return { fixtures: [target.fixture], channels: [] };
  if (target.type === "Group") {
    const fixtures = orderOf(show, i).filter((f) => ownerOf(show, i, f) === target.group);
    return { fixtures, channels: [] };
  }
  return { fixtures: [], channels: [target] };
}

const label = (c: EffectChannel) => (c.to === "Attribute" ? c.attribute : c.channel);
const sameChannel = (a: EffectChannel, b: EffectChannel) => a.to === b.to && label(a) === label(b);

/**
 * The entries of "(lane) drives" for one fixture, group or all targets:
 * Same name, the channels and Nothing (FR-963).
 */
export function channelItems(
  show: State,
  i: Instance,
  lane: string,
  target: EffectTarget | undefined,
): Choice[] {
  const { fixtures, channels } = covered(show, i, target);
  const found = fixtures.flatMap((f) => fixtureById(show, f) ?? []);
  const attributes = [...new Set(found.flatMap((f) => f.channels))];
  const offered: EffectChannel[] = [
    ...attributes.map((attribute): EffectChannel => ({ to: "Attribute", attribute })),
    ...[...new Set(channels.map((c) => c.channel))].map((channel): EffectChannel => ({
      to: "Channel",
      channel,
    })),
  ];
  const byName = (list: EffectChannel[]) => list.filter((c) => sameName(label(c), lane));
  // What the lane drives now on each thing covered.
  const now: EffectChannel[][] = [
    ...found.map(
      (f) =>
        chosenFor(show, i, lane, f.id) ??
        byName(attributesOf(f).map((attribute): EffectChannel => ({ to: "Attribute", attribute }))),
    ),
    ...channels.map(
      (t) =>
        channelChoice(i, lane, t) ??
        channelChoice(i, lane) ??
        byName([{ to: "Channel", channel: t.channel }]),
    ),
  ];
  const [head = [], ...rest] = now;
  const common = head.filter((c) => rest.every((l) => l.some((x) => sameChannel(x, c))));
  const custom = !target
    ? i.channels?.[lane] !== undefined
    : [
        target,
        ...(target.type === "Group"
          ? fixtures.map((f): EffectTarget => ({ type: "Fixture", fixture: f }))
          : []),
      ].some((t) => channelChoice(i, lane, t) !== undefined);
  const set = (list?: EffectChannel[]): ClientMessage[] => [
    {
      type: "SetEffectChannels",
      name: i.name,
      output: lane,
      ...(target ? { target } : {}),
      ...(list ? { channels: list } : {}),
    },
  ];
  // Without a choice of its own a target falls back to the choice for all.
  const fallback = target !== undefined && channelChoice(i, lane) !== undefined;
  const has = byName(offered);
  const many = fixtures.length > 1;
  return [
    {
      label: "Same name",
      note: has.length ? lane : `no channel ${lane}`,
      on: !custom,
      messages: set(fallback ? has : undefined),
    },
    ...offered.map((c): Choice => {
      const on = common.some((x) => sameChannel(x, c));
      const next = on
        ? common.filter((x) => !sameChannel(x, c))
        : [...common.filter((x) => offered.some((o) => sameChannel(o, x))), c];
      return {
        label:
          c.to === "Attribute"
            ? c.attribute
            : channelLabel(show, channels.find((t) => t.channel === c.channel) as ChannelTarget),
        note:
          c.to === "Attribute" && many
            ? `${found.filter((f) => f.channels.includes(c.attribute)).length} of ${found.length}`
            : "",
        on,
        messages: set(next),
      };
    }),
    {
      label: "Nothing",
      note: "",
      on: now.length > 0 && now.every((l) => !l.length),
      messages: set([]),
    },
  ];
}

// ---- targets -----------------------------------------------------------------

export interface TreeNode {
  key: string;
  label: string;
  target: EffectTarget;
  depth: 0 | 1;
  /** The number of instances that use it. */
  count: number;
}

/** The groups with their fixtures and group channels, then the other fixtures. */
function targetTree(show: State): { label: string; target: EffectTarget; depth: 0 | 1 }[] {
  const grouped = new Set(show.groups.flatMap((g) => g.fixtures));
  return [
    ...show.groups.flatMap((g) => [
      {
        label: g.name,
        target: { type: "Group", group: g.name } as EffectTarget,
        depth: 0 as const,
      },
      ...g.fixtures.flatMap((id) =>
        fixtureById(show, id)
          ? [
              {
                label: fixtureName(show, id),
                target: { type: "Fixture", fixture: id } as EffectTarget,
                depth: 1 as const,
              },
            ]
          : [],
      ),
      ...channelsOfGroup(show, g.name).map((c) => ({
        label: c.label ?? c.name,
        target: { type: "GroupChannel", group: g.name, channel: c.name } as EffectTarget,
        depth: 1 as const,
      })),
    ]),
    ...show.fixtures
      .filter((f) => !grouped.has(f.id))
      .map((f) => ({
        label: f.name,
        target: { type: "Fixture", fixture: f.id } as EffectTarget,
        depth: 0 as const,
      })),
  ];
}

export function treeNodes(show: State): TreeNode[] {
  const instances = instancesIn(show);
  return targetTree(show).map((node) => ({
    ...node,
    key: JSON.stringify(node.target),
    count: instances.filter((i) => usesTarget(show, i, node.target)).length,
  }));
}

export interface TargetItem extends TreeNode {
  mark: "✓" | "–" | "";
  note: string;
  messages: ClientMessage[];
}

/** How many of the lanes drive a channel of the target. */
function matched(show: State, i: Instance, target: EffectTarget): string {
  const lanes = instanceLanes(show, i);
  const hit = lanes.filter((lane) => {
    if (target.type === "GroupChannel") return drivesGroupChannel(i, lane, target);
    const fixtures = target.type === "Group" ? groupMembers(show, target.group) : [target.fixture];
    return fixtures.some((f) => !["off", "?"].includes(textFor(show, i, lane, f)));
  });
  return `${hit.length}/${lanes.length}`;
}

export function targetMessage(i: Instance, target: EffectTarget, on: boolean): ClientMessage {
  return { type: "SetEffectTarget", name: i.name, target, on };
}

/** Adds a target, unless the instance has it already (FR-987). */
export function addTarget(show: State, i: Instance, target: EffectTarget): ClientMessage[] {
  const held =
    (i.targets ?? []).some((t) => sameTarget(t, target)) ||
    (target.type === "Fixture" && ownerOf(show, i, target.fixture) !== null);
  return held ? [] : [targetMessage(i, target, true)];
}

/** The ticks of "Apply to" (FR-960). */
export function targetItems(show: State, i: Instance): TargetItem[] {
  return treeNodes(show).map((node) => {
    const t = node.target;
    const ticked =
      (i.targets ?? []).some((x) => sameTarget(x, t)) ||
      (t.type === "Fixture" && ownerOf(show, i, t.fixture) !== null);
    const members = t.type === "Group" ? groupMembers(show, t.group) : [];
    const some = ticked ? 0 : members.filter((f) => orderOf(show, i).includes(f)).length;
    return {
      ...node,
      mark: ticked ? "✓" : some ? "–" : "",
      note: some ? `${some} of ${members.length}` : matched(show, i, t),
      messages: [targetMessage(i, t, !ticked)],
    };
  });
}

// ---- the order ---------------------------------------------------------------

export interface OrderRow {
  key: string;
  label: string;
  /** The number of a fixture; empty for the header of a group. */
  no: string;
  group: boolean;
  indent: boolean;
  fixture?: number;
  up?: ClientMessage;
  down?: ClientMessage;
}

/** The rows of the Order panel: group blocks and single fixtures (FR-965). */
export function orderRows(show: State, i: Instance): OrderRow[] {
  const order = orderOf(show, i);
  const owner = order.map((f) => ownerOf(show, i, f));
  const rows: OrderRow[] = [];
  const counted = new Map<string, number>();
  let n = 0;
  let spanEnd = -1;
  let block: string | null = null;
  const neighbour = (k: number): EffectTarget => {
    const group = owner[k];
    return group == null
      ? { type: "Fixture", fixture: order[k] as number }
      : { type: "Group", group };
  };
  const single = (f: number, to: number): ClientMessage | undefined =>
    to < 0 || to >= order.length
      ? undefined
      : { type: "MoveEffectFixture", name: i.name, fixture: f, to };
  order.forEach((f, k) => {
    const group = owner[k] ?? null;
    if (k > spanEnd) block = null;
    if (group !== null && owner.indexOf(group) === k) {
      block = group;
      spanEnd = owner.lastIndexOf(group);
      const move = (at: number, after: boolean): ClientMessage | undefined =>
        at < 0 || at >= order.length
          ? undefined
          : {
              type: "MoveEffectGroup",
              name: i.name,
              group,
              other: neighbour(at),
              after,
            };
      const up = move(k - 1, false);
      const down = move(spanEnd + 1, true);
      rows.push({
        key: `g${group}`,
        label: group,
        no: "",
        group: true,
        indent: false,
        ...(up ? { up } : {}),
        ...(down ? { down } : {}),
      });
    }
    const key = group ?? "";
    if (i.each_target) n = counted.get(key) ?? 0;
    n += 1;
    counted.set(key, n);
    const up = group === null ? single(f, k - 1) : undefined;
    const down = group === null ? single(f, k + 1) : undefined;
    rows.push({
      key: `f${f}`,
      label: fixtureName(show, f),
      no: String(n),
      group: false,
      indent: block !== null,
      fixture: f,
      ...(up ? { up } : {}),
      ...(down ? { down } : {}),
    });
  });
  return rows;
}

// ---- the menu of an instance ----------------------------------------------------

/** The instance again, stopped, with " copy" added to its name (FR-988). */
export function duplicateInstance(show: State, name: string): ClientMessage | undefined {
  const found = instancesIn(show).find((i) => i.name === name);
  if (!found) return undefined;
  const taken = instancesIn(show).map((i) => i.name);
  return save({ ...found, name: freeName(taken, `${name} copy`) });
}

const operates = (c: Control, name: string) =>
  [...(c.link ? [c.link] : []), ...(c.targets ?? [])].some(
    (l) => l.type === "Effect" && l.name === name,
  );

/** The page with a button that starts and stops the instance. */
export function controlsPage(show: State, name: string): string | undefined {
  return show.layouts
    .flatMap((l) => l.pages)
    .find((p) => p.controls.some((c) => c.kind === "Button" && operates(c, name)))?.name;
}

/** Switch buttons beside the start button, in the first row of a page. */
const FIRST_SWITCHES = 6;

/**
 * What "Make controls" sends (FR-989): a new page of the first layout with a
 * start and stop button, a fader per input and a button per Switch input, each
 * where its input is now, and the inputs connected to them. A Switch input
 * with a button keeps it.
 */
export function makeControls(show: State, name: string, live: LiveLevels = {}): ClientMessage[] {
  const instance = instancesIn(show).find((i) => i.name === name);
  if (!instance || !definitionOf(show, instance)) return [];
  const layout: Layout = show.layouts[0] ?? { name: "Live", columns: 8, rows: 6, pages: [] };
  // Positions are kept by control name, over all layouts.
  const taken = show.layouts.flatMap((l) => l.pages.flatMap((p) => p.controls.map((c) => c.name)));
  const unique = (base: string) => {
    const free = freeName(taken, base);
    taken.push(free);
    return free;
  };
  const start: Control = {
    name: unique(`${name} start`),
    label: name,
    kind: "Button",
    behaviour: "Toggle",
    targets: [{ type: "Effect", name }],
    x: 1,
    y: 1,
    w: 2,
    h: 1,
  };
  const rows = inputRows(show, instance, live);
  const inputs: NonNullable<EffectInstance["inputs"]> = { ...instance.inputs };
  const levels: ClientMessage[] = [];
  const connect = (input: string, level: number) => {
    const control = unique(`${name} ${input}`);
    levels.push({ type: "SetControlLevel", control, level });
    inputs[input] = { from: "Control", control };
    return control;
  };
  const buttons = buttonNames(show);
  const switches = rows
    .filter((r) => r.input.kind.type === "Switch")
    .filter((r) => {
      const c = instance.inputs?.[r.name];
      return !(c?.from === "Control" && buttons.includes(c.control));
    })
    .map((r): Omit<Control, "x" | "y"> => ({
      name: connect(r.name, r.share >= 0.5 ? 100 : 0),
      label: r.name,
      kind: "Button",
      behaviour: "Toggle",
      targets: [],
      w: 1,
      h: 1,
    }));
  const faders = rows
    .filter((r) => r.input.kind.type !== "Switch")
    .map((r): Omit<Control, "x" | "y"> => ({
      name: connect(r.name, Math.round(r.share * 1000) / 10),
      label: r.name,
      kind: "Fader",
      w: 1,
      h: 5,
    }));
  const count = Math.max(
    1,
    Math.ceil(faders.length / 8),
    1 + Math.ceil(Math.max(0, switches.length - FIRST_SWITCHES) / 8),
  );
  const pageNames = layout.pages.map((p) => p.name);
  const pages = Array.from({ length: count }, (_, k) => {
    const title = freeName(pageNames, name);
    pageNames.push(title);
    const first = k === 0 ? 0 : FIRST_SWITCHES + (k - 1) * 8;
    const top = switches
      .slice(first, k === 0 ? FIRST_SWITCHES : first + 8)
      .map((c, x): Control => ({ ...c, x: (k === 0 ? 3 : 1) + x, y: 1 }));
    const below = faders.slice(k * 8, k * 8 + 8).map((c, x): Control => ({ ...c, x: x + 1, y: 2 }));
    return { name: title, controls: [...(k === 0 ? [start] : []), ...top, ...below] };
  });
  return [
    { type: "SetLayout", layout: { ...layout, pages: [...layout.pages, ...pages] } },
    ...levels,
    save({ ...instance, inputs }),
  ];
}

// ---- built-in inputs from the lane menu of a setting ----------------------------

/** The built-ins a lane menu offers because the Input block lacks them (FR-980). */
export function laneMenuBuiltins(d: EffectDefinition): BuiltInChoice[] {
  return (["Fixture"] as BuiltInChoice[]).filter(
    (which) => !d.inputs.some((i) => i.builtin === which),
  );
}

/** Adds the built-in input and lets the setting read it. */
export function withBuiltinSource(
  d: EffectDefinition,
  place: number,
  setting: string,
  which: BuiltInChoice,
): EffectDefinition {
  const added = addBuiltin(d, which);
  if ("error" in added) return d;
  const lane = added.value.inputs.find((i) => i.builtin === which)?.name;
  return lane === undefined ? d : setSource(added.value, place, setting, lane);
}

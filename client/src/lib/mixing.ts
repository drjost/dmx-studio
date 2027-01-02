// Mute, solo, group channels, values set by hand and the
// Signal flow report (US-113 to US-122; ADR-0060). The engine mixes; this
// module only builds messages and words.
import { inputControlNames } from "./controlname";
import { fixtureAttributes, hasAttribute, VIRTUAL } from "./fixtureattributes";
import { percentText } from "./format";
import type { EffectInstance } from "../protocol/EffectInstance";
import type { EffectTarget } from "../protocol/EffectTarget";
import type { FixtureState } from "../protocol/FixtureState";
import type { Attribute } from "../protocol/Attribute";
import type { ClientMessage } from "../protocol/ClientMessage";
import type { FlowChannel } from "../protocol/FlowChannel";
import type { FlowMaster } from "../protocol/FlowMaster";
import type { FlowQuery } from "../protocol/FlowQuery";
import type { FlowSource } from "../protocol/FlowSource";
import type { MasterInput } from "../protocol/MasterInput";
import type { GroupChannelState } from "../protocol/GroupChannelState";
import type { MixRule } from "../protocol/MixRule";
import type { MuteTarget } from "../protocol/MuteTarget";
import type { OfferedAttribute } from "../protocol/OfferedAttribute";
import type { Processing } from "../protocol/Processing";
import type { State } from "../protocol/State";

/** Why a fixture or group gives no light, or `null` if it does. */
export type Darkness = "muted" | "not soloed" | null;

function same(a: MuteTarget, b: MuteTarget): boolean {
  return a.kind === "Group" && b.kind === "Group"
    ? a.name === b.name
    : a.kind === "Fixture" && b.kind === "Fixture" && a.id === b.id;
}

/** Whether `target` is muted. */
// @req FR-366
export function isMuted(show: State, target: MuteTarget): boolean {
  return (show.mute_solo?.muted ?? []).some((t) => same(t, target));
}

/** Whether `target` is soloed. */
// @req FR-1609
export function isSoloed(show: State, target: MuteTarget): boolean {
  return (show.mute_solo?.soloed ?? []).some((t) => same(t, target));
}

// @req FR-366
export function muteMessage(target: MuteTarget, on: boolean): ClientMessage {
  return { type: "SetMute", target, on };
}

// @req FR-1609
export function soloMessage(target: MuteTarget, on: boolean): ClientMessage {
  return { type: "SetSolo", target, on };
}

function groupsOf(show: State, fixture: number): string[] {
  return show.groups.filter((g) => g.fixtures.includes(fixture)).map((g) => g.name);
}

/** Whether a solo is in force: a soloed group without fixtures is none. */
// @req FR-1609
function soloing(show: State): boolean {
  return (show.mute_solo?.soloed ?? []).some(
    (t) => t.kind === "Fixture" || show.groups.some((g) => g.name === t.name && g.fixtures.length),
  );
}

/** Why the fixture `id` gives no light: mute wins over solo (FR-368). */
// @req FR-370, FR-368
export function fixtureDarkness(show: State, id: number): Darkness {
  const targets: MuteTarget[] = [
    { kind: "Fixture", id },
    ...groupsOf(show, id).map((name): MuteTarget => ({ kind: "Group", name })),
  ];
  if (targets.some((t) => isMuted(show, t))) return "muted";
  if (soloing(show) && !targets.some((t) => isSoloed(show, t))) return "not soloed";
  return null;
}

/** Why the group `name` gives no light as a whole, or `null`. */
// @req FR-370
export function groupDarkness(show: State, name: string): Darkness {
  const group: MuteTarget = { kind: "Group", name };
  if (isMuted(show, group)) return "muted";
  if (soloing(show) && !isSoloed(show, group)) {
    const members = show.groups.find((g) => g.name === name)?.fixtures ?? [];
    const lit = members.some((id) => isSoloed(show, { kind: "Fixture", id }));
    if (!lit) return "not soloed";
  }
  return null;
}

/**
 * The message the property panel sends: a value of a single fixture is set
 * by hand (FR-535); for several fixtures it is a plain change.
 */
// @req FR-535, FR-004
export function propertyMessage(
  selection: number[],
  attribute: Attribute,
  level: number,
): ClientMessage {
  if (selection.length === 1) return { type: "SetByHand", fixtures: selection, attribute, level };
  return { type: "Set", fixtures: selection, attribute, level };
}

/** The message of a group channel fader in the channel view; `null` releases it. */
// @req FR-1584, FR-1593
export function groupChannelFaderMessage(
  group: string,
  channel: string,
  level: number | null,
): ClientMessage {
  if (level === null) return { type: "ReleaseGroupChannel", group, channel };
  return { type: "SetGroupChannelByHand", group, channel, level };
}

/** The kind of a group channel as the group panel shows it. */
// @req FR-356
export function channelKindLabel(channel: GroupChannelState): string {
  if (channel.changed) return "changed";
  return { Automatic: "automatic", Added: "added", Own: "own" }[channel.kind];
}

/** How many fixtures a group channel drives, out of the group. */
// @req FR-356
export function routedLabel(channel: GroupChannelState): string {
  const routed = channel.routes.filter((r) => r.attribute !== null).length;
  return `${routed} of ${channel.routes.length}`;
}

/** An attribute of only some fixtures, as offered to add, by the name it gets (FR-714). */
// @req FR-352, FR-714
export function offeredLabel(offered: OfferedAttribute): string {
  return `${offered.label ?? offered.attribute} · ${offered.fixtures} of ${offered.of}`;
}

/**
 * The name a group channel is shown by: for a raw channel the name from the
 * fixture definition; links keep using `name` (FR-714). Also by group and
 * name, falling back to the name for a channel the show does not know.
 */
// @req FR-714
export function groupChannelLabel(channel: GroupChannelState): string;
export function groupChannelLabel(show: State, group: string, name: string): string;
export function groupChannelLabel(
  from: GroupChannelState | State,
  group?: string,
  name?: string,
): string {
  if ("kind" in from) return from.label ?? from.name;
  const channel = from.group_channels
    ?.find((g) => g.group === group)
    ?.channels.find((c) => c.name === name);
  return channel ? (channel.label ?? channel.name) : (name ?? "");
}

const curveNames: Record<Processing["curve"], string> = {
  Linear: "linear",
  SCurve: "S-curve",
  Square: "square",
  Root: "root",
};

/** Limit, curve and smooth as one processing step; empty if nothing is set. */
// @req FR-543, FR-1585
export function processingLabel(processing: Processing): string {
  const parts: string[] = [];
  if (processing.limit < 100) parts.push(`Limit ${processing.limit}%`);
  if (processing.curve !== "Linear" && processing.strength > 0) {
    parts.push(`Curve ${curveNames[processing.curve]} ${processing.strength}%`);
  }
  if (processing.smooth_ms > 0) parts.push(`Smooth ${processing.smooth_ms / 1000} s`);
  return parts.join(" · ");
}

/** The words for the rule that decides a channel. */
// @req FR-375
export function ruleLabel(rule: MixRule): string {
  return {
    ByHand: "set by hand",
    Highest: "highest value",
    Latest: "latest change",
    // @req FR-1035, FR-1036
    Top: "top of list",
    Lowest: "lowest value",
    Add: "added up",
    Average: "average",
    OneSource: "one source",
    Nothing: "nothing sends",
  }[rule];
}

/** A source with its group channel and level. */
// @req FR-374
export function sourceLabel(source: FlowSource): string {
  const name =
    source.kind === "GroupFader"
      ? `${source.group} › ${source.channel}`
      : source.kind === "ByHand"
        ? "Set by hand"
        : source.kind === "Scene"
          ? `${source.kind} ${source.name}`
          : source.name;
  const via = source.group && source.channel ? ` via ${source.group} › ${source.channel}` : "";
  return `${name}${via} · ${percentText(source.level)}`;
}

/** The name of an input that is connected as a master; for a list pass one `inputControlNames`. */
// @req FR-1596, FR-1601, FR-396
export function masterInputName(
  show: State | undefined,
  input: MasterInput,
  named = show ? inputControlNames(show) : (name: string) => name,
): string {
  switch (input.from) {
    case "Control":
      return named(input.control);
    case "GroupChannel":
      return `${input.group} › ${show ? groupChannelLabel(show, input.group, input.channel) || input.channel : input.channel}`;
    case "Output":
      return `${input.instance} · ${input.output}`;
  }
}

/** The words for a master that changes a channel. */
// @req FR-1585, FR-1601
export function masterLabel(master: FlowMaster, show?: State): string {
  switch (master.kind) {
    case "Input": {
      const off = { Muted: "muted", Released: "released", NotRunning: "not running" };
      const why = master.off ? `, ${off[master.off]}` : "";
      return `${masterInputName(show, master.input)} ${percentText(master.percent)}${why}`;
    }
    case "Muted":
      return "muted";
    case "NotSoloed":
      return "not soloed";
    case "Solo":
      return "solo";
    case "GrandMaster":
      return `grand master ${percentText(master.percent)}`;
    // @req FR-1608
    case "Intensity":
      return `Intensity ${percentText(master.percent)}`;
    case "Blackout":
      return "blackout";
    case "Flash":
      return "flash";
    case "Locate":
      return "locate";
    case "Frozen":
      return "frozen";
  }
}

/** Whether the channel is a virtual Intensity, which has no address. */
// @req FR-1608
export const isVirtual = (channel: FlowChannel) => channel.addresses.length === 0;

/** Universe and DMX addresses of a channel, both for a 16-bit channel. */
// @req FR-377, FR-1608
export function addressLabel(channel: FlowChannel): string {
  if (isVirtual(channel)) return VIRTUAL;
  return `U${channel.universe} · ${channel.addresses.join("+")}`;
}

/** The effect instances that the control feeds an input of. */
// @req FR-846, FR-1026
export function fedInstances(show: State, control: string): EffectInstance[] {
  return (show.effects?.instances ?? []).filter((i) =>
    Object.values(i.inputs ?? {}).some((c) => c?.from === "Control" && c.control === control),
  );
}

/** Asks the server for Signal flow reports of `query`, or stops them with `null`. */
// @req FR-374, FR-1045
export function watchMessage(query: FlowQuery | null): ClientMessage {
  return { type: "WatchFlow", query };
}

/** The route of the group channel `channel` of `group` to `fixture`, if any. */
export function routed(
  show: State,
  group: string,
  channel: string,
  fixture: number,
): Attribute | null {
  const state = show.group_channels
    ?.find((g) => g.group === group)
    ?.channels.find((c) => c.name === channel);
  return state?.routes.find((r) => r.fixture === fixture)?.attribute ?? null;
}

export const groupMembers = (show: State, group: string) =>
  show.groups.find((g) => g.name === group)?.fixtures ?? [];

/** The targeted group of `instance` that holds `fixture`, the first of them. */
// @req FR-996
function targetedGroup(show: State, instance: EffectInstance, fixture: number): string | null {
  for (const t of instance.targets ?? []) {
    if (t.type === "Group" && groupMembers(show, t.group).includes(fixture)) return t.group;
  }
  return null;
}

const sameTarget = (a: EffectTarget | undefined, b: EffectTarget | undefined) =>
  JSON.stringify(a ?? null) === JSON.stringify(b ?? null);

/** The channels set by hand for exactly `target`, or for all targets without one. */
export const channelChoice = (instance: EffectInstance, lane: string, target?: EffectTarget) =>
  instance.channels?.[lane]?.find((c) => sameTarget(c.for, target))?.channels;

/** The lanes of an instance: those it has choices for and those of its definition. */
export function instanceLanes(show: State, instance: EffectInstance): string[] {
  const published = show.effects?.definitions
    ?.find((d) => d.name === instance.definition)
    ?.outputs?.filter((o) => o.lane !== null)
    .map((o) => o.name);
  return [...new Set([...(published ?? []), ...Object.keys(instance.channels ?? {})])];
}

const sameName = (a: string, b: string) => a.toLowerCase() === b.toLowerCase();

/**
 * The attributes a lane drives on a targeted fixture: those set for the
 * fixture, else for its group, else for all, else the one of its name.
 */
// @req FR-962, FR-963
function laneAttributes(
  show: State,
  instance: EffectInstance,
  lane: string,
  fixture: FixtureState,
): Attribute[] {
  const group = targetedGroup(show, instance, fixture.id);
  const targeted =
    group !== null ||
    (instance.targets ?? []).some((t) => t.type === "Fixture" && t.fixture === fixture.id);
  if (!targeted) return [];
  const set =
    channelChoice(instance, lane, { type: "Fixture", fixture: fixture.id }) ??
    (group === null ? undefined : channelChoice(instance, lane, { type: "Group", group })) ??
    channelChoice(instance, lane);
  if (!set) return fixtureAttributes(fixture).filter((a) => sameName(a, lane));
  return set.flatMap((c) => (c.to === "Attribute" ? [c.attribute] : []));
}

/** The channel of `fixture` that an attribute driven on it reaches, as the engine routes it. */
// @req FR-815
function reached(show: State, attribute: Attribute, fixture: FixtureState): Attribute | null {
  // It goes through the group channel of that attribute, if the group has one.
  const home = show.groups.find((g) => g.fixtures.includes(fixture.id))?.name;
  const channel = show.group_channels
    ?.find((g) => g.group === home)
    ?.channels.find((c) => c.attribute === attribute);
  if (channel) return channel.routes.find((r) => r.fixture === fixture.id)?.attribute ?? null;
  return hasAttribute(fixture, attribute) ? attribute : null;
}

/** Whether a lane drives the group channel target with the channel `channel`. */
// @req FR-960, FR-963
export function drivesGroupChannel(
  instance: EffectInstance,
  lane: string,
  target: EffectTarget & { type: "GroupChannel" },
): boolean {
  const set = channelChoice(instance, lane, target) ?? channelChoice(instance, lane);
  if (!set) return sameName(lane, target.channel);
  return set.some((c) =>
    c.to === "Channel" ? c.channel === target.channel : sameName(c.attribute, target.channel),
  );
}

/** The channels of `fixture` that the outputs of `instance` drive. */
// @req FR-815, FR-995, FR-1026
export function instanceChannels(
  show: State,
  instance: EffectInstance,
  fixture: FixtureState,
  lanes: string[] = instanceLanes(show, instance),
): Attribute[] {
  const found = lanes.flatMap((lane) => [
    ...laneAttributes(show, instance, lane, fixture).map((a) => reached(show, a, fixture)),
    ...(instance.targets ?? []).map((t) =>
      t.type === "GroupChannel" && drivesGroupChannel(instance, lane, t)
        ? routed(show, t.group, t.channel, fixture.id)
        : null,
    ),
  ]);
  return [...new Set(found.filter((a) => a !== null))];
}

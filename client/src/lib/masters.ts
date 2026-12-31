// Masters of output channels (US-894, US-895; ADR-0185): which channels take
// one, what can be connected as one and why not, and the commands. The server
// holds the connections and multiplies; this module only words and arranges.
import type { Attribute } from "../protocol/Attribute";
import type { ClientMessage } from "../protocol/ClientMessage";
import type { EffectInstance } from "../protocol/EffectInstance";
import type { FixtureState } from "../protocol/FixtureState";
import type { FlowChannel } from "../protocol/FlowChannel";
import type { LinkRow } from "../protocol/LinkRow";
import type { Master } from "../protocol/Master";
import type { MasterInput } from "../protocol/MasterInput";
import type { MasterTarget } from "../protocol/MasterTarget";
import type { OutputLevel } from "../protocol/OutputLevel";
import type { State } from "../protocol/State";
import { channelName } from "./channelnames";
import { inputControlNames } from "./controlname";
import { levelOf } from "./controls";
import { groupChannelLabel, groupMembers, instanceChannels, masterInputName } from "./mixing";

/** The channels that give light: only these take masters. */
// @req FR-1598
const MASTER_CHANNELS: Attribute[] = [
  "Intensity",
  "Red",
  "Green",
  "Blue",
  "White",
  "Amber",
  "Lime",
  "UV",
];

// @req FR-1598
export const takesMasters = (attribute: Attribute): boolean => MASTER_CHANNELS.includes(attribute);

// @req FR-1596, FR-1599
export const addMasterMessages = (
  input: MasterInput,
  target: MasterTarget,
  attribute: Attribute,
): ClientMessage[] => [{ type: "AddMaster", master: { input, target, attribute } }];

// @req FR-1600
export const removeMasterMessage = (master: Master): ClientMessage => ({
  type: "RemoveMaster",
  master,
});

/** The groups of a fixture that a master can be connected for. */
// @req FR-1599
export const masterGroups = (show: State, fixture: number) =>
  show.groups.filter((g) => g.fixtures.includes(fixture));

/** The target chosen first: the group of the fixture, else the fixture itself. */
// @req FR-1599
export function firstTarget(show: State, fixture: number): MasterTarget {
  const group = masterGroups(show, fixture)[0];
  return group ? { type: "Group", group: group.name } : { type: "Fixture", fixture };
}

/** The connections of a Live control or effect instance as rows in words. */
// @req FR-1601
export function masterRows(
  show: State,
  of: { control: string } | { instance: string },
): { master: Master; text: string }[] {
  return (show.masters ?? []).flatMap((master) => {
    const { input, target, attribute } = master;
    const found =
      "control" in of
        ? input.from === "Control" && input.control === of.control
        : input.from === "Output" && input.instance === of.instance;
    if (!found) return [];
    const where =
      target.type === "Group"
        ? `${target.group} · ${attribute}`
        : `${show.fixtures.find((f) => f.id === target.fixture)?.name ?? `#${target.fixture}`} · ${channelName(show, target.fixture, attribute)}`;
    const output = input.from === "Output" ? `${input.output}: ` : "";
    return [{ master, text: `${output}× master · ${where}` }];
  });
}

/** Distinct targets for which a Live control is a connected master. */
// @req FR-1596, FR-1602
export function controlMasterTargets(show: State, control: string): MasterTarget[] {
  const found = new Map<string, MasterTarget>();
  for (const { input, target } of show.masters ?? []) {
    if (input.from !== "Control" || input.control !== control) continue;
    const key = target.type === "Group" ? `Group:${target.group}` : `Fixture:${target.fixture}`;
    found.set(key, target);
  }
  return [...found.values()];
}

/** On each fixture the channels that a control is a master of, in words. */
// @req FR-1601
export function masterFixtures(show: State, control: string): Map<number, string[]> {
  const found = new Map<number, string[]>();
  for (const { input, target, attribute } of show.masters ?? []) {
    if (input.from !== "Control" || input.control !== control) continue;
    for (const { id } of lightOf(show, target, attribute)) {
      const lines = found.get(id) ?? [];
      const line = `× master · ${channelName(show, id, attribute)}`;
      // Connected for the group and for the fixture, it counts once.
      if (!lines.includes(line)) found.set(id, [...lines, line]);
    }
  }
  return found;
}

/** For whom the × of a master ends the connection. */
// @req FR-1600
export function removeTitle(show: State, target: MasterTarget): string {
  if (target.type === "Fixture") return "Remove from this channel";
  return `Remove for all ${groupMembers(show, target.group).length} of ${target.group}`;
}

/** The fixtures of the target that have the channel: only these are dimmed. */
function lightOf(show: State, target: MasterTarget, attribute: Attribute): FixtureState[] {
  const members = new Set(
    target.type === "Group" ? groupMembers(show, target.group) : [target.fixture],
  );
  return show.fixtures.filter((f) => members.has(f.id) && f.channels.includes(attribute));
}

/** One input the chooser offers. */
export interface MasterChoice {
  label: string;
  /** What kind of input it is. */
  detail: string;
  kind: "control" | "groupChannel" | "effect";
  input: MasterInput;
  /** Its present value in percent; 100 where it has none. */
  level: number;
  /** Why it has no value. */
  off?: "muted" | "released" | "not running";
  /** Set while the value of a running effect output has not arrived. */
  unknown?: boolean;
  /** Why it cannot be chosen. */
  disabled?: string;
}

export interface ChoiceContext {
  /** What the connection is for; the group of the fixture if not given. */
  target?: MasterTarget;
  /** The reported channels of the fixtures, by fixture. */
  channels?: { fixture: number; channel: FlowChannel }[];
  /** The reported values of effect outputs. */
  outputs?: OutputLevel[];
}

interface GroupFader {
  name: string;
  routes: { fixture: number; attribute: Attribute | null }[];
}

/** The group channels of a group; the automatic ones where the show lists none. */
function groupFaders(show: State, group: string): GroupFader[] {
  const listed = show.group_channels?.find((g) => g.group === group);
  if (listed) return listed.channels;
  const ids = new Set(groupMembers(show, group));
  const members = show.fixtures.filter((f) => ids.has(f.id));
  return [...new Set(members.flatMap((f) => f.channels))].map((attribute) => ({
    name: attribute,
    routes: members.map((f) => ({
      fixture: f.id,
      attribute: f.channels.includes(attribute) ? attribute : null,
    })),
  }));
}

/** Every control on a page of the show. */
const allControls = (show: State) =>
  show.layouts.flatMap((l) => l.pages).flatMap((p) => p.controls);

/** One text per input, to look it up by. */
const inputKey = (input: MasterInput): string =>
  JSON.stringify(
    input.from === "Control"
      ? [input.from, input.control]
      : input.from === "GroupChannel"
        ? [input.from, input.group, input.channel]
        : [input.from, input.instance, input.output],
  );

/**
 * Finds the inputs that are sources of the channel on a fixture of the target,
 * by the rules of the server. What all inputs share is worked out once here.
 */
// @req FR-1596
function sourceFinder(
  show: State,
  target: MasterTarget,
  attribute: Attribute,
  channels: NonNullable<ChoiceContext["channels"]>,
): (input: MasterInput) => boolean {
  const fixtures = lightOf(show, target, attribute);
  const ids = new Set(fixtures.map((f) => f.id));
  // Both addresses of a 16-bit channel.
  const addresses = new Set(
    fixtures.flatMap((f) =>
      f.channels.flatMap((a, i) => (a === attribute ? [`${f.universe}.${f.address + i}`] : [])),
    ),
  );

  const groups = new Map<string, boolean>();
  function hasGroup(name: string): boolean {
    const known = groups.get(name);
    if (known !== undefined) return known;
    const found = groupMembers(show, name).some((id) => ids.has(id));
    groups.set(name, found);
    return found;
  }

  const routes = new Map<string, Set<string>>();
  /** Whether the group channel drives the channel on one of the fixtures. */
  function passes(group: string, channel: string): boolean {
    let driving = routes.get(group);
    if (!driving) {
      const on = groupFaders(show, group).filter((c) =>
        c.routes.some((r) => r.attribute === attribute && ids.has(r.fixture)),
      );
      driving = new Set(on.map((c) => c.name));
      routes.set(group, driving);
    }
    return driving.has(channel);
  }

  /** Whether a link row drives the channel on one of the fixtures. */
  function drives({ target: to, drive }: LinkRow): boolean {
    if (drive.to === "Attribute" || drive.to === "Output") {
      if (drive.attribute !== attribute) return false;
      return to.type === "Fixture" ? ids.has(to.fixture) : to.type === "Group" && hasGroup(to.name);
    }
    if (drive.to !== "Value" && drive.to !== "ChannelValue") return false;
    return to.type === "Channel"
      ? addresses.has(`${to.universe}.${to.channel}`)
      : to.type === "GroupChannel" && passes(to.group, to.channel);
  }

  // What the rows drive, and what has sent as the report has it.
  const controls = new Set(
    allControls(show)
      .filter((c) => c.rows?.some(drives))
      .map((c) => c.name),
  );
  for (const { fixture, channel } of channels) {
    if (channel.attribute !== attribute || !ids.has(fixture)) continue;
    for (const s of channel.sources) if (s.kind === "Control") controls.add(s.name);
  }

  // The attributes that end on the channel: itself and those routed to it.
  const leading = new Set<string>([attribute.toLowerCase()]);
  for (const c of (show.group_channels ?? []).flatMap((g) => g.channels)) {
    if (c.attribute && c.routes.some((r) => r.attribute === attribute && ids.has(r.fixture))) {
      leading.add(c.attribute.toLowerCase());
    }
  }

  /** Whether the output can drive the channel at all; it spares a look at each fixture. */
  const mayDrive = (instance: EffectInstance, output: string): boolean =>
    leading.has(output.toLowerCase()) ||
    (instance.targets ?? []).some((t) => t.type === "GroupChannel") ||
    (instance.channels?.[output] ?? [])
      .flatMap((c) => c.channels)
      .some((c) => c.to === "Attribute" && leading.has(c.attribute.toLowerCase()));

  function outputDrives(name: string, output: string): boolean {
    const instance = show.effects?.instances?.find((i) => i.name === name);
    const definition = show.effects?.definitions?.find((d) => d.name === instance?.definition);
    if (!instance || !definition) return false;
    // An effect that acts on the mixed value is no source.
    if (definition.inputs.some((i) => i.builtin === "Before")) return false;
    // The channels go by the name of the output, not by its lane.
    if (!definition.outputs.some((o) => o.name === output && o.lane !== null)) return false;
    if (!mayDrive(instance, output)) return false;
    return fixtures.some((f) => instanceChannels(show, instance, f, [output]).includes(attribute));
  }

  return (input) => {
    if (input.from === "Control") return controls.has(input.control);
    if (input.from === "GroupChannel") return passes(input.group, input.channel);
    return outputDrives(input.instance, input.output);
  };
}

/** The inputs that are masters of the channel for this target already. */
function connectedTo(show: State, target: MasterTarget, attribute: Attribute): Set<string> {
  const covers = (of: MasterTarget) => {
    if (target.type === "Group") return of.type === "Group" && of.group === target.group;
    return of.type === "Group"
      ? groupMembers(show, of.group).includes(target.fixture)
      : of.fixture === target.fixture;
  };
  return new Set(
    (show.masters ?? [])
      .filter((m) => m.attribute === attribute && covers(m.target))
      .map((m) => inputKey(m.input)),
  );
}

/** The faders and knobs of the Live pages, once each. */
// @req FR-1602
function controlChoices(show: State): Omit<MasterChoice, "disabled">[] {
  const seen = new Set<string>();
  const named = inputControlNames(show);
  return show.layouts
    .flatMap((l) => l.pages)
    .flatMap((page) => page.controls.map((control) => ({ page, control })))
    .filter(({ control }) => control.kind === "Fader" || control.kind === "Knob")
    .filter(({ control }) => !seen.has(control.name) && seen.add(control.name))
    .map(({ page, control }) => {
      const position = levelOf(control, show, []) ?? 0;
      return {
        label: named(control.name),
        detail: `Live ${control.kind.toLowerCase()} · ${page.name}`,
        kind: "control",
        input: { from: "Control", control: control.name },
        level: control.muted ? 100 : Math.round(position),
        ...(control.muted ? { off: "muted" } : {}),
      };
    });
}

function faderChoices(show: State): Omit<MasterChoice, "disabled">[] {
  return show.groups.flatMap((group) =>
    groupFaders(show, group.name).map((channel) => {
      const level = show.group_hand?.find(
        (h) => h.group === group.name && h.channel === channel.name,
      )?.level;
      return {
        label: `${group.name} › ${groupChannelLabel(show, group.name, channel.name) || channel.name}`,
        detail: "group fader",
        kind: "groupChannel",
        input: { from: "GroupChannel", group: group.name, channel: channel.name },
        level: Math.round(level ?? 100),
        ...(level === undefined ? { off: "released" } : {}),
      };
    }),
  );
}

function outputChoices(show: State, levels: OutputLevel[]): Omit<MasterChoice, "disabled">[] {
  return (show.effects?.instances ?? []).flatMap((instance) =>
    (show.effects?.definitions?.find((d) => d.name === instance.definition)?.outputs ?? []).map(
      (output) => {
        const input: MasterInput = {
          from: "Output",
          instance: instance.name,
          output: output.name,
        };
        const off = instance.muted
          ? "muted"
          : show.running_effects?.includes(instance.name)
            ? undefined
            : "not running";
        const level = levels.find(
          (l) => l.instance === instance.name && l.output === output.name,
        )?.level;
        return {
          label: masterInputName(show, input),
          detail: "effect output",
          kind: "effect",
          input,
          level: off ? 100 : Math.round(level ?? 100),
          ...(off ? { off } : level === undefined ? { unknown: true } : {}),
        };
      },
    ),
  );
}

/** Everything that can be a master of a channel, with its present value. */
// @req FR-1596, FR-1602
export function masterChoices(
  show: State,
  fixture: number,
  attribute: Attribute,
  context: ChoiceContext = {},
): MasterChoice[] {
  const target = context.target ?? firstTarget(show, fixture);
  const isSource = sourceFinder(show, target, attribute, context.channels ?? []);
  const connected = connectedTo(show, target, attribute);
  const refusal = (input: MasterInput): string | undefined => {
    if (isSource(input)) {
      return target.type === "Group"
        ? "already a source of this channel in the group"
        : "already a source of this channel";
    }
    return connected.has(inputKey(input)) ? "already a master of this channel" : undefined;
  };
  return [
    ...controlChoices(show),
    ...faderChoices(show),
    ...outputChoices(show, context.outputs ?? []),
  ].map((choice) => {
    const disabled = refusal(choice.input);
    return disabled ? { ...choice, disabled } : choice;
  });
}

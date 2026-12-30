// Masters of output channels (US-894, US-895; ADR-0185): which channels take
// one, what can be connected as one and why not, and the commands. The server
// holds the connections and multiplies; this module only words and arranges.
import type { Attribute } from "../protocol/Attribute";
import type { ClientMessage } from "../protocol/ClientMessage";
import type { Control } from "../protocol/Control";
import type { FlowChannel } from "../protocol/FlowChannel";
import type { Master } from "../protocol/Master";
import type { MasterInput } from "../protocol/MasterInput";
import type { MasterTarget } from "../protocol/MasterTarget";
import type { OutputLevel } from "../protocol/OutputLevel";
import type { State } from "../protocol/State";
import { channelName } from "./channelnames";
import { shownName } from "./controlname";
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
  const members = show.fixtures.filter((f) => groupMembers(show, group).includes(f.id));
  return [...new Set(members.flatMap((f) => f.channels))].map((attribute) => ({
    name: attribute,
    routes: members.map((f) => ({
      fixture: f.id,
      attribute: f.channels.includes(attribute) ? attribute : null,
    })),
  }));
}

const passes = (routes: GroupFader["routes"], fixture: number, attribute: Attribute) =>
  routes.some((r) => r.fixture === fixture && r.attribute === attribute);

/** Whether a row of the control drives this channel of the fixture. */
function controlDrives(show: State, control: Control, fixture: number, attribute: Attribute) {
  return (control.rows ?? []).some(({ target, drive }) => {
    if (["GroupMaster", "Speed", "Size", "Input", "Feed"].includes(drive.to)) return false;
    if (target.type === "GroupChannel") {
      const channel = groupFaders(show, target.group).find((c) => c.name === target.channel);
      return !!channel && passes(channel.routes, fixture, attribute);
    }
    if (target.type === "Channel") {
      const f = show.fixtures.find((x) => x.id === fixture);
      return (
        f?.universe === target.universe && f.channels[target.channel - f.address] === attribute
      );
    }
    if (drive.to !== "Attribute" && drive.to !== "Output") return false;
    const reached =
      target.type === "Fixture"
        ? target.fixture === fixture
        : target.type === "Group" && groupMembers(show, target.name).includes(fixture);
    return reached && drive.attribute === attribute;
  });
}

/** Whether the input is a source of this channel of the fixture. */
// @req FR-1596
function isSourceOf(
  show: State,
  input: MasterInput,
  fixture: number,
  attribute: Attribute,
  channel: FlowChannel | undefined,
): boolean {
  const sources = channel?.sources ?? [];
  if (input.from === "GroupChannel") {
    const found = groupFaders(show, input.group).find((c) => c.name === input.channel);
    return !!found && passes(found.routes, fixture, attribute);
  }
  if (input.from === "Control") {
    return (
      sources.some((s) => s.kind === "Control" && s.name === input.control) ||
      show.layouts
        .flatMap((l) => l.pages)
        .flatMap((p) => p.controls)
        .some((c) => c.name === input.control && controlDrives(show, c, fixture, attribute))
    );
  }
  const instance = show.effects?.instances?.find((i) => i.name === input.instance);
  const lane = show.effects?.definitions
    ?.find((d) => d.name === instance?.definition)
    ?.outputs?.find((o) => o.name === input.output)?.lane;
  const state = show.fixtures.find((f) => f.id === fixture);
  if (!instance || !lane || !state) return false;
  // An effect that acts on the mixed value is no source.
  if (sources.some((s) => s.kind === "Effect" && s.name === input.instance && s.after_mix)) {
    return false;
  }
  return instanceChannels(show, instance, state, [lane]).includes(attribute);
}

/** Why an input cannot be connected to the target, if it cannot. */
// @req FR-1596
function refusal(
  show: State,
  input: MasterInput,
  fixture: number,
  attribute: Attribute,
  target: MasterTarget,
  channels: NonNullable<ChoiceContext["channels"]>,
): string | undefined {
  const fixtures = target.type === "Group" ? groupMembers(show, target.group) : [fixture];
  const source = fixtures.some((id) =>
    isSourceOf(
      show,
      input,
      id,
      attribute,
      channels.find((c) => c.fixture === id && c.channel.attribute === attribute)?.channel,
    ),
  );
  if (source) {
    return target.type === "Group"
      ? "already a source of this channel in the group"
      : "already a source of this channel";
  }
  const key = JSON.stringify(input);
  const connected = (show.masters ?? []).some(
    (m) =>
      m.attribute === attribute &&
      JSON.stringify(m.input) === key &&
      (m.target.type === "Group"
        ? target.type === "Group"
          ? m.target.group === target.group
          : groupMembers(show, m.target.group).includes(fixture)
        : target.type === "Fixture" && m.target.fixture === fixture),
  );
  return connected ? "already a master of this channel" : undefined;
}

/** The faders and knobs of the Live pages, once each. */
// @req FR-1602
function controlChoices(show: State): Omit<MasterChoice, "disabled">[] {
  const seen = new Set<string>();
  return show.layouts
    .flatMap((l) => l.pages)
    .flatMap((page) => page.controls.map((control) => ({ page, control })))
    .filter(({ control }) => control.kind === "Fader" || control.kind === "Knob")
    .filter(({ control }) => !seen.has(control.name) && seen.add(control.name))
    .map(({ page, control }) => {
      const position =
        show.control_levels?.find((c) => c.control === control.name)?.level ??
        levelOf(control, show, []) ??
        0;
      return {
        label: shownName(control),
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
  return [
    ...controlChoices(show),
    ...faderChoices(show),
    ...outputChoices(show, context.outputs ?? []),
  ].map((choice) => {
    const disabled = refusal(
      show,
      choice.input,
      fixture,
      attribute,
      target,
      context.channels ?? [],
    );
    return disabled ? { ...choice, disabled } : choice;
  });
}

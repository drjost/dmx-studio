// The rows of the Link panel (FR-1220 to FR-1245, ADR-0136): how they are grouped and worded, what the choice of a row
// offers, what Duplicate takes next and what the picker makes of them. The
// server drives and changes the rows; this is free of the DOM.
import type { Attribute } from "../protocol/Attribute";
import type { Control } from "../protocol/Control";
import type { FlowChannel } from "../protocol/FlowChannel";
import type { FlowSource } from "../protocol/FlowSource";
import type { Link } from "../protocol/Link";
import type { LinkRow } from "../protocol/LinkRow";
import type { RowDrive } from "../protocol/RowDrive";
import type { State } from "../protocol/State";
import { channelName } from "./channelnames";
import { attributeChoices, leftAlone } from "./controls";
import { groupChannelLabel } from "./mixing";
import { targetName } from "./pages";
import { outputName, rowTargets, sameTarget } from "./rows";

/** The two lists of the panel (FR-1234). */
export type TargetList = "fixtures" | "effects";

export const listOf = (target: Link): TargetList =>
  target.type === "Effect" ? "effects" : "fixtures";

/** Whether the kind of a target is one a picker of the panel chooses. */
const PICKABLE: Link["type"][] = ["Group", "GroupChannel", "Fixture", "Channel", "Effect"];

/** The targets of the rows of one list, each with its rows and their places. */
export interface TargetRows {
  target: Link;
  name: string;
  rows: { row: LinkRow; index: number }[];
}

// A fader or knob lists the targets of its rows; an XY pad or colour mixer
// also those without a row; positions and a colour picker their targets.
// @req FR-1234, FR-1242
export function targetGroups(control: Control, show: State, list: TargetList): TargetRows[] {
  const rows = control.rows ?? [];
  const level = control.kind === "Fader" || control.kind === "Knob";
  const targetsOnly = control.kind === "Positions" || control.kind === "ColourPicker";
  const own = level ? [] : (control.targets ?? []).filter((t) => PICKABLE.includes(t.type));
  const found = targetsOnly
    ? own
    : [...rowTargets(rows), ...own.filter((t) => !rows.some((r) => sameTarget(r.target, t)))];
  return found
    .filter((target) => listOf(target) === list)
    .map((target) => ({
      target,
      name: targetName(target, show),
      rows: rows.flatMap((row, index) => (sameTarget(row.target, target) ? [{ row, index }] : [])),
    }));
}

/** The name of a DMX channel or group channel: what it does. */
export function channelFunction(show: State, target: Link): string {
  if (target.type === "GroupChannel") {
    return groupChannelLabel(show, target.group, target.channel);
  }
  if (target.type !== "Channel") return "";
  const f = show.fixtures.find(
    (x) =>
      x.universe === target.universe &&
      target.channel >= x.address &&
      target.channel < x.address + x.channels.length,
  );
  const attribute = f?.channels[target.channel - f.address];
  return f && attribute ? channelName(show, f.id, attribute) : targetName(target, show);
}

/** What a choice of a row is called. */
export function driveName(drive: RowDrive): string {
  switch (drive.to) {
    case "Attribute":
      return drive.attribute;
    case "GroupMaster":
      return "Group master";
    case "Input":
      return `Input · ${drive.name}`;
    case "ChannelValue":
      return "Channel value";
    case "Output":
      return `${outputName(drive.output)} → ${drive.attribute}`;
    case "Feed":
      return `${outputName(drive.output)} → ${drive.name}`;
    default:
      return drive.to;
  }
}

/** A row in words: target, what the control drives on it and its send amount. */
// @req FR-1229, FR-1472
export function rowLine(show: State, row: LinkRow): string {
  const drive =
    row.drive.to === "Value"
      ? `${channelFunction(show, row.target)} · Value`
      : driveName(row.drive);
  const send = row.drive.to === "ChannelValue" ? "" : ` · ${Math.round(row.send ?? 100)}%`;
  return `${targetName(row.target, show)} · ${drive}${send}`;
}

export const rowLines = (show: State, control: Control): string[] =>
  (control.rows ?? []).map((row) => rowLine(show, row));

/**
 * What a control with rows shows on its face: the setting of its first row in
 * front of its value, "+" and the number of further rows behind it.
 */
// @req FR-1238
export function faceText(show: State, control: Control, value: string): string {
  const [first, ...more] = control.rows ?? [];
  if (!first) return value;
  const { drive } = first;
  const setting =
    drive.to === "Value" || drive.to === "ChannelValue"
      ? channelFunction(show, first.target)
      : drive.to === "Input"
        ? drive.name
        : driveName(drive);
  return `${setting}${more.length > 0 ? ` +${more.length}` : ""} · ${value}`;
}

export interface Choice {
  drive: RowDrive;
  text: string;
}

/** Whether two choices drive the same thing, which a target has only once. */
function sameDrive(a: RowDrive, b: RowDrive): boolean {
  if (a.to === "Value" || a.to === "ChannelValue") {
    return b.to === "Value" || b.to === "ChannelValue";
  }
  if (a.to === "Attribute") return b.to === "Attribute" && a.attribute === b.attribute;
  if (a.to === "Output") {
    return b.to === "Output" && a.output === b.output && a.attribute === b.attribute;
  }
  const input = a.to === "Input" || a.to === "Feed";
  return a.to === b.to && (!input || a.name === (b as { name: string }).name);
}

/** The fixtures of a row's target as the helpers of controls read them. */
const only = (control: Control, target: Link): Control => ({
  ...control,
  rows: [],
  targets: [target],
});

/** The attributes the target has, each marked "3 of 4" where not all have it. */
// @req FR-1222
function attributeOptions(show: State, control: Control, target: Link): Choice[] {
  return attributeChoices(only(control, target), show, [], true).map(({ attribute, text }) => {
    const [count, , total] = text.split(" ");
    return {
      drive: { to: "Attribute", attribute },
      text: count === total ? attribute : `${attribute} · ${String(count)} of ${String(total)}`,
    };
  });
}

/** The inputs of an instance that a row can feed, in their order. */
// @req FR-1231, FR-1522
export function fedInputNames(show: State, name: string): string[] {
  const instance = show.effects?.instances?.find((i) => i.name === name);
  const definition = show.effects?.definitions?.find((d) => d.name === instance?.definition);
  return (definition?.inputs ?? [])
    .filter((i) => i.kind.type !== "Switch" && !i.builtin)
    .map((i) => i.name);
}

/** Speed, Size and every input of the instance that is not a Switch input. */
// @req FR-1231
function effectOptions(show: State, name: string): Choice[] {
  const drives: RowDrive[] = [
    { to: "Speed" },
    { to: "Size" },
    ...fedInputNames(show, name).map((input): RowDrive => ({ to: "Input", name: input })),
  ];
  return drives.map((drive) => ({ drive, text: driveName(drive) }));
}

/** What the rows of this target can be set to, without the choices of channel rows. */
function options(show: State, control: Control, row: LinkRow): Choice[] {
  // @req FR-1522: a row of an output to an effect offers the inputs.
  if (row.target.type === "Effect" && row.drive.to === "Feed") {
    const { output } = row.drive;
    return fedInputNames(show, row.target.name).map((name) => ({
      drive: { to: "Feed", output, name },
      text: name,
    }));
  }
  if (row.target.type === "Effect") return effectOptions(show, row.target.name);
  // @req FR-1241: a row of an output offers the attributes for that output.
  if (row.drive.to === "Output") {
    const { output } = row.drive;
    return attributeOptions(show, control, row.target).map(({ drive, text }) => ({
      drive: { to: "Output", output, attribute: (drive as { attribute: Attribute }).attribute },
      text,
    }));
  }
  if (row.drive.to !== "Attribute" && row.drive.to !== "GroupMaster") return [];
  const master: Choice[] =
    row.target.type === "Group" ? [{ drive: { to: "GroupMaster" }, text: "Group master" }] : [];
  return [...attributeOptions(show, control, row.target), ...master];
}

/**
 * The choices of a row, always with the one it has: an attribute no fixture
 * has (Q-630) stands in the list all the same. A channel row offers Value,
 * and Channel value on a fader whose single row it is.
 */
// @req FR-1222, FR-1230, FR-1231
export function rowChoices(show: State, control: Control, row: LinkRow): Choice[] {
  if (row.drive.to === "Value" || row.drive.to === "ChannelValue") {
    const single = control.kind === "Fader" && control.rows?.length === 1;
    const value: Choice = { drive: { to: "Value" }, text: "Value" };
    return single || row.drive.to === "ChannelValue"
      ? [value, { drive: { to: "ChannelValue" }, text: "Channel value" }]
      : [value];
  }
  const found = options(show, control, row);
  if (found.some((c) => sameDrive(c.drive, row.drive))) return found;
  const fixtures = row.drive.to === "Attribute" || row.drive.to === "Output";
  const none =
    fixtures && row.target.type === "Group"
      ? ` · 0 of ${show.groups.find((g) => g.name === (row.target as { name: string }).name)?.fixtures.length ?? 0}`
      : "";
  const text = row.drive.to === "Output" ? row.drive.attribute : driveName(row.drive);
  return [{ drive: row.drive, text: `${text}${none}` }, ...found];
}

/**
 * What Duplicate on the row would take: the next choice from the row's own
 * onward that no row of this target drives, as the server picks it (FR-1225).
 */
// @req FR-1225
export function nextDrive(show: State, control: Control, row: LinkRow): RowDrive | undefined {
  const found = options(show, control, row);
  const at = found.findIndex((c) => sameDrive(c.drive, row.drive));
  if (at < 0) return undefined;
  return [...found.slice(at + 1), ...found.slice(0, at)].find(
    (c) =>
      !(control.rows ?? []).some(
        (r) => sameTarget(r.target, row.target) && sameDrive(r.drive, c.drive),
      ),
  )?.drive;
}

/** The fixtures a row leaves alone, in words; empty where it drives them all. */
// @req FR-1223, FR-1471
export function leftAloneText(show: State, control: Control, row: LinkRow): string {
  if (row.drive.to !== "Attribute" && row.drive.to !== "Output") return "";
  const attribute: Attribute = row.drive.attribute;
  const names = leftAlone(only(control, row.target), show, [], attribute);
  if (names.length === 0) return "";
  const have = names.length === 1 ? "has" : "have";
  return `${attribute}: ${names.join(", ")} ${have} none, left alone`;
}

/**
 * The control after Apply in the picker of one list: rows of targets that stay
 * ticked are kept, those of the others go, newly ticked targets are left to
 * the server, which gives each its first row. The other list, and targets
 * that no picker chooses, stay.
 */
// @req FR-1236, FR-1221
export function applyRows(control: Control, list: TargetList, ticked: Link[]): Partial<Control> {
  const rows = control.rows ?? [];
  const picks = (t: Link) => PICKABLE.includes(t.type) && listOf(t) === list;
  const stays = (t: Link) => ticked.some((other) => sameTarget(other, t));
  const kept = rows.filter((r) => !picks(r.target) || stays(r.target));
  const added = ticked.filter((t) => !kept.some((r) => sameTarget(r.target, t)));
  return {
    link: undefined,
    targets: [...(control.targets ?? []).filter((t) => !picks(t)), ...added],
    rows: kept,
    behaviour: undefined,
    attribute: undefined,
    sends: undefined,
  };
}

/** The targets ticked when the picker of a list opens. */
export function tickedTargets(control: Control, list: TargetList): Link[] {
  const all = [...rowTargets(control.rows ?? []), ...(control.targets ?? [])];
  return all
    .filter((t, i) => all.findIndex((other) => sameTarget(other, t)) === i)
    .filter((t) => PICKABLE.includes(t.type) && listOf(t) === list);
}

const members = (show: State, target: Link): number[] =>
  target.type === "Fixture"
    ? [target.fixture]
    : target.type === "Group"
      ? (show.groups.find((g) => g.name === target.name)?.fixtures ?? [])
      : [];

/** Whether the row drives this channel of the fixture, by itself. */
function drivesChannel(show: State, row: LinkRow, fixture: number, channel: FlowChannel): boolean {
  const { target, drive } = row;
  if (drive.to === "Attribute" || drive.to === "Output") {
    return drive.attribute === channel.attribute && members(show, target).includes(fixture);
  }
  if (drive.to === "GroupMaster") {
    return channel.attribute === "Intensity" && members(show, target).includes(fixture);
  }
  if (target.type === "Channel") {
    const f = show.fixtures.find((x) => x.id === fixture);
    return (
      target.universe === channel.universe && channel.addresses.includes(target.channel) && !!f
    );
  }
  if (target.type === "GroupChannel") {
    return !!show.group_channels
      ?.find((g) => g.group === target.group)
      ?.channels.find((c) => c.name === target.channel)
      ?.routes.some((r) => r.fixture === fixture && r.attribute === channel.attribute);
  }
  return false;
}

/**
 * The rows, in words, behind a source of a fixture channel in Signal flow: the
 * rows of a control that drive the channel, or those of every control on the
 * effect instance that sends (FR-1229).
 */
// @req FR-1229
export function sourceLines(
  show: State,
  fixture: number,
  channel: FlowChannel,
  source: Pick<FlowSource, "kind" | "name">,
): string {
  if (source.kind !== "Control" && source.kind !== "Effect") return "";
  const seen = new Set<string>();
  const controls = show.layouts
    .flatMap((l) => l.pages)
    .flatMap((p) => p.controls)
    .filter((c) => !seen.has(c.name) && seen.add(c.name));
  return controls
    .flatMap((control) => {
      const rows = control.rows ?? [];
      if (source.kind === "Control") {
        if (control.name !== source.name) return [];
        return rows
          .filter((r) => drivesChannel(show, r, fixture, channel))
          .map((r) => rowLine(show, r));
      }
      return rows
        .filter((r) => r.target.type === "Effect" && r.target.name === source.name)
        .map((r) => `${control.label?.trim() || control.name}: ${rowLine(show, r)}`);
    })
    .join("; ");
}

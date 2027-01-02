// The Signal flow view By fixture: the words and order of its rows, the
// folded summaries, the display order of the channels and the search
// (ADR-0124, US-636, US-637). The engine mixes and keeps the priority order;
// this module only arranges the report and builds the commands.
import { percentText } from "./format";
import { sourceLines } from "./linkpanel";
import type { Attribute } from "../protocol/Attribute";
import type { ChannelRule } from "../protocol/ChannelRule";
import type { ChannelType } from "../protocol/ChannelType";
import type { ClientMessage } from "../protocol/ClientMessage";
import type { ControlKind } from "../protocol/ControlKind";
import type { FixtureFlow } from "../protocol/FixtureFlow";
import type { FixtureState } from "../protocol/FixtureState";
import type { FlowChannel } from "../protocol/FlowChannel";
import type { FlowSource } from "../protocol/FlowSource";
import type { MixDefaults } from "../protocol/MixDefaults";
import type { RowKey } from "../protocol/RowKey";
import type { RowState } from "../protocol/RowState";
import type { State } from "../protocol/State";
import { channelName } from "./channelnames";
import { channelKind } from "./channelsview";
import { CHANNEL_VALUE, channelSourceName } from "./channelvalue";
import { inputControlNames, shownNameOf } from "./controlname";
import { kindColour } from "./flowboard";
import { muteOfControl, muteOfEffect, type SourceMute } from "./mute";
import { addressLabel, groupChannelLabel, isVirtual, masterInputName } from "./mixing";
import { pageNames } from "./placements";

/** The six mix rules, as offered, with a line that explains each. */
// @req FR-1017
export const MIX_RULES: { id: ChannelRule; label: string; why: string }[] = [
  { id: "Top", label: "Top of list wins", why: "The highest row that sends wins." },
  {
    id: "Latest",
    label: "Last changed wins",
    why: "The row that changed last wins; a higher row wins a tie.",
  },
  { id: "Highest", label: "Highest wins", why: "The highest value wins; a higher row wins a tie." },
  {
    id: "Lowest",
    label: "Lowest wins",
    why: "The lowest value wins, like a limit; a higher row wins a tie.",
  },
  { id: "Add", label: "Add up", why: "All sending rows are added, up to 100%." },
  { id: "Average", label: "Average", why: "The average of all sending rows." },
];

/** The words of a mix rule. */
export const mixRule = (id: ChannelRule | undefined) => MIX_RULES.find((r) => r.id === id);

/** The channel types with a default rule each, and where the show keeps it. */
// @req FR-1037
export const CHANNEL_TYPES: { id: ChannelType; name: string; key: keyof MixDefaults }[] = [
  { id: "Intensity", name: "Intensity", key: "intensity" },
  { id: "Colour", name: "Colour", key: "colour" },
  { id: "Position", name: "Position", key: "position" },
  { id: "Beam", name: "Beam, gobo and focus", key: "beam" },
  { id: "Other", name: "Everything else", key: "other" },
];

export const channelTypeName = (type: ChannelType | undefined) =>
  CHANNEL_TYPES.find((t) => t.id === type)?.name ?? "Everything else";

/** The name of a channel of a fixture; a raw channel by its fixture definition. */
export function channelTitle(show: State, fixture: number, attribute: Attribute): string {
  return channelKind(attribute, channelName(show, fixture, attribute)).name;
}

/** The numbers, counted from 1, that the attribute has among the channels of the fixture. */
export function channelNumbers(fixture: FixtureState, attribute: Attribute): number[] {
  return fixture.channels.flatMap((a, i) => (a === attribute ? [i + 1] : []));
}

/** "Ch 2 · U1 · 42", both numbers and addresses for a 16-bit channel; "virtual" without one. */
// @req FR-1608
export function channelAddress(fixture: FixtureState, channel: FlowChannel): string {
  if (isVirtual(channel)) return addressLabel(channel);
  const numbers = channelNumbers(fixture, channel.attribute).join("+");
  return `Ch ${numbers} · U${channel.universe} · ${channel.addresses.join("+")}`;
}

/** The universe and address range of a fixture. */
export function addressRange(fixture: FixtureState): string {
  const last = fixture.address + fixture.channels.length - 1;
  const range = last > fixture.address ? `${fixture.address}–${last}` : String(fixture.address);
  return `U${fixture.universe} · ${range}`;
}

/** One source of a channel as a row shows it. */
export interface SourceRow {
  /** Stable among the rows of its channel. */
  id: string;
  /** The row of the priority order; none for set by hand and after-mix rows. */
  key: RowKey | undefined;
  name: string;
  /** The name in folded summaries. */
  short: string;
  kind: string;
  /** "via" and the group channel it comes through, or empty. */
  via: string;
  colour: string;
  sent: string;
  level: string;
  state: string;
  counts: boolean;
  pinned: boolean;
  /** The Mute toggle of the control or instance of the row. */
  mute?: SourceMute | undefined;
}

const STATES: Record<RowState, string> = {
  Counts: "counts",
  Below: "below",
  Older: "older change",
  Lower: "lower",
  Higher: "higher",
  Adds: "adds",
  InAverage: "in average",
  NotSending: "not sending",
  ByHandWins: "by hand wins",
  Muted: "muted",
};

const CONTROL_KINDS: Partial<Record<ControlKind, string>> = {
  Fader: "fader",
  Knob: "knob",
  Button: "button",
  ColourPicker: "colour picker",
  ColourGrid: "colour grid",
};

/** The kind and the name of a source, in full and as a summary names it. */
// @req FR-396, FR-720, FR-723, FR-1016, FR-1018
function named(show: State, channel: FlowChannel, source: FlowSource) {
  // @req FR-1584: a group fader has an empty control name.
  if (source.kind === "GroupFader") {
    const name = `${source.group} › ${source.channel}`;
    return { name, short: name, kind: "group fader" };
  }
  if (source.kind === "ByHand") {
    return { name: "Set by hand", short: "by hand", kind: "pinned on top" };
  }
  if (source.key?.kind === "Scenes" || source.kind === "Programmer") {
    const latest = source.name === "Scenes" ? "" : source.name;
    return { name: latest ? `Scenes · ${latest}` : "Scenes", short: "Scenes", kind: "scenes" };
  }
  if (source.kind === "Scene") {
    return { name: source.name, short: source.name, kind: "scene" };
  }
  if (source.kind === "Effect") {
    const kind = source.after_mix ? "effect · after the mix" : "effect";
    return { name: source.name, short: source.name, kind };
  }
  if (source.name === CHANNEL_VALUE) {
    const name = channelSourceName(show, channel, source);
    return { name, short: name, kind: "fader" };
  }
  const control = show.layouts
    .flatMap((l) => l.pages)
    .flatMap((p) => p.controls)
    .find((c) => c.name === source.name);
  const label = shownNameOf(show, source.name);
  return {
    name: [label, ...pageNames(show.layouts, source.name)].join(" · "),
    short: label,
    kind: (control && CONTROL_KINDS[control.kind]) ?? "control",
  };
}

/**
 * The sources of a channel as rows, in the order of the report (top = higher).
 * Its fixture `id` is found by its address if not given; a virtual Intensity
 * has none.
 */
// @req FR-1016
export function sourceRows(show: State, channel: FlowChannel, id?: number): SourceRow[] {
  const fixture = show.fixtures.find((f) =>
    id === undefined
      ? f.universe === channel.universe &&
        channel.addresses.some((a) => a >= f.address && a < f.address + f.channels.length)
      : f.id === id,
  );
  return channel.sources.map((source, i) => {
    // @req FR-1229: the rows that drive this channel.
    const lines = fixture ? sourceLines(show, fixture.id, channel, source) : "";
    const { group, channel: through, key } = source;
    const state = source.state ?? (source.counts ? "Counts" : "Below");
    const silent = state === "NotSending";
    // @req FR-1281
    const mute =
      source.kind === "Effect"
        ? muteOfEffect(show, source.name)
        : source.kind === "Control"
          ? muteOfControl(show, source.name)
          : undefined;
    return {
      mute,
      id: key ? JSON.stringify(key) : `${source.kind}-${source.name}-${i}`,
      key,
      ...named(show, channel, source),
      via: [
        group && through ? `via ${group} · ${groupChannelLabel(show, group, through)}` : "",
        lines,
      ]
        .filter(Boolean)
        .join("; "),
      colour: kindColour(source.kind),
      sent: silent ? "–" : `${percentText(source.sent)}`,
      level: silent ? "–" : `${percentText(source.level)}`,
      state: STATES[state],
      counts: source.counts,
      pinned: source.kind === "ByHand",
    };
  });
}

/**
 * Moves the row at `from` of the rows that can move to the place `to`, or
 * `null` if there is no such place.
 */
// @req FR-1043
export function moveSourceMessage(
  fixture: number,
  attribute: Attribute,
  rows: SourceRow[],
  from: number,
  to: number,
): ClientMessage | null {
  const keys = rows.flatMap((r) => (r.key ? [r.key] : []));
  const source = keys[from];
  if (!source || from === to || to < 0 || to >= keys.length) return null;
  const before = keys.filter((_, i) => i !== from)[to];
  return {
    type: "MoveSource",
    fixture,
    attribute,
    source,
    ...(before ? { before } : {}),
  };
}

const HIDE_UNASSIGNED_KEY = "dmxstudio.flow.hideUnassigned";

/** Whether this device hides the channels without a source; on until turned off. */
// @req FR-1046
export const hidesUnassigned = (storage: Pick<Storage, "getItem">) =>
  storage.getItem(HIDE_UNASSIGNED_KEY) !== "off";

export function storeHidesUnassigned(storage: Pick<Storage, "setItem">, hide: boolean): void {
  storage.setItem(HIDE_UNASSIGNED_KEY, hide ? "on" : "off");
}

/** Whether a source is connected to the channel; a value set by hand is one. */
// @req FR-1046
export const isAssigned = (channel: FlowChannel) => channel.sources.length > 0;

/** The line of a fixture card for the channels it hides. */
// @req FR-1046
export const hiddenLine = (hidden: number) =>
  `${hidden === 1 ? "1 channel" : `${hidden} channels`} without a source hidden`;

/**
 * The channels in the order stored for the fixture type, unlisted ones last;
 * a virtual Intensity stands before all of them.
 */
// @req FR-1020, FR-1608
export function orderedChannels(
  show: State,
  fixture: FixtureState,
  channels: FlowChannel[],
): FlowChannel[] {
  const order = show.channel_orders?.[fixture.type_name] ?? [];
  const place = (c: FlowChannel) => {
    if (isVirtual(c)) return -1;
    const i = order.indexOf(c.attribute);
    return i < 0 ? order.length : i;
  };
  return [...channels].sort((a, b) => place(a) - place(b));
}

/**
 * Moves the channel at `from` of the shown order to `to` for every fixture of
 * the type, or `null` if there is no such place.
 */
// @req FR-1020
export function channelOrderMessage(
  show: State,
  fixtureType: string,
  shown: Attribute[],
  from: number,
  to: number,
): ClientMessage | null {
  const channels = [...shown];
  if (from === to || to < 0 || to >= channels.length) return null;
  const [moved] = channels.splice(from, 1);
  if (moved === undefined) return null;
  channels.splice(to, 0, moved);
  // Channels that only other modes of the type have keep their place at the end.
  const others = (show.channel_orders?.[fixtureType] ?? []).filter((a) => !shown.includes(a));
  return {
    type: "SetChannelOrder",
    fixture_type: fixtureType,
    channels: [...channels, ...others],
  };
}

/** The source that counts on a channel, and how many further rows it has. */
export interface ChannelSummary {
  name: string;
  short: string;
  kind: string;
  via: string;
  colour: string;
  value: string;
  further: number;
}

/** A channel folded to the source that counts. */
// @req FR-1018
export function channelSummary(show: State, channel: FlowChannel, id?: number): ChannelSummary {
  const rows = sourceRows(show, channel, id);
  const counting = rows.filter((r) => r.counts);
  // An effect after the mix gives the value where it acts.
  const after = counting.find((r) => !r.key && !r.pinned);
  const combines = channel.mix_rule === "Add" || channel.mix_rule === "Average";
  const winner = after ?? counting[0];
  const value = `${percentText(channel.level ?? 0)}`;
  const further = Math.max(rows.length - 1, 0);
  if (!after && combines && counting.length > 1) {
    const name = `${mixRule(channel.mix_rule)?.label} of ${counting.length} sources`;
    return { name, short: name, kind: "", via: "", colour: kindColour("Control"), value, further };
  }
  if (!winner) {
    const name = "nothing sends";
    return { name, short: name, kind: "", via: "", colour: "var(--faint)", value, further };
  }
  const { name, short, kind, via, colour } = winner;
  return { name, short, kind, via, colour, value, further };
}

/** The line of a folded fixture, such as "Dimmer 80% from Fader 1 · Red 100% from Scenes". */
// @req FR-1032
export function fixtureSummary(show: State, fixture: number, channels: FlowChannel[]): string {
  return channels
    .map((c) => {
      const s = channelSummary(show, c, fixture);
      const title = channelTitle(show, fixture, c.attribute);
      const from = s.short === "nothing sends" ? ", nothing sends" : ` from ${s.short}`;
      return `${title} ${s.value}${from}`;
    })
    .join(" · ");
}

/** Where `text` contains the search text, in any letter case. */
export const contains = (text: string, needle: string) =>
  needle !== "" && text.toLowerCase().includes(needle);

/** What a search finds on one channel. */
export interface ChannelHit {
  /** Its channel number or DMX address is the number searched for. */
  address: boolean;
  /** One of its sources matches, so that it is opened. */
  source: boolean;
}

/** What a search shows of one fixture. */
export interface FixtureHit {
  /** The channels to show. */
  shown: Set<Attribute>;
  /** The channels that match themselves. */
  channels: Map<Attribute, ChannelHit>;
}

/** Whether `needle` is the channel number or the DMX address of the channel. */
function isAddress(needle: string, fixture: FixtureState, channel: FlowChannel): boolean {
  if (/^\d+$/.test(needle)) {
    const n = Number(needle);
    return channelNumbers(fixture, channel.attribute).includes(n) || channel.addresses.includes(n);
  }
  const written = /^u(\d+)[ .:](\d+)$/.exec(needle);
  return (
    written !== null &&
    channel.universe === Number(written[1]) &&
    channel.addresses.includes(Number(written[2]))
  );
}

/** The search text as it is matched: trimmed, in lower case. */
export const searchNeedle = (query: string) => query.trim().toLowerCase();

/**
 * The fixtures with a match, by id: fixture, channel, source and master names,
 * group channels, channel numbers and DMX addresses. A number matches names
 * that contain it too.
 */
// @req FR-1021, FR-1022, FR-1596
export function searchFlow(
  show: State,
  flows: FixtureFlow[],
  query: string,
): Map<number, FixtureHit> {
  const needle = searchNeedle(query);
  const found = new Map<number, FixtureHit>();
  const named = inputControlNames(show);
  for (const fixture of show.fixtures) {
    const channels = new Map<Attribute, ChannelHit>();
    const all = flows.find((f) => f.fixture === fixture.id)?.channels ?? [];
    for (const channel of all) {
      const address = isAddress(needle, fixture, channel);
      const source = sourceRows(show, channel, fixture.id).some(
        (r) => contains(r.name, needle) || contains(r.via, needle),
      );
      const name = contains(channelTitle(show, fixture.id, channel.attribute), needle);
      const master = channel.masters.some(
        (m) => m.kind === "Input" && contains(masterInputName(show, m.input, named), needle),
      );
      if (address || source || name || master) channels.set(channel.attribute, { address, source });
    }
    const itself = contains(fixture.name, needle);
    if (!itself && channels.size === 0) continue;
    const shown = itself ? all.map((c) => c.attribute) : channels.keys();
    found.set(fixture.id, { shown: new Set(shown), channels });
  }
  return found;
}

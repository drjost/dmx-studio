// The view By control of Signal flow (US-638): one card per fader, scene and
// effect instance with every output channel it is connected to, whether it
// drives it now or could drive it and why not. The engine mixes and reports
// (FR-1023); this module only arranges, words and searches.
import { percentText } from "./format";
import type { Attribute } from "../protocol/Attribute";
import type { ChannelRule } from "../protocol/ChannelRule";
import type { Control } from "../protocol/Control";
import type { FixtureFlow } from "../protocol/FixtureFlow";
import type { FlowChannel } from "../protocol/FlowChannel";
import type { FlowSource } from "../protocol/FlowSource";
import type { RowState } from "../protocol/RowState";
import type { State } from "../protocol/State";
import { channelName } from "./channelnames";
import { channelKind } from "./channelsview";
import { CHANNEL_VALUE, channelSourceName, feedsChannel, isChannelRemote } from "./channelvalue";
import { shownName, shownNameOf } from "./controlname";
import { flowOutput, kindColour, SOURCE_COLOURS } from "./flowboard";
import { addressLabel, fedInstances, groupChannelLabel, isVirtual } from "./mixing";
import { rowLine, rowLines, sourceLines } from "./linkpanel";
import { masterRows } from "./masters";
import { kindInfo } from "./pages";

export type CardKind = "control" | "scene" | "effect";

/** One source of an output channel as the opened row lists it. */
export interface StackRow {
  name: string;
  /** The group channel it comes through, else empty. */
  via: string;
  colour: string;
  level: string;
  state: string;
  /** Whether it counts at the moment. */
  counts: boolean;
  /** Whether it is the source of the card. */
  mine: boolean;
}

/** One output channel a card is connected to. */
export interface Output {
  key: string;
  fixture: number;
  name: string;
  /** "via group · channel" or "direct". */
  via: string;
  /** The channel number on the fixture, from 1; 0 for a virtual Intensity. */
  number: number;
  universe: number;
  addresses: number[];
  /** "Ch 1 · U1 · 21", or "virtual". */
  label: string;
  drives: boolean;
  reason: string;
  /** The value the source sends here. */
  sends: string;
  /** The value sent in percent, with its bar, and as DMX value (FR-1401). */
  value: string;
  dmx: string;
  meter: number;
  colour: string;
  /** The mix rule of the channel. */
  rule: string;
  sources: StackRow[];
}

export interface Card {
  id: string;
  kind: CardKind;
  /** The name of the control, scene or instance in the show. */
  source: string;
  name: string;
  /** Its kind and place, e.g. "fader · Live page 1". */
  where: string;
  colour: string;
  /** The control of a card of the kind control, if a page holds it. */
  control?: Control;
  /** The link rows of that control in words (FR-1229). */
  rows?: string[];
  /** The channels it is a master of, in words (FR-1601). */
  masters?: string[];
  outputs: Output[];
}

export type Filter = "all" | "now" | "could";

/** A card as the search and the filter leave it. */
export interface Shown {
  card: Card;
  outputs: Output[];
  nameHit: boolean;
  /** The keys of the outputs that the search matches. */
  hits: Set<string>;
}

const RULES: Record<ChannelRule, string> = {
  Top: "Top of list wins",
  Latest: "Last changed wins",
  Highest: "Highest wins",
  Lowest: "Lowest wins",
  Add: "Add up",
  Average: "Average",
};

const WORDS: Record<RowState, string> = {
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

const COUNTING: RowState[] = ["Counts", "Adds", "InAverage"];
const NOT_SENDING = "This control is not sending";

const stateOf = (s: FlowSource): RowState => s.state ?? (s.counts ? "Counts" : "Lower");
const sending = (s: FlowSource) => stateOf(s) !== "NotSending";

/** How a source is named. */
// @req FR-396, FR-723, FR-726
function sourceName(show: State, channel: FlowChannel, source: FlowSource): string {
  if (source.kind === "GroupFader") return `${source.group} › ${source.channel}`;
  if (source.kind === "ByHand") return "Set by hand";
  if (source.name === CHANNEL_VALUE) return channelSourceName(show, channel, source);
  if (source.key?.kind === "Scenes" && source.kind === "Programmer") return "Scenes";
  return source.kind === "Control" ? shownNameOf(show, source.name) : source.name;
}

function viaName(show: State, source: FlowSource): string {
  return source.group && source.channel
    ? `${source.group} · ${groupChannelLabel(show, source.group, source.channel)}`
    : "";
}

/** Why the source `mine` of a channel drives it, or why it only could. */
// @req FR-1027
function judge(
  show: State,
  channel: FlowChannel,
  sources: FlowSource[],
  mine: FlowSource,
): { drives: boolean; reason: string } {
  const state = stateOf(mine);
  const could = (reason: string) => ({ drives: false, reason });
  if (state === "NotSending") return could(NOT_SENDING);
  // @req FR-1284
  if (state === "Muted") return could("Muted");
  if (state === "ByHandWins") return could("Set by hand on this channel");
  const many = sources.filter((s) => sending(s) && !s.after_mix).length;
  const rule = channel.mix_rule ?? "Highest";
  if (COUNTING.includes(state)) {
    let reason = {
      Top: `top of ${many} sources`,
      Latest: "changed last",
      Highest: `highest of ${many} sources`,
      Lowest: `lowest of ${many} sources`,
      Add: `added to ${many} sources`,
      Average: `in the average of ${many} sources`,
    }[rule];
    if (many <= 1) reason = "only source";
    if (mine.after_mix) reason = "acts after the mix";
    return { drives: true, reason };
  }
  const winner = sources.find((s) => stateOf(s) === "Counts" && !s.after_mix);
  const x = winner ? sourceName(show, channel, winner) : "Another source";
  const at = winner ? ` (${percentText(winner.level)})` : "";
  if (state === "Below") return could(`${x} is above it`);
  if (state === "Older") return could(`${x} changed later`);
  return could(`${x} is ${state === "Higher" ? "lower" : "higher"}${at}`);
}

/** What makes the rows of a channel belong to one card. */
interface Member {
  id: string;
  kind: CardKind;
  source: string;
  name: string;
  where: string;
  colour: string;
  control?: Control;
  rows?: string[];
  masters?: string[];
  /** The source of the card among those of the channel, if it is connected. */
  pick: (fixture: number, channel: FlowChannel, sources: FlowSource[]) => Pick | undefined;
}

interface Pick {
  mine: FlowSource;
  /** The reason where the row stands for the card without being its source. */
  other?: string;
}

/** The counting row first, else one that sends, else the first. */
function best(rows: FlowSource[]): Pick | undefined {
  const mine = rows.find((s) => COUNTING.includes(stateOf(s))) ?? rows.find(sending) ?? rows[0];
  return mine ? { mine } : undefined;
}

const allControls = (show: State) =>
  show.layouts.flatMap((l) => l.pages).flatMap((p) => p.controls);

/** The pages that hold a control, with the layout where there are several. */
// @req FR-720
function pagesOf(show: State, name: string): string {
  const found = show.layouts.flatMap((l) =>
    l.pages
      .filter((p) => p.controls.some((c) => c.name === name))
      .map((p) => (show.layouts.length > 1 ? `${l.name} › ${p.name}` : p.name)),
  );
  return [...new Set(found)].join(", ");
}

// @req FR-1601
function masterLines(show: State, of: Parameters<typeof masterRows>[1]) {
  const lines = masterRows(show, of).map((r) => r.text);
  return lines.length > 0 ? { masters: lines } : {};
}

// @req FR-846, FR-1045, FR-1026
function controlMember(show: State, control: Control): Member {
  const remote = isChannelRemote(control);
  // A Level fader on a scene sends through the fader of that scene.
  const fed = new Set([
    ...fedInstances(show, control.name).map((i) => i.name),
    // @req FR-1229: and the instances of its Speed and Size rows.
    ...(control.rows ?? []).flatMap((r) => (r.target.type === "Effect" ? [r.target.name] : [])),
  ]);
  const own = (channel: FlowChannel, s: FlowSource) =>
    remote
      ? s.kind === "Control" && s.name === CHANNEL_VALUE && feedsChannel(control, channel, s)
      : s.kind === "Control" && s.name === control.name;
  return {
    id: `control:${control.name}`,
    kind: "control",
    source: control.name,
    name: shownName(control),
    where: `${kindInfo(control.kind).name.toLowerCase()} · ${pagesOf(show, control.name)}`,
    colour: SOURCE_COLOURS.control,
    control,
    ...(control.rows?.length ? { rows: rowLines(show, control) } : {}),
    ...masterLines(show, { control: control.name }),
    pick: (_, channel, sources) =>
      best(sources.filter((s) => own(channel, s))) ??
      best(sources.filter((s) => s.kind === "Effect" && fed.has(s.name))),
  };
}

/** Whether the scene is up: recalled last or in a Session column. */
export function scenePlaying(show: State, name: string): boolean {
  return (
    show.current_scene === name || (show.session?.columns.some((c) => c.playing === name) ?? false)
  );
}

// @req FR-1045, FR-1027
function sceneMember(show: State, scene: State["scenes"][number]): Member {
  const columns = Object.keys(scene.clips ?? {});
  const on = scenePlaying(show, scene.name);
  const holds = (fixture: number, attribute: Attribute) =>
    scene.values.some((v) => v.fixture === fixture && v.attribute === attribute);
  return {
    id: `scene:${scene.name}`,
    kind: "scene",
    source: scene.name,
    name: scene.name,
    where: columns.length > 0 ? `scene · Session column ${columns.join(", ")}` : "scene",
    colour: SOURCE_COLOURS.scene,
    pick: (fixture, channel, sources) => {
      const own = sources.filter((s) => s.kind === "Scene" && s.name === scene.name);
      if (own.some(sending)) return best(own);
      if (!holds(fixture, channel.attribute)) return best(own);
      // The one row of all recalled scenes, which another scene holds now.
      const shared = sources.find((s) => s.key?.kind === "Scenes");
      if (on && shared && sending(shared)) {
        return { mine: shared, other: `${sourceName(show, channel, shared)} changed later` };
      }
      return best(own) ?? (shared ? { mine: shared, other: NOT_SENDING } : undefined);
    },
  };
}

// @req FR-1045
function effectMember(show: State, name: string): Member {
  const targets = show.effects?.instances?.find((i) => i.name === name)?.targets ?? [];
  const on = targets
    .map((t) => {
      if (t.type === "Fixture") return show.fixtures.find((f) => f.id === t.fixture)?.name ?? "";
      if (t.type === "Group") return t.group;
      return `${t.group} · ${groupChannelLabel(show, t.group, t.channel)}`;
    })
    .join(", ");
  return {
    id: `effect:${name}`,
    kind: "effect",
    source: name,
    name,
    where: on ? `effect · on ${on}` : "effect",
    colour: SOURCE_COLOURS.effect,
    ...masterLines(show, { instance: name }),
    pick: (_, __, sources) => best(sources.filter((s) => s.kind === "Effect" && s.name === name)),
  };
}

/** Every control, scene and instance that could have a card, in that order. */
function members(show: State, flows: FixtureFlow[]): Member[] {
  const seen = new Set<string>();
  const controls = allControls(show).filter((c) => !seen.has(c.name) && seen.add(c.name));
  // A source that no page holds, e.g. of a control deleted since it sent.
  const unknown = flows
    .flatMap((f) => f.channels)
    .flatMap((c) => c.sources)
    .filter((s) => s.kind === "Control" && s.name !== CHANNEL_VALUE && !seen.has(s.name))
    .map((s) => s.name);
  return [
    ...controls.map((c) => controlMember(show, c)),
    ...[...new Set(unknown)].map((name): Member => ({
      id: `control:${name}`,
      kind: "control",
      source: name,
      name,
      where: "control",
      colour: SOURCE_COLOURS.control,
      pick: (_, __, sources) =>
        best(sources.filter((s) => s.kind === "Control" && s.name === name)),
    })),
    ...show.scenes.map((s) => sceneMember(show, s)),
    ...(show.effects?.instances ?? []).map((i) => effectMember(show, i.name)),
  ];
}

/** The rows of the card's control that drive the channel (FR-1229). */
// @req FR-1229
function rowsBehind(
  show: State,
  fixture: number,
  channel: FlowChannel,
  mine: FlowSource,
  control?: Control,
): string {
  if (!control?.rows?.length) return "";
  if (mine.kind === "Effect") {
    return control.rows
      .filter((r) => r.target.type === "Effect" && r.target.name === mine.name)
      .map((r) => rowLine(show, r))
      .join("; ");
  }
  return sourceLines(show, fixture, channel, mine);
}

// @req FR-1026, FR-1028
function output(
  show: State,
  flow: FixtureFlow,
  channel: FlowChannel,
  sources: FlowSource[],
  { mine, other }: Pick,
  control?: Control,
): Output {
  const fixture = show.fixtures.find((f) => f.id === flow.fixture);
  const number = (fixture?.channels.indexOf(channel.attribute) ?? 0) + 1;
  const kind = channelKind(channel.attribute, channelName(show, flow.fixture, channel.attribute));
  const out = flowOutput(channel);
  const through = viaName(show, mine);
  const judged = other ? { drives: false, reason: other } : judge(show, channel, sources, mine);
  return {
    key: `${flow.fixture}-${channel.attribute}`,
    fixture: flow.fixture,
    name: `${flow.name} · ${kind.name}`,
    via:
      rowsBehind(show, flow.fixture, channel, mine, control) ||
      (through ? `via ${through}` : "direct"),
    number,
    universe: channel.universe,
    addresses: channel.addresses,
    // @req FR-1608
    label: isVirtual(channel)
      ? addressLabel(channel)
      : `Ch ${number} · U${channel.universe} · ${channel.addresses.join("+")}`,
    ...judged,
    sends: other || !sending(mine) ? "–" : percentText(mine.sent),
    value: out.value,
    dmx: out.dmx,
    meter: out.meter,
    colour: out.colour,
    rule: RULES[channel.mix_rule ?? "Highest"],
    sources: sources.map((s) => ({
      name: sourceName(show, channel, s),
      via: viaName(show, s),
      colour: kindColour(s.kind),
      level: sending(s) ? percentText(s.level) : "–",
      state: WORDS[stateOf(s)],
      counts: COUNTING.includes(stateOf(s)),
      mine: s === mine && !other,
    })),
  };
}

/**
 * The cards of every control, scene and effect instance that is connected to
 * at least one output channel of the report, its channels in patch order.
 */
// @req FR-1045, FR-1026
export function controlCards(show: State, flows: FixtureFlow[]): Card[] {
  const patched = [...show.fixtures].sort(
    (a, b) => a.universe - b.universe || a.address - b.address || a.id - b.id,
  );
  const channels = patched
    .flatMap((fixture) => flows.filter((f) => f.fixture === fixture.id))
    .flatMap((flow) =>
      flow.channels.map((channel) => ({ flow, channel, sources: channel.sources })),
    );
  return members(show, flows).flatMap(({ pick, ...member }): Card[] => {
    const outputs = channels.flatMap(({ flow, channel, sources }) => {
      const picked = pick(flow.fixture, channel, sources);
      return picked ? [output(show, flow, channel, sources, picked, member.control)] : [];
    });
    // A control with rows or a master is listed, also where it reaches nothing.
    return outputs.length > 0 || member.rows || member.masters ? [{ ...member, outputs }] : [];
  });
}

/** Whether the search text matches an output: its name, channel number or address. */
function matches(o: Output, query: string): boolean {
  const address = /^u(\d+)[\s.:]+(\d+)$/.exec(query);
  if (address) {
    return o.universe === Number(address[1]) && o.addresses.includes(Number(address[2]));
  }
  return (
    o.name.toLowerCase().includes(query) ||
    String(o.number) === query ||
    o.addresses.some((a) => String(a) === query)
  );
}

/** The cards and rows that the search and the filter leave; a master drives while connected. */
// @req FR-1030, FR-1601
export function searchCards(cards: Card[], search: string, filter: Filter): Shown[] {
  const query = search.trim().toLowerCase();
  return cards.flatMap((card): Shown[] => {
    const nameHit =
      query !== "" &&
      (card.name.toLowerCase().includes(query) || card.source.toLowerCase().includes(query));
    const hits = new Set(
      query === "" ? [] : card.outputs.filter((o) => matches(o, query)).map((o) => o.key),
    );
    const outputs = card.outputs.filter(
      (o) =>
        (query === "" || nameHit || hits.has(o.key)) &&
        (filter === "all" || (filter === "now") === o.drives),
    );
    const bare =
      (query === "" || nameHit) &&
      ((filter === "all" && card.outputs.length === 0) ||
        (filter === "now" && card.masters !== undefined));
    return outputs.length > 0 || bare ? [{ card, outputs, nameHit, hits }] : [];
  });
}

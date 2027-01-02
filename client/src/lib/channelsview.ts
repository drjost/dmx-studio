// The Channels view of UI concept 2: one fader per channel under the band
// of its fixture, the source of each value, releasing and the "Why this
// value?" sheet (US-145 to US-150; ADR-0060, ADR-0072). The engine mixes;
// this module only arranges, words and builds messages.
import { percentText } from "./format";
import type { Attribute } from "../protocol/Attribute";
import type { ChannelsReport } from "../protocol/ChannelsReport";
import type { ClientMessage } from "../protocol/ClientMessage";
import type { FixtureState } from "../protocol/FixtureState";
import type { FlowChannel } from "../protocol/FlowChannel";
import type { GroupLevel } from "../protocol/GroupLevel";
import type { Rgb } from "../protocol/Rgb";
import type { State } from "../protocol/State";
import { shownNameOf } from "./controlname";
import { outputText } from "./flowboard";
import { hasAttribute, hasVirtualIntensity, isAdditive, VIRTUAL } from "./fixtureattributes";
import { fixtureColour } from "./groupcolours";
import { addressLabel, isVirtual, masterLabel, ruleLabel } from "./mixing";
import { cssColour, WHITE_HEX } from "./palettes";

export { fixtureColour };

const CHANNELS = 512;

/** How the function of a channel is shown: a word, a symbol, a light colour. */
export interface ChannelKind {
  name: string;
  symbol: string;
  /** The colour of the light for functions that are light, else `null`. */
  light: string | null;
}

// @req FR-335, NFR-043, FR-701, FR-702, FR-703, FR-704, FR-705, FR-706, FR-707, FR-708, FR-709
// Strobe, speed and macro are not attributes; they show as soon as the
// attribute model knows them (Q-295).
const KINDS: Record<string, ChannelKind> = {
  Intensity: { name: "Intensity", symbol: "☀", light: "var(--attr-intensity)" },
  Red: { name: "Red", symbol: "●", light: "var(--attr-red)" },
  Green: { name: "Green", symbol: "●", light: "var(--attr-green)" },
  Blue: { name: "Blue", symbol: "●", light: "var(--attr-blue)" },
  White: { name: "White", symbol: "●", light: "var(--attr-white)" },
  Amber: { name: "Amber", symbol: "●", light: "var(--attr-amber)" },
  UV: { name: "UV", symbol: "●", light: "var(--attr-uv)" },
  Lime: { name: "Lime", symbol: "●", light: "var(--attr-lime)" },
  Cyan: { name: "Cyan", symbol: "◐", light: "var(--attr-cyan)" },
  Magenta: { name: "Magenta", symbol: "◐", light: "var(--attr-magenta)" },
  Yellow: { name: "Yellow", symbol: "◐", light: "var(--attr-yellow)" },
  ColorTemperature: { name: "Colour temperature", symbol: "K", light: null },
  Shutter: { name: "Shutter", symbol: "ϟ", light: null },
  Frost: { name: "Frost", symbol: "❄", light: null },
  Pan: { name: "Pan", symbol: "↔", light: null },
  Tilt: { name: "Tilt", symbol: "↕", light: null },
  Strobe: { name: "Strobe", symbol: "ϟ", light: null },
  Speed: { name: "Speed", symbol: "⏱", light: null },
  ColorWheel: { name: "Colour wheel", symbol: "◔", light: null },
  Gobo: { name: "Gobo", symbol: "✱", light: null },
  GoboRotation: { name: "Gobo rotation", symbol: "⟳", light: null },
  Prism: { name: "Prism", symbol: "◭", light: null },
  PrismRotation: { name: "Prism rotation", symbol: "⟲", light: null },
  Focus: { name: "Focus", symbol: "◎", light: null },
  Zoom: { name: "Zoom", symbol: "⤢", light: null },
  Iris: { name: "Iris", symbol: "◉", light: null },
  Macro: { name: "Macro", symbol: "▶", light: null },
};

/** The word, symbol and light colour of a function; `null` is a free channel. */
// @req FR-335, NFR-043
export function channelKind(
  attribute: Attribute | string | null,
  name: string | null = null,
): ChannelKind {
  if (attribute === null) return { name: "Free", symbol: "·", light: null };
  // A raw channel is a plain fader with the name from the fixture file (FR-560).
  // @req FR-560
  if (attribute.startsWith("Raw:")) return { name: name ?? "Raw", symbol: "•", light: null };
  return KINDS[attribute] ?? { name: attribute, symbol: "•", light: null };
}

/** One fader: one channel, or a coarse and a fine channel (16 bit). */
export interface Fader {
  /** DMX addresses, coarse first; none for a virtual Intensity (FR-1608). */
  addresses: number[];
  attribute: Attribute | null;
  /** The name the fixture file gives a raw channel (FR-560), else `null`. */
  name?: string | null;
  /** The top of its range: percent for a virtual Intensity, else DMX. */
  max: 100 | 255 | 65535;
  /** The fixtures that use the channel; more than one where they share it. */
  fixtures: number[];
}

/** Whether the fader is a virtual Intensity, which is no DMX channel. */
// @req FR-1608
export const isVirtualFader = (fader: Fader) => fader.addresses.length === 0;

/** What the address of a fader is called: "73+74" for 16 bit, or "virtual". */
// @req FR-336, FR-1608
export const addressText = (fader: Fader) => fader.addresses.join("+") || VIRTUAL;

/** One text per fader of a universe, to keep a value it is held at by. */
export const faderKey = (universe: number, fader: Fader) =>
  isVirtualFader(fader)
    ? `${universe}/${VIRTUAL}/${fader.fixtures.join("/")}`
    : `${universe}/${fader.addresses.join("/")}`;

export type Band =
  | {
      kind: "fixtures";
      fixtures: FixtureState[];
      shared: boolean;
      first: number;
      last: number;
      colour: string;
      faders: Fader[];
    }
  | { kind: "free"; first: number; last: number; faders: Fader[] };

/** The virtual Intensity of the fixtures that have one, as a fader. */
// @req FR-1605, FR-1608
function virtualFader(fixtures: FixtureState[]): Fader[] {
  const ids = fixtures.filter(hasVirtualIntensity).map((f) => f.id);
  return ids.length === 0
    ? []
    : [{ addresses: [], attribute: "Intensity", name: null, max: 100, fixtures: ids }];
}

function channelDetails(show: State, fixture: FixtureState) {
  const type = show.fixture_types.find((t) => t.name === fixture.type_name);
  return type?.modes.find((m) => m.name === fixture.mode)?.details ?? [];
}

/** The faders of a fixture: a fine channel joins its coarse channel (FR-336). */
// @req FR-336
function fadersOf(show: State, fixture: FixtureState, ids: number[]): Fader[] {
  const details = channelDetails(show, fixture);
  const fineOf = (offset: number) => details[offset]?.fine_of ?? null;
  const faders: Fader[] = [];
  fixture.channels.forEach((attribute, offset) => {
    if (fineOf(offset) !== null) return;
    const fine = fixture.channels.findIndex((_, o) => fineOf(o) === offset);
    const addresses = [fixture.address + offset];
    if (fine >= 0) addresses.push(fixture.address + fine);
    // @req FR-560
    const name = details[offset]?.name || null;
    faders.push({ addresses, attribute, name, max: fine >= 0 ? 65535 : 255, fixtures: ids });
  });
  return faders;
}

/**
 * The bands of `universe` in address order: one per fixture, one for
 * fixtures that start at the same address, and with `usedOnly` off a block
 * marked "Free" for each run of unused channels.
 */
// @req FR-330, FR-331, FR-332, FR-334
export function bands(show: State, universe: number, usedOnly: boolean): Band[] {
  const here = show.fixtures
    .filter((f) => f.universe === universe)
    .sort((a, b) => a.address - b.address || a.id - b.id);
  const result: Band[] = [];
  const used = new Set<number>();
  for (const f of here) {
    const band = result.find((b) => b.kind === "fixtures" && b.fixtures[0]?.address === f.address);
    if (band && band.kind === "fixtures") {
      band.fixtures.push(f);
      band.shared = true;
      continue;
    }
    result.push({
      kind: "fixtures",
      fixtures: [f],
      shared: false,
      first: f.address,
      last: f.address + f.channels.length - 1,
      colour: fixtureColour(show, f.id),
      faders: [],
    });
  }
  for (const band of result) {
    if (band.kind !== "fixtures") continue;
    const widest = band.fixtures.reduce((a, b) => (b.channels.length > a.channels.length ? b : a));
    band.faders = [
      ...virtualFader(band.fixtures),
      ...fadersOf(
        show,
        widest,
        band.fixtures.map((f) => f.id),
      ),
    ];
    band.last = Math.max(...band.fixtures.map((f) => f.address + f.channels.length - 1));
    for (const fader of band.faders) fader.addresses.forEach((a) => used.add(a));
  }
  if (usedOnly) return result;
  const free: Band[] = [];
  let start: number | null = null;
  for (let a = 1; a <= CHANNELS + 1; a++) {
    const open = a <= CHANNELS && !used.has(a);
    if (open && start === null) start = a;
    if (!open && start !== null) {
      const faders: Fader[] = [];
      for (let c = start; c < a; c++) {
        faders.push({ addresses: [c], attribute: null, max: 255, fixtures: [] });
      }
      free.push({ kind: "free", first: start, last: a - 1, faders });
      start = null;
    }
  }
  return [...result, ...free].sort((a, b) => a.first - b.first);
}

function range(first: number, last: number): string {
  return first === last ? `${first}` : `${first}–${last}`;
}

/** Names, fixture type and address range of a band; "shared" where they share it. */
// @req FR-331, FR-332
export function bandTitle(band: Band): string {
  if (band.kind === "free") return `Free · ${range(band.first, band.last)}`;
  const names = band.fixtures.map((f) => f.name).join(", ");
  const types = [...new Set(band.fixtures.map((f) => f.type_name))].join(", ");
  const shared = band.shared ? " · shared" : "";
  return `${names} · ${types} · ${range(band.first, band.last)}${shared}`;
}

/** What the report says of the virtual Intensity of these fixtures, if anything. */
// @req FR-1608
const virtualOf = (report: ChannelsReport | undefined, fixtures: number[]) =>
  report?.virtual_intensity?.find((v) => fixtures.includes(v.fixture));

/**
 * The value of a fader from the 512 values of a universe; that of a virtual
 * Intensity from the report, or `null` while there is none.
 */
// @req FR-330, FR-336, FR-1608
export function faderValue(values: number[], fader: Fader): number;
export function faderValue(
  values: number[],
  fader: Fader,
  report: ChannelsReport | undefined,
): number | null;
export function faderValue(values: number[], fader: Fader, report?: ChannelsReport): number | null {
  const [coarse, fine] = fader.addresses;
  if (coarse === undefined) return virtualOf(report, fader.fixtures)?.before ?? null;
  const high = values[coarse - 1] ?? 0;
  if (fader.max === 255 || fine === undefined) return high;
  return high * 256 + (values[fine - 1] ?? 0);
}

/** A value in percent of its range, rounded. */
// @req FR-330
export function percent(value: number, max: number): number {
  return Math.round((value / max) * 100);
}

/**
 * The DMX value of a fader as written: "128", or coarse and fine as "128/0";
 * nothing for a virtual Intensity.
 */
// @req FR-1560, FR-1608
export function dmxText(value: number, max: number): string {
  if (max === 100) return "";
  return max > 255 ? `${value >> 8}/${value & 255}` : String(value);
}

/** "Intensity 40%" on a colour that a virtual Intensity scales, else nothing. */
// @req FR-1608
export function factorText(report: ChannelsReport | undefined, fader: Fader): string | undefined {
  const found = isAdditive(fader.attribute) ? virtualOf(report, fader.fixtures) : undefined;
  return found && masterLabel({ kind: "Intensity", percent: found.output });
}

/** Convert the original level before rounding its percentage for display. */
// @req FR-1560
export function levelDmx(level: number, max: Fader["max"] = 255): string {
  // Mirror the engine's f32 operations, including rounding at half a fine step.
  const share = Math.fround(Math.fround(Math.min(100, Math.max(0, level))) / 100);
  return dmxText(Math.round(Math.fround(share * max)), max);
}

/** The DMX value at full; none for a virtual Intensity, which has no address. */
// @req FR-1560, FR-1605
export function attributeMax(
  show: State,
  fixture: FixtureState,
  attribute: Attribute,
): 255 | 65535 | undefined {
  if (attribute === "Intensity" && hasVirtualIntensity(fixture)) return undefined;
  const details = channelDetails(show, fixture);
  const coarse = fixture.channels.findIndex(
    (a, i) => a === attribute && details[i]?.fine_of == null,
  );
  return coarse >= 0 && details.some((d) => d.fine_of === coarse) ? 65535 : 255;
}

/**
 * The messages that set a fader by hand: both channels of a 16-bit fader, or
 * the fixture channel of a virtual Intensity.
 */
// @req FR-336, FR-339, FR-1605
export function faderMessages(universe: number, fader: Fader, value: number): ClientMessage[] {
  if (isVirtualFader(fader)) {
    const level = Math.min(100, Math.max(0, value));
    return [{ type: "SetByHand", fixtures: fader.fixtures, attribute: "Intensity", level }];
  }
  const v = Math.min(fader.max, Math.max(0, Math.round(value)));
  const [coarse, fine] = fader.addresses;
  if (coarse === undefined) return [];
  if (fader.max === 255 || fine === undefined) {
    return [{ type: "SetChannel", universe, channel: coarse, value: v }];
  }
  return [
    { type: "SetChannel", universe, channel: coarse, value: v >> 8 },
    { type: "SetChannel", universe, channel: fine, value: v & 255 },
  ];
}

/** Whether a master lowers the output of the fader's channel. */
// @req FR-330
export function lowered(report: ChannelsReport | undefined, fader: Fader): boolean {
  if (!report) return false;
  // @req FR-1608
  if (isVirtualFader(fader)) {
    const found = virtualOf(report, fader.fixtures);
    return found !== undefined && found.output < found.before;
  }
  const a = (fader.addresses[0] ?? 1) - 1;
  return (report.output[a] ?? 0) < (report.before[a] ?? 0);
}

/** The colour of red, green and blue scaled by the intensity, or `null`. */
// @req FR-333, FR-1608
export function swatch(band: Band, values: number[], report?: ChannelsReport): string | null {
  if (band.kind !== "fixtures") return null;
  const of = (attribute: Attribute) => band.faders.find((f) => f.attribute === attribute);
  const [r, g, b] = [of("Red"), of("Green"), of("Blue")];
  if (!r || !g || !b) return null;
  // Fixtures on the same address can have a virtual and a real one.
  const scale = band.faders
    .filter((f) => f.attribute === "Intensity")
    .reduce((s, f) => s * ((faderValue(values, f, report) ?? f.max) / f.max), 1);
  const c = (f: Fader) => Math.round((faderValue(values, f) / f.max) * 255 * scale);
  return `rgb(${c(r)}, ${c(g)}, ${c(b)})`;
}

/** The colour a picker on the swatch opens with: the channel values without intensity. */
// @req FR-724
export function pickerHex(band: Band, values: number[]): string {
  if (band.kind !== "fixtures") return WHITE_HEX;
  const of = (attribute: Attribute) => {
    const fader = band.faders.find((f) => f.attribute === attribute);
    return fader ? (faderValue(values, fader) / fader.max) * 100 : 0;
  };
  const colour = { red: of("Red"), green: of("Green"), blue: of("Blue") };
  // A picker that opens on black hides every hue.
  const dark = colour.red + colour.green + colour.blue === 0;
  return dark ? WHITE_HEX : cssColour(colour);
}

/**
 * The messages a colour picked on the swatch of the fixtures `ids` sends: it
 * sets their red, green and blue channels by hand, as moving those faders
 * would, and those of the other selected fixtures if one of `ids` is selected.
 * Other colour channels stay (Q-458).
 */
// @req FR-724, FR-371
export function pickColourMessages(
  show: State,
  ids: number[],
  selection: number[],
  colour: Rgb,
): ClientMessage[] {
  const all = ids.some((id) => selection.includes(id)) ? [...ids, ...selection] : ids;
  const parts: Partial<Record<Attribute, number>> = {
    Red: colour.red,
    Green: colour.green,
    Blue: colour.blue,
  };
  return show.fixtures
    .filter((f) => all.includes(f.id))
    .flatMap((f) =>
      fadersOf(show, f, [f.id]).flatMap((fader) => {
        const level = fader.attribute === null ? undefined : parts[fader.attribute];
        return level === undefined
          ? []
          : faderMessages(f.universe, fader, (level / 100) * fader.max);
      }),
    );
}

/** The source that gives a fader its value, if any. */
// @req FR-338, FR-1608
export const faderSource = (report: ChannelsReport | undefined, fader: Fader) =>
  isVirtualFader(fader)
    ? virtualOf(report, fader.fixtures)?.source
    : report?.sources.find((s) => s.address === fader.addresses[0]);

/** The words under a fader: the source of its value, or nothing. */
// @req FR-338
export function sourceText(report: ChannelsReport | undefined, fader: Fader): string {
  const source = faderSource(report, fader);
  if (!source) return "";
  if (source.kind === "ByHand") return source.group ?? "By hand";
  if (source.name === "" && source.group) return source.group;
  return source.name;
}

/** Asks for the live values of a universe, or stops with `null` (ADR-0072). */
// @req FR-337
export function channelsWatchMessage(universe: number | null): ClientMessage {
  return { type: "WatchChannels", universe };
}

/** Whether a fader is set by hand, as a DMX channel or as a fixture channel. */
// @req FR-339, NFR-043
export function isByHand(show: State, universe: number, fader: Fader): boolean {
  const set = show.universes.find((u) => u.universe === universe)?.set_channels ?? [];
  if (fader.addresses.some((a) => set.includes(a))) return true;
  return (show.by_hand ?? []).some(
    (h) => fader.fixtures.includes(h.fixture) && h.attribute === fader.attribute,
  );
}

/** Whether a fader or knob sends live to the channel of a fader. */
// @req FR-1612
export function isLive(show: State, fader: Fader): boolean {
  return (show.live ?? []).some(
    (l) => fader.fixtures.includes(l.fixture) && l.attribute === fader.attribute,
  );
}

/** Releases a fader: both channels of a 16-bit fader, or only a virtual Intensity. */
// @req FR-341, FR-1605
export function releaseMessages(universe: number, fader: Fader): ClientMessage[] {
  if (isVirtualFader(fader)) {
    return [{ type: "ReleaseByHand", fixtures: fader.fixtures, attribute: "Intensity" }];
  }
  return fader.addresses.map((channel) => ({ type: "ReleaseChannel", universe, channel }));
}

/** Releases every channel of a fixture that is set by hand or live (Q-297). */
// @req FR-342, FR-1612
export function releaseFixtureMessages(show: State, id: number): ClientMessage[] {
  const f = show.fixtures.find((x) => x.id === id);
  if (!f) return [];
  const set = show.universes.find((u) => u.universe === f.universe)?.set_channels ?? [];
  const messages: ClientMessage[] = set
    .filter((c) => c >= f.address && c < f.address + f.channels.length)
    .sort((a, b) => a - b)
    .map((channel) => ({ type: "ReleaseChannel", universe: f.universe, channel }));
  if ([...(show.by_hand ?? []), ...(show.live ?? [])].some((h) => h.fixture === id)) {
    messages.push({ type: "ReleaseByHand", fixtures: [id] });
  }
  return messages;
}

/** How many DMX and fixture channels are set by hand. */
// @req FR-1595
export function handCount(show: State): number {
  const dmx = show.universes.reduce((n, u) => n + u.set_channels.length, 0);
  return dmx + (show.by_hand ?? []).length;
}

/** Releases everything set by hand or live and every sending group fader. */
// @req FR-1595, FR-1612
export function releaseAllMessages(show: State): ClientMessage[] {
  const messages: ClientMessage[] = [];
  for (const u of [...show.universes].sort((a, b) => a.universe - b.universe)) {
    for (const channel of [...u.set_channels].sort((a, b) => a - b)) {
      messages.push({ type: "ReleaseChannel", universe: u.universe, channel });
    }
  }
  const held = [...(show.by_hand ?? []), ...(show.live ?? [])];
  const fixtures = [...new Set(held.map((h) => h.fixture))];
  if (fixtures.length > 0) messages.push({ type: "ReleaseByHand", fixtures });
  for (const h of show.group_hand ?? []) {
    messages.push({ type: "ReleaseGroupChannel", group: h.group, channel: h.channel });
  }
  return messages;
}

export type Filter =
  { kind: "none" } | { kind: "addresses"; addresses: Set<number> } | { kind: "text"; text: string };

/** Numbers, ranges and lists are addresses ("21-30", "1, 5, 9"); else text. */
// @req FR-346
export function parseFilter(text: string): Filter {
  const trimmed = text.trim();
  if (trimmed === "") return { kind: "none" };
  if (/^\d+(\s*-\s*\d+)?(\s*,\s*\d+(\s*-\s*\d+)?)*$/.test(trimmed)) {
    const addresses = new Set<number>();
    for (const part of trimmed.split(",")) {
      const [from, to] = part.split("-").map((p) => Number(p.trim()));
      const first = Math.max(1, Math.min(from ?? 1, to ?? from ?? 1));
      const last = Math.min(CHANNELS, Math.max(from ?? 1, to ?? from ?? 1));
      for (let a = first; a <= last; a++) addresses.add(a);
    }
    return { kind: "addresses", addresses };
  }
  return { kind: "text", text: trimmed.toLowerCase() };
}

function matches(show: State, f: FixtureState, text: string): boolean {
  const groups = show.groups.filter((g) => g.fixtures.includes(f.id)).map((g) => g.name);
  return [f.name, f.type_name, ...groups].some((s) => s.toLowerCase().includes(text));
}

/** The bands with only the channels or fixtures the filter asks for. */
// @req FR-346
export function filterBands(show: State, list: Band[], filter: Filter): Band[] {
  if (filter.kind === "none") return list;
  if (filter.kind === "text") {
    return list.filter(
      (b) => b.kind === "fixtures" && b.fixtures.some((f) => matches(show, f, filter.text)),
    );
  }
  return list
    .map((b) => ({
      ...b,
      faders: b.faders.filter((f) => f.addresses.some((a) => filter.addresses.has(a))),
    }))
    .filter((b) => b.faders.length > 0);
}

/** A group strip: one fader per group channel (FR-345). */
export interface Strip {
  group: string;
  /** How many fixtures the group has. */
  fixtures: number;
  channels: {
    name: string;
    /** The name shown where it differs from `name` (FR-714). */
    label?: string;
    attribute: Attribute | null;
    level: number | null;
    passes: number;
  }[];
}

/** The strips of the groups with fixtures in `universe`. */
// @req FR-344, FR-345, FR-346, FR-714
export function groupStrips(show: State, universe: number, filter: Filter): Strip[] {
  if (filter.kind === "addresses") return [];
  const here = new Set(show.fixtures.filter((f) => f.universe === universe).map((f) => f.id));
  return show.groups
    .filter((g) => g.fixtures.some((id) => here.has(id)))
    .filter((g) => filter.kind !== "text" || g.name.toLowerCase().includes(filter.text))
    .map((g) => ({
      group: g.name,
      fixtures: g.fixtures.length,
      channels: (show.group_channels?.find((c) => c.group === g.name)?.channels ?? []).map((c) => ({
        name: c.name,
        // The name from the fixture definition for a raw channel (FR-714).
        ...(c.label === undefined ? {} : { label: c.label }),
        attribute: c.attribute,
        level:
          show.group_hand?.find((h) => h.group === g.name && h.channel === c.name)?.level ?? null,
        passes: c.routes.filter((r) => r.attribute !== null).length,
      })),
    }));
}

/** The value of a group fader, or "not sending". */
// @req FR-1593
export function groupChannelText(level: number | null): string {
  return level === null ? "not sending" : `${percentText(level)}`;
}

/** The output of a fader's channel as the sheet shows it, from a combined value. */
// @req FR-1403
export function faderOutput(value: number, fader: Fader): { percent: number; dmx: string } {
  return outputText(fader.addresses.length > 1 ? [value >> 8, value & 255] : [value]);
}

/** The ghost mark of a group channel fader, in percent of the channel. */
export interface Ghost {
  low: number;
  high: number;
  text: string;
}

/**
 * Where the fixtures of a group channel are, or nothing while they are at the
 * fader's own value `own` (`null` is not set).
 */
// @req FR-1405, FR-1406
export function groupGhost(
  levels: GroupLevel[] | undefined,
  group: string,
  channel: string,
  own: number | null,
): Ghost | undefined {
  const found = levels?.find((l) => l.group === group && l.channel === channel);
  if (!found) return undefined;
  const low = Math.round(found.low);
  const high = Math.round(found.high);
  if (own !== null && low === Math.round(own) && high === low) return undefined;
  return { low, high, text: low === high ? `${low}%` : `${low}% to ${high}%` };
}

/** The content of the "Why this value?" sheet for one fixture channel. */
export interface Why {
  function: string;
  address: string;
  /** `dmx` is empty for a virtual Intensity. */
  sources: { text: string; value: string; dmx: string; route: string; wins: boolean }[];
  rule: string;
  masters: string[];
  /** Whole percent of full (FR-1403). */
  percent: number;
  /** Empty for a virtual Intensity, which sends nothing by itself. */
  dmx: string;
}

/** Words the Signal flow report of one channel for the sheet (FR-347). */
// @req FR-347, FR-396, FR-1403, FR-1608
export function explain(channel: FlowChannel, show?: State): Why {
  return {
    function: channelKind(channel.attribute).name,
    address: addressLabel(channel),
    // @req FR-1016: rows that send nothing are not senders of the value.
    sources: channel.sources
      .filter((s) => s.state !== "NotSending")
      .map((s) => ({
        text:
          s.kind === "GroupFader"
            ? `${s.group} › ${s.channel}`
            : s.kind === "ByHand" && s.name === ""
              ? "By hand"
              : s.kind === "Control"
                ? shownNameOf(show, s.name)
                : s.name,
        value: percentText(s.level),
        dmx: isVirtual(channel)
          ? ""
          : levelDmx(s.level, channel.addresses.length > 1 ? 65535 : 255),
        route: s.group && s.channel ? `via ${s.group} › ${s.channel}` : "direct",
        wins: s.counts,
      })),
    rule: ruleLabel(channel.rule),
    masters: channel.masters.map((m) => masterLabel(m, show)),
    ...(isVirtual(channel)
      ? { percent: Math.round(channel.virtual_output ?? 0), dmx: "" }
      : outputText(channel.dmx)),
  };
}

/** Watches the fixture of the sheet in Signal flow; nothing for a free channel. */
// @req FR-347
export function whyWatch(fader: Fader): ClientMessage {
  const fixture = fader.fixtures[0];
  return {
    type: "WatchFlow",
    query: fixture === undefined ? null : { Fixtures: { fixtures: [fixture] } },
  };
}

/** Sets the channel by hand to its value before the masters (Q-299). */
// @req FR-348
export function setByHandMessages(
  universe: number,
  fader: Fader,
  report: ChannelsReport | undefined,
): ClientMessage[] {
  const value = report ? faderValue(report.before, fader, report) : null;
  return value === null ? [] : faderMessages(universe, fader, value);
}

const PROPERTIES: Attribute[] = ["Intensity", "Red", "Green", "Blue", "White", "Pan", "Tilt"];

/** Fixture type, address and the intensity, colour and position it has. */
// @req FR-349
export function properties(
  show: State,
  id: number,
): { type: string; address: string; attributes: Attribute[] } | undefined {
  const f = show.fixtures.find((x) => x.id === id);
  if (!f) return undefined;
  return {
    type: f.type_name,
    address: `U${f.universe} · ${range(f.address, f.address + f.channels.length - 1)}`,
    attributes: PROPERTIES.filter((a) => hasAttribute(f, a)),
  };
}

/** How many faders the Channels view shows for its Both/Groups/Fixtures switch (FR-640). */
export function fadersShownCount(
  view: "Both" | "Groups" | "Fixtures",
  fixtureFaders: number,
  groupChannels: number,
): number {
  return (view === "Groups" ? 0 : fixtureFaders) + (view === "Fixtures" ? 0 : groupChannels);
}

/** The count in the toolbar of the Channels view (FR-640). */
// @req FR-640, FR-1612
export function channelsCountText(
  fadersShown: number,
  handSet: number,
  groupFaders = 0,
  live = 0,
): string {
  return `${fadersShown} faders shown · ${handSet} set by hand · ${groupFaders} group fader${groupFaders === 1 ? "" : "s"} · ${live} live`;
}

/** The legend of the Channels view: the mark of a hand-set channel and the "16" mark (FR-640). */
// @req FR-640
export const CHANNELS_LEGEND = {
  hand: "set by hand",
  wide: "16-bit: one fader for coarse and fine",
} as const;

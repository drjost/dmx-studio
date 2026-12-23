// Fixture types: listing, describing and editing them (US-080 to US-085).
import type { Attribute } from "../protocol/Attribute";
import type { ChannelDetail } from "../protocol/ChannelDetail";
import type { FixtureKey } from "../protocol/FixtureKey";
import type { FixtureType } from "../protocol/FixtureType";
import type { Mode } from "../protocol/Mode";
import type { ValueRange } from "../protocol/ValueRange";

/** A mode as the operator chooses it when adding a fixture. */
export type ModeChoice = {
  name: string;
  /** Number of channels. */
  channels: number;
  /** The function of each channel, in channel order. */
  functions: string[];
};

/** Manufacturer, name, version and own mark of a fixture type (ADR-0043). */
type Named = Pick<FixtureKey, "manufacturer" | "name" | "version" | "changed">;

/**
 * How a fixture type is named in a list of `all` listed types: with its
 * version where another listed type shares manufacturer and name, and with
 * "(own)" for an own version.
 */
// @req FR-173, FR-184
export function typeLabel(fixtureType: Named, all: Named[]): string {
  const shared = all.some(
    (t) =>
      t !== fixtureType &&
      t.manufacturer === fixtureType.manufacturer &&
      t.name === fixtureType.name &&
      t.version !== fixtureType.version,
  );
  const version = shared && fixtureType.version ? ` ${fixtureType.version}` : "";
  return `${fixtureType.name}${version}${fixtureType.changed ? " (own)" : ""}`;
}

/** The text a list of found fixture types shows instead of its rows, if any. */
// @req FR-171
export function noMatchText(found: unknown[]): string | null {
  return found.length === 0 ? "No fixture type matches." : null;
}

/** The details of each channel of a mode, the defaults where it gives none. */
function detailsOf(mode: Mode): ChannelDetail[] {
  return mode.channels.map((_, i) => mode.details[i] ?? { default: 0, fine_of: null, ranges: [] });
}

/** The modes of a fixture type to choose from. */
// @req FR-174
export function modeChoices(fixtureType: FixtureType): ModeChoice[] {
  return fixtureType.modes.map((mode) => {
    const details = detailsOf(mode);
    return {
      name: mode.name,
      channels: mode.channels.length,
      functions: mode.channels.map((c, i) => (details[i]?.fine_of != null ? `${c} fine` : c)),
    };
  });
}

/** Where a fixture type comes from, and whether it was changed. */
// @req FR-175
export function sourceText(fixtureType: FixtureType): string {
  const source = fixtureType.source;
  const from =
    source.kind === "Builtin"
      ? `Built-in, from ${source.library} (licence ${source.licence})`
      : source.kind === "Imported"
        ? `Imported from ${source.file}`
        : "Created in dmx-studio";
  return fixtureType.changed ? `${from}, changed in dmx-studio` : from;
}

/**
 * The mode with its channels in a new order: `order` lists the old position
 * of each channel; fine channels keep their coarse channel.
 */
function reorder(mode: Mode, order: number[]): Mode {
  const details = detailsOf(mode);
  return {
    ...mode,
    channels: order.map((i) => mode.channels[i] as Attribute),
    details: order.map((i) => {
      const d = details[i] as ChannelDetail;
      const coarse = d.fine_of == null ? -1 : order.indexOf(d.fine_of);
      return { ...d, fine_of: coarse < 0 ? null : coarse };
    }),
  };
}

/** The mode with a channel of `attribute` added at its end. */
// @req FR-178
export function addChannel(mode: Mode, attribute: Attribute): Mode {
  return {
    ...mode,
    channels: [...mode.channels, attribute],
    details: [...detailsOf(mode), { default: 0, fine_of: null, ranges: [] }],
  };
}

/** The mode without its channel at `index`. */
// @req FR-178
export function removeChannel(mode: Mode, index: number): Mode {
  return reorder(
    mode,
    mode.channels.map((_, i) => i).filter((i) => i !== index),
  );
}

/** The mode with its channel at `from` moved to `to`. */
// @req FR-178
export function moveChannel(mode: Mode, from: number, to: number): Mode {
  const order = mode.channels.map((_, i) => i).filter((i) => i !== from);
  order.splice(to, 0, from);
  return reorder(mode, order);
}

/** The mode with its channel at `fine` carrying the fine part of `coarse`. */
// @req FR-178
export function setFine(mode: Mode, fine: number, coarse: number): Mode {
  const details = detailsOf(mode);
  return {
    ...mode,
    channels: mode.channels.map((c, i) => (i === fine ? (mode.channels[coarse] as Attribute) : c)),
    details: details.map((d, i) => (i === fine ? { ...d, fine_of: coarse } : d)),
  };
}

/** The mode with the default value of its channel at `index` set to `value`. */
// @req FR-178
export function setDefault(mode: Mode, index: number, value: number): Mode {
  return {
    ...mode,
    details: detailsOf(mode).map((d, i) => (i === index ? { ...d, default: value } : d)),
  };
}

/** The named value ranges of the `attribute` channel of a mode. */
// @req FR-179
export function rangesOf(
  fixtureType: FixtureType,
  mode: string,
  attribute: Attribute,
): ValueRange[] {
  const found = fixtureType.modes.find((m) => m.name === mode);
  if (!found) return [];
  const details = detailsOf(found);
  const index = found.channels.findIndex((c, i) => c === attribute && details[i]?.fine_of == null);
  return index < 0 ? [] : (details[index]?.ranges ?? []);
}

/** The level in percent that sends a value inside `range`: its middle. */
// @req FR-179
export function rangeLevel(range: ValueRange): number {
  return (((range.low + range.high) / 2) * 100) / 255;
}

/** Whether two fixture types have the same key (ADR-0043). */
function sameKey(a: Named, b: Named): boolean {
  return (
    a.manufacturer === b.manufacturer &&
    a.name === b.name &&
    a.version === b.version &&
    a.changed === b.changed
  );
}

/**
 * Whether the operator may delete the fixture type from the library, while
 * the fixtures of the open project use the types `inUse`.
 */
// @req FR-183
export function canDelete(fixtureType: FixtureType, inUse: FixtureType[]): boolean {
  const own = fixtureType.changed || fixtureType.source.kind !== "Builtin";
  return own && !inUse.some((t) => sameKey(t, fixtureType));
}

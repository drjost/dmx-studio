// Fixture types: listing, describing and editing them (US-080 to US-085).
import type { Attribute } from "../protocol/Attribute";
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

/** How a fixture type is named in a list of `all` listed types. */
export function typeLabel(fixtureType: FixtureType, all: FixtureType[]): string {
  void all;
  return fixtureType.name;
}

/** The text a list of found fixture types shows instead of its rows, if any. */
export function noMatchText(found: FixtureType[]): string | null {
  void found;
  return null;
}

/** The modes of a fixture type to choose from. */
export function modeChoices(fixtureType: FixtureType): ModeChoice[] {
  void fixtureType;
  return [];
}

/** Where a fixture type comes from, and whether it was changed. */
export function sourceText(fixtureType: FixtureType): string {
  void fixtureType;
  return "";
}

/** The mode with a channel of `attribute` added at its end. */
export function addChannel(mode: Mode, attribute: Attribute): Mode {
  void attribute;
  return mode;
}

/** The mode without its channel at `index`. */
export function removeChannel(mode: Mode, index: number): Mode {
  void index;
  return mode;
}

/** The mode with its channel at `from` moved to `to`. */
export function moveChannel(mode: Mode, from: number, to: number): Mode {
  void [from, to];
  return mode;
}

/** The mode with its channel at `fine` carrying the fine part of `coarse`. */
export function setFine(mode: Mode, fine: number, coarse: number): Mode {
  void [fine, coarse];
  return mode;
}

/** The mode with the default value of its channel at `index` set to `value`. */
export function setDefault(mode: Mode, index: number, value: number): Mode {
  void [index, value];
  return mode;
}

/** The named value ranges of the `attribute` channel of a mode. */
export function rangesOf(
  fixtureType: FixtureType,
  mode: string,
  attribute: Attribute,
): ValueRange[] {
  void [fixtureType, mode, attribute];
  return [];
}

/** The level in percent that sends a value inside `range`. */
export function rangeLevel(range: ValueRange): number {
  void range;
  return 0;
}

/**
 * Whether the operator may delete the fixture type from the library, while
 * the fixtures of the open project use the types `inUse`.
 */
export function canDelete(fixtureType: FixtureType, inUse: FixtureType[]): boolean {
  void [fixtureType, inUse];
  return true;
}

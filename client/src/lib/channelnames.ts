// The names by which route and link views show the channels of a fixture.
// Only the text changes: stored and sent values stay the attribute.
import type { Attribute } from "../protocol/Attribute";
import type { State } from "../protocol/State";
import { fixtureAttributes } from "./fixtureattributes";

/**
 * The name of the channel `attribute` of a fixture: for a raw channel
 * (FR-560) the name from the fixture definition, followed by its channel
 * number where another channel of the fixture has that name (FR-714). Any
 * other channel, and a raw one without a name, is shown by its attribute.
 */
// @req FR-714
export function channelName(show: State, fixture: number, attribute: string): string {
  const f = show.fixtures.find((x) => x.id === fixture);
  if (!f || !attribute.startsWith("Raw:")) return attribute;
  const details = show.fixture_types
    .find((t) => t.name === f.type_name)
    ?.modes.find((m) => m.name === f.mode)?.details;
  const nameOf = (a: Attribute, i: number): string =>
    a.startsWith("Raw:") ? details?.[i]?.name?.trim() || a : a;
  const own = f.channels.findIndex((a) => a === attribute);
  const channel = f.channels[own];
  if (channel === undefined) return attribute;
  const name = nameOf(channel, own);
  const taken = f.channels.some((a, i) => a !== channel && nameOf(a, i) === name);
  return taken ? `${name} (${attribute.slice("Raw:".length)})` : name;
}

/** The choices of the "Drives channel" dropdown of a fixture's route. */
// @req FR-357, FR-714
export function routeOptions(show: State, fixture: number): { value: Attribute; label: string }[] {
  const found = show.fixtures.find((f) => f.id === fixture);
  return [...new Set(found ? fixtureAttributes(found) : [])].map((value) => ({
    value,
    label: channelName(show, fixture, value),
  }));
}

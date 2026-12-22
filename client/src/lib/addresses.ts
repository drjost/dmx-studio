// Address mistakes before a fixture is added (US-002).
import type { ClientMessage } from "../protocol/ClientMessage";
import type { State } from "../protocol/State";

/** Channels in a DMX universe. */
export const CHANNELS = 512;

/** What adding a fixture needs: a refusal, a confirmation of overlaps, or nothing. */
export interface AddPlan {
  /** Why the address cannot be used; nothing is sent. */
  error: string | null;
  /** Fixtures the new one would overlap; the message is sent only after the operator confirms. */
  overlaps: string[];
  message: ClientMessage | null;
}

/** The highest start address for a mode of `count` channels. */
// @req FR-003
export function highestStart(count: number): number {
  return CHANNELS - Math.max(count, 1) + 1;
}

/** The names of the fixtures whose channels overlap `count` channels from `address`. */
// @req FR-002
export function overlapping(
  show: State,
  universe: number,
  address: number,
  count: number,
): string[] {
  const last = address + Math.max(count, 1) - 1;
  return show.fixtures
    .filter((f) => f.universe === universe)
    .filter((f) => f.address <= last && address <= f.address + Math.max(f.channels.length, 1) - 1)
    .map((f) => f.name);
}

/** What adding a fixture of `count` channels at `address` in `universe` needs. */
// @req FR-002, FR-003
export function planAdd(
  show: State,
  fixture: { name: string; typeName: string; mode: string; count: number },
  universe: number,
  address: number,
): AddPlan {
  const highest = highestStart(fixture.count);
  if (address < 1 || address > highest) {
    return {
      error: `Address ${address} does not fit ${fixture.count} channel(s); the highest valid start address is ${highest}.`,
      overlaps: [],
      message: null,
    };
  }
  const overlaps = overlapping(show, universe, address, fixture.count);
  const message: ClientMessage = {
    type: "AddFixture",
    name: fixture.name,
    type_name: fixture.typeName,
    mode: fixture.mode,
    universe,
    address,
    ...(overlaps.length > 0 ? { confirmed: true } : {}),
  };
  return { error: null, overlaps, message };
}

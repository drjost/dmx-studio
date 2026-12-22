// Address mistakes before a fixture is added (US-002).
// Stubs for the tests of FR-002 and FR-003; they are implemented after approval.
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
export function highestStart(count: number): number {
  void count;
  return 0;
}

/** The names of the fixtures whose channels overlap `count` channels from `address`. */
export function overlapping(
  show: State,
  universe: number,
  address: number,
  count: number,
): string[] {
  void [show, universe, address, count];
  return [];
}

/** What adding a fixture of `count` channels at `address` in `universe` needs. */
export function planAdd(
  show: State,
  fixture: { name: string; typeName: string; mode: string; count: number },
  universe: number,
  address: number,
): AddPlan {
  void [show, fixture, universe, address];
  return { error: null, overlaps: [], message: null };
}

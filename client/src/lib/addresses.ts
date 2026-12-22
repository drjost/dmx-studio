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
export function highestStart(_count: number): number {
  return 0;
}

/** The names of the fixtures whose channels overlap `count` channels from `address`. */
// @req FR-002
export function overlapping(
  _show: State,
  _universe: number,
  _address: number,
  _count: number,
): string[] {
  return [];
}

/** What adding a fixture of `count` channels at `address` in `universe` needs. */
// @req FR-002, FR-003
export function planAdd(
  _show: State,
  _fixture: { name: string; typeName: string; mode: string; count: number },
  _universe: number,
  _address: number,
): AddPlan {
  return { error: null, overlaps: [], message: null };
}

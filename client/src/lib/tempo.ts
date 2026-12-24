// The one show tempo, tapped in the fixed strip of Live and the masters bar
// (FR-381, Q-237, Q-238): taps only, no audio analysis.
import type { ClientMessage } from "../protocol/ClientMessage";

/** The lowest and highest show tempo in beats per minute. */
export const TEMPO_MIN = 40;
export const TEMPO_MAX = 240;
/** Beats per bar of the show tempo. */
export const BEATS_PER_BAR = 4;
/** A pause between two taps after which a new count starts, in milliseconds. */
const RESET_MS = 2000;
/** How many of the last intervals the tempo averages. */
const INTERVALS = 4;

/** What a tap gives: the new tempo (none after the first tap of a count) and whether it marks beat 1. */
export interface Tap {
  bpm: number | null;
  beatOne: boolean;
}

/** The show tempo limited to 40 to 240 beats per minute. */
// @req FR-381
export function clampTempo(bpm: number): number {
  return Math.min(TEMPO_MAX, Math.max(TEMPO_MIN, bpm));
}

/**
 * A tap counter: each tap at `at` milliseconds gives the mean of the last 4
 * intervals (or of all if fewer) as beats per minute; the first tap of a new
 * count, after a pause of more than 2 seconds, marks beat 1.
 */
// @req FR-381
export function createShowTap(): { tap(at: number): Tap } {
  let taps: number[] = [];
  return {
    tap(at) {
      const last = taps[taps.length - 1];
      if (last !== undefined && at - last > RESET_MS) taps = [];
      taps.push(at);
      taps = taps.slice(-(INTERVALS + 1));
      if (taps.length < 2) return { bpm: null, beatOne: true };
      const first = taps[0] ?? at;
      const seconds = (at - first) / (taps.length - 1) / 1000;
      return { bpm: seconds > 0 ? clampTempo(60 / seconds) : null, beatOne: false };
    },
  };
}

/** The message a tap sends: beat 1 keeps the current tempo; later taps set the new one. */
// @req FR-381
export function tapTempoMessage(tap: Tap, current: number): ClientMessage | null {
  if (tap.bpm === null && !tap.beatOne) return null;
  return {
    type: "SetShowTempo",
    bpm: tap.bpm === null ? clampTempo(current) : Math.round(tap.bpm * 10) / 10,
    beat_one: tap.beatOne,
  };
}

/** The tempo as the strip shows it, e.g. "128 BPM". */
// @req FR-381
export function tempoText(bpm: number | undefined): string {
  return `${Math.round(clampTempo(bpm ?? 120))} BPM`;
}

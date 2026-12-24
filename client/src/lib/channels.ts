// The channel view of a universe (US-028).
import type { ClientMessage } from "../protocol/ClientMessage";

export interface Cell {
  channel: number;
  value: number;
}

export interface Row {
  first: number;
  values: Cell[];
}

/** Splits the values of a universe into rows of `perRow` numbered cells. */
// @req FR-065
export function rows(values: number[], perRow: number): Row[] {
  const result: Row[] = [];
  for (let start = 0; start < values.length; start += perRow) {
    result.push({
      first: start + 1,
      values: values.slice(start, start + perRow).map((value, i) => ({
        channel: start + i + 1,
        value,
      })),
    });
  }
  return result;
}

// @req FR-339
export function setChannelMessage(universe: number, channel: number, value: number): ClientMessage {
  const clamped = Math.min(255, Math.max(0, Math.round(value)));
  return { type: "SetChannel", universe, channel, value: clamped };
}

// @req FR-067
export function releaseChannelMessage(universe: number, channel: number): ClientMessage {
  return { type: "ReleaseChannel", universe, channel };
}

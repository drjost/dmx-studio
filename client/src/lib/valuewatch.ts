// The one watch of live values a device keeps for every display and fader
// stripe on its shown page (ADR-0120). Whatever shows a live value says what
// it needs with `need` and listens with `listen`; the server gets the merged
// query as `WatchValues`, only when it changed, and answers with `Values`.
import type { ClientMessage } from "../protocol/ClientMessage";
import type { ValuesQuery } from "../protocol/ValuesQuery";
import type { ValuesReport } from "../protocol/ValuesReport";

type Send = (message: ClientMessage) => void;

/** `items` once each, in a stable order. */
function unique<T>(items: T[]): T[] {
  const byKey = new Map(items.map((item) => [JSON.stringify(item), item]));
  return [...byKey].sort(([a], [b]) => (a < b ? -1 : 1)).map(([, item]) => item);
}

/** The query for everything in `needs`; null when nothing is needed. */
export function mergeNeeds(needs: ValuesQuery[]): ValuesQuery | null {
  const query = {
    fixtures: unique(needs.flatMap((n) => n.fixtures ?? [])),
    channels: unique(needs.flatMap((n) => n.channels ?? [])),
    group_channels: unique(needs.flatMap((n) => n.group_channels ?? [])),
    outputs: unique(needs.flatMap((n) => n.outputs ?? [])),
    sources: needs.some((n) => n.sources),
  };
  const lists = [query.fixtures, query.channels, query.group_channels, query.outputs];
  return lists.every((list) => list.length === 0) ? null : query;
}

export class ValueWatch {
  private readonly needs = new Set<{ query: ValuesQuery }>();
  private readonly listeners = new Set<(report: ValuesReport) => void>();
  private send: Send | undefined;
  private asked = "null";
  private report: ValuesReport | undefined;
  private waiting = false;

  /** Adds what one display or fader needs; the returned function takes it back. */
  need(send: Send, query: ValuesQuery): () => void {
    const entry = { query };
    this.send = send;
    this.needs.add(entry);
    this.schedule();
    return () => {
      this.needs.delete(entry);
      this.schedule();
    };
  }

  /** Calls `listener` with the last report and every new one until stopped. */
  listen(listener: (report: ValuesReport) => void): () => void {
    this.listeners.add(listener);
    if (this.report) listener(this.report);
    return () => this.listeners.delete(listener);
  }

  receive(report: ValuesReport): void {
    this.report = report;
    for (const listener of this.listeners) listener(report);
  }

  /** A new connection knows nothing of this device, so it asks again. */
  // @req FR-011
  reconnected(): void {
    this.asked = "null";
    this.schedule();
  }

  /** Changes of one update of the page become one message. */
  private schedule(): void {
    if (this.waiting) return;
    this.waiting = true;
    queueMicrotask(() => {
      this.waiting = false;
      const query = mergeNeeds([...this.needs].map((n) => n.query));
      const key = JSON.stringify(query);
      if (key === this.asked) return;
      this.asked = key;
      this.send?.({ type: "WatchValues", query });
    });
  }
}

/** The watch of this device. */
export const valueWatch = new ValueWatch();

// One watch of live values for every display and fader of a page (ADR-0120).
import { describe, expect, it } from "vitest";
import type { ClientMessage } from "../src/protocol/ClientMessage";
import type { ValuesReport } from "../src/protocol/ValuesReport";
import { ValueWatch } from "../src/lib/valuewatch";

const tick = () => Promise.resolve();

function setup() {
  const sent: ClientMessage[] = [];
  const watch = new ValueWatch();
  const send = (m: ClientMessage) => sent.push(m);
  return { watch, send, sent };
}

describe("the value watch", () => {
  // @req FR-1468, NFR-090
  it("asks once for everything the page needs, without doubles", async () => {
    const { watch, send, sent } = setup();

    watch.need(send, { fixtures: [2, 1] });
    watch.need(send, { fixtures: [1], channels: [{ universe: 1, channel: 3 }] });
    await tick();

    expect(sent).toEqual([
      {
        type: "WatchValues",
        query: {
          fixtures: [1, 2],
          channels: [{ universe: 1, channel: 3 }],
          group_channels: [],
          outputs: [],
          sources: false,
        },
      },
    ]);
  });

  // @req FR-1468
  it("sends nothing while the needs stay, and null when none is left", async () => {
    const { watch, send, sent } = setup();
    const first = watch.need(send, { fixtures: [1] });
    await tick();
    const second = watch.need(send, { fixtures: [1] });
    await tick();
    expect(sent).toHaveLength(1);

    first();
    second();
    await tick();

    expect(sent.at(-1)).toEqual({ type: "WatchValues", query: null });
    expect(sent).toHaveLength(2);
  });

  // @req FR-1468, FR-011
  it("asks again after the connection came back", async () => {
    const { watch, send, sent } = setup();
    watch.need(send, { fixtures: [1] });
    await tick();

    watch.reconnected();
    await tick();

    expect(sent).toHaveLength(2);
    expect(sent[1]).toEqual(sent[0]);
  });

  // @req FR-1468
  it("hands each report to its listeners", () => {
    const { watch } = setup();
    const report: ValuesReport = { fixtures: [], channels: [], group_channels: [], outputs: [] };
    const got: (ValuesReport | undefined)[] = [];
    const stop = watch.listen((r) => got.push(r));

    watch.receive(report);
    stop();
    watch.receive(report);

    expect(got).toEqual([report]);
  });
});

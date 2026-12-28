// Bytes to devices in Settings > Performance (FR-1507).
import { flushSync, mount, unmount } from "svelte";
import { describe, expect, it } from "vitest";
import Traffic from "../src/screens/settings/Traffic.svelte";
import type { ClientMessage } from "../src/protocol/ClientMessage";

describe("bytes to devices", () => {
  // @req FR-1507
  it("watches the traffic while it is shown and lists every device", () => {
    const sent: ClientMessage[] = [];
    const view = mount(Traffic, {
      target: document.body,
      props: {
        connected: true,
        send: (m: ClientMessage) => sent.push(m),
        devices: [
          { name: "Desk", own: true, bytes_per_s: 1536, full_states: 2 },
          { name: "Device 2", own: false, bytes_per_s: 90, full_states: 1 },
        ],
      },
    });
    flushSync();

    expect(sent).toEqual([{ type: "WatchTraffic", on: true }]);
    const rows = [...document.querySelectorAll("tbody tr")].map((r) =>
      [...r.querySelectorAll("td, th")].map((c) => c.textContent.trim()),
    );
    expect(rows).toEqual([
      ["Desk (this device)", "1.5 KB/s", "2"],
      ["Device 2", "90 B/s", "1"],
    ]);

    void unmount(view);
    flushSync();
    expect(sent.at(-1)).toEqual({ type: "WatchTraffic", on: false });
  });
});

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { Connection, serverUrl } from "../src/lib/connection";

class FakeSocket {
  static last = new FakeSocket("");
  sent: string[] = [];
  onopen: (() => void) | null = null;
  onmessage: ((event: { data: string }) => void) | null = null;
  onclose: (() => void) | null = null;
  constructor(public url: string) {
    FakeSocket.last = this;
  }
  send(text: string) {
    this.sent.push(text);
  }
  close() {
    this.onclose?.();
  }
}

beforeEach(() => {
  vi.stubGlobal("WebSocket", FakeSocket);
});

afterEach(() => {
  vi.unstubAllGlobals();
});

describe("serverUrl", () => {
  // @req FR-008
  it("uses the address the page came from", () => {
    expect(serverUrl({ protocol: "http:", host: "pi.local:8080" })).toBe("ws://pi.local:8080/ws");
    expect(serverUrl({ protocol: "https:", host: "studio" })).toBe("wss://studio/ws");
  });
});

describe("Connection", () => {
  // @req FR-001, FR-004
  it("passes states and errors from the server to the page", () => {
    const states: unknown[] = [];
    const errors: string[] = [];
    new Connection("ws://x/ws", {
      state: (s) => states.push(s),
      error: (e) => errors.push(e),
      status: () => {},
    });
    const socket = FakeSocket.last;

    socket.onmessage?.({ data: '{"type":"State","state":{"fixture_types":[],"fixtures":[]}}' });
    socket.onmessage?.({ data: '{"type":"Error","message":"no"}' });

    expect(states).toEqual([{ fixture_types: [], fixtures: [] }]);
    expect(errors).toEqual(["no"]);
  });

  // @req US-121, FR-374
  it("passes Signal flow reports to the page", () => {
    const reports: unknown[] = [];
    new Connection("ws://x/ws", {
      state: () => {},
      error: () => {},
      status: () => {},
      flow: (r) => reports.push(r),
    });

    FakeSocket.last.onmessage?.({
      data: '{"type":"Flow","report":{"query":{"Source":{"name":"A"}},"fixtures":[]}}',
    });

    expect(reports).toEqual([{ query: { Source: { name: "A" } }, fixtures: [] }]);
  });

  // @req US-121, FR-715, FR-1023
  it("passes on the connected sources that send nothing, as rows of their channel", () => {
    const reports: unknown[] = [];
    new Connection("ws://x/ws", {
      state: () => {},
      error: () => {},
      status: () => {},
      flow: (r) => reports.push(r),
    });
    const sources = [
      { name: "A", state: "Counts" },
      { name: "B", state: "NotSending" },
    ];
    const fixtures = [{ fixture: 1, name: "Par", channels: [{ attribute: "Red", sources }] }];

    FakeSocket.last.onmessage?.({
      data: JSON.stringify({ type: "Flow", report: { query: null, fixtures } }),
    });

    expect(reports).toMatchObject([{ fixtures: [{ channels: [{ sources }] }] }]);
  });

  // @req US-146, FR-337
  it("passes the live values of a watched universe to the page", () => {
    const reports: unknown[] = [];
    new Connection("ws://x/ws", {
      state: () => {},
      error: () => {},
      status: () => {},
      channels: (r) => reports.push(r),
    });

    FakeSocket.last.onmessage?.({
      data: '{"type":"Channels","report":{"universe":1,"before":[],"output":[],"sources":[]}}',
    });

    expect(reports).toEqual([{ universe: 1, before: [], output: [], sources: [] }]);
  });

  // @req FR-001
  it("sends messages as JSON", () => {
    const connection = new Connection("ws://x/ws", {
      state: () => {},
      error: () => {},
      status: () => {},
    });

    connection.send({ type: "Set", fixtures: [1], attribute: "Intensity", level: 100 });

    expect(FakeSocket.last.sent).toEqual([
      '{"type":"Set","fixtures":[1],"attribute":"Intensity","level":100}',
    ]);
  });
});

describe("connection status", () => {
  // @req US-004, FR-011
  it("shows that the state is outdated when the connection is lost", () => {
    const statuses: string[] = [];
    new Connection("ws://x/ws", {
      state: () => {},
      error: () => {},
      status: (s) => statuses.push(s),
    });
    const socket = FakeSocket.last;

    socket.onopen?.();
    socket.close();

    expect(statuses).toEqual(["connecting", "connected", "outdated"]);
  });

  // @req US-004, FR-011
  it("reconnects and shows the current state without a reload", () => {
    vi.useFakeTimers();
    const statuses: string[] = [];
    const states: unknown[] = [];
    new Connection("ws://x/ws", {
      state: (s) => states.push(s),
      error: () => {},
      status: (s) => statuses.push(s),
    });
    const first = FakeSocket.last;
    first.onopen?.();
    first.close();

    vi.advanceTimersByTime(1000);
    const second = FakeSocket.last;
    second.onopen?.();
    second.onmessage?.({ data: '{"type":"State","state":{"fixture_types":[],"fixtures":[]}}' });

    expect(second).not.toBe(first);
    expect(second.url).toBe("ws://x/ws");
    expect(statuses).toEqual(["connecting", "connected", "outdated", "connected"]);
    expect(states).toHaveLength(1);
    vi.useRealTimers();
  });

  // @req FR-011
  it("keeps trying while the server is unreachable", () => {
    vi.useFakeTimers();
    new Connection("ws://x/ws", { state: () => {}, error: () => {}, status: () => {} });
    const first = FakeSocket.last;
    first.close();
    vi.advanceTimersByTime(1000);
    const second = FakeSocket.last;
    second.close();
    vi.advanceTimersByTime(1000);

    expect(FakeSocket.last).not.toBe(second);
    vi.useRealTimers();
  });
});

describe("master device", () => {
  // @req US-031, FR-072, FR-079
  it("names the device by its device ID after every connect", () => {
    vi.useFakeTimers();
    new Connection("ws://x/ws", { state: () => {}, error: () => {}, status: () => {} }, "3f2a9c");
    const first = FakeSocket.last;
    first.onopen?.();
    first.close();
    vi.advanceTimersByTime(1000);
    const second = FakeSocket.last;
    second.onopen?.();

    const hello = '{"type":"Hello","device_id":"3f2a9c"}';
    expect(first.sent[0]).toBe(hello);
    expect(second.sent[0]).toBe(hello);
    vi.useRealTimers();
  });

  // @req US-031, FR-073, FR-076
  it("passes the master status to the page", () => {
    const statuses: unknown[] = [];
    new Connection("ws://x/ws", {
      state: () => {},
      error: () => {},
      status: () => {},
      master: (s) => statuses.push(s),
    });

    FakeSocket.last.onmessage?.({
      data: '{"type":"Master","master":false,"fallback_in_ms":25000}',
    });

    expect(statuses).toEqual([{ type: "Master", master: false, fallback_in_ms: 25000 }]);
  });
});

describe("ping", () => {
  // @req US-091, FR-210
  it("pings the server every second while connected and stops when the connection is lost", () => {
    vi.useFakeTimers();
    new Connection("ws://x/ws", { state: () => {}, error: () => {}, status: () => {} });
    const socket = FakeSocket.last;
    vi.advanceTimersByTime(3000);
    expect(socket.sent).toEqual([]);

    socket.onopen?.();
    vi.advanceTimersByTime(3000);
    expect(socket.sent).toEqual(Array(3).fill('{"type":"Ping"}'));

    socket.close();
    vi.advanceTimersByTime(500);
    socket.sent = [];
    vi.advanceTimersByTime(3000);
    expect(socket.sent).toEqual([]);
    vi.useRealTimers();
  });
});

/** A worker whose ticks the test sends; browsers do not hold back its timer. */
class FakeWorker {
  static all: FakeWorker[] = [];
  onmessage: (() => void) | null = null;
  posted: unknown[] = [];
  terminated = false;
  constructor() {
    FakeWorker.all.push(this);
  }
  postMessage(message: unknown) {
    this.posted.push(message);
  }
  terminate() {
    this.terminated = true;
  }
}

describe("ping of a browser in the background", () => {
  // @req FR-075, FR-076, FR-210
  it("keeps pinging while the browser holds back the timers of the page", () => {
    // The timers of the page are never advanced, as in a hidden tab.
    vi.useFakeTimers();
    FakeWorker.all = [];
    vi.stubGlobal("Worker", FakeWorker);
    new Connection("ws://x/ws", { state: () => {}, error: () => {}, status: () => {} });
    const socket = FakeSocket.last;
    socket.onopen?.();

    for (const worker of FakeWorker.all) for (let i = 0; i < 3; i++) worker.onmessage?.();

    expect(socket.sent).toEqual(Array(3).fill('{"type":"Ping"}'));
    expect(FakeWorker.all.map((w) => w.posted)).toEqual([[1000]]);
    socket.close();
    expect(FakeWorker.all[0]?.terminated).toBe(true);
    vi.useRealTimers();
  });

  // @req FR-075, FR-210
  it("ticks from its worker at the interval it is given", async () => {
    vi.useFakeTimers();
    const scope = {
      onmessage: null as ((event: { data: number }) => void) | null,
      postMessage: vi.fn(),
    };
    vi.stubGlobal("self", scope);
    await import("../src/lib/ticker.worker");

    scope.onmessage?.({ data: 1000 });
    vi.advanceTimersByTime(3000);

    expect(scope.postMessage).toHaveBeenCalledTimes(3);
    vi.useRealTimers();
  });
});

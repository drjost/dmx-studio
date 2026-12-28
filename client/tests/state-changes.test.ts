// The device side of the state updates (US-851, ADR-0170): it applies the
// numbered changes, notices a gap and asks for the full state.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { applyChanges, type Change } from "../src/lib/changes";
import { Connection, type Status } from "../src/lib/connection";
import cases from "./fixtures/state-changes.json";
import type { State } from "../src/protocol/State";

class FakeSocket {
  static last: FakeSocket;
  sent: string[] = [];
  onopen: (() => void) | null = null;
  onmessage: ((event: { data: string }) => void) | null = null;
  onclose: (() => void) | null = null;
  constructor(
    public url: string,
    public protocol?: string,
  ) {
    FakeSocket.last = this;
  }
  send(text: string) {
    this.sent.push(text);
  }
  close() {
    this.onclose?.();
  }
  get(message: unknown) {
    this.onmessage?.({ data: JSON.stringify(message) });
  }
}

beforeEach(() => {
  vi.useFakeTimers();
  vi.stubGlobal("WebSocket", FakeSocket);
});

afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

function connect() {
  const states: State[] = [];
  const statuses: Status[] = [];
  new Connection("ws://x/ws", {
    state: (s) => states.push(s),
    error: () => {},
    status: (s) => statuses.push(s),
  });
  FakeSocket.last.onopen?.();
  return { socket: FakeSocket.last, states, statuses };
}

const full = (seq: number, grand_master: number, run = 7) => ({
  type: "State",
  run,
  seq,
  state: { grand_master, blackout: false, fixtures: [{ id: 1 }] },
});
const change = (from: number, to: number, changes: Change[], run = 7) => ({
  type: "StateChanges",
  run,
  from,
  to,
  changes,
});
const asked = '{"type":"SendState"}';

describe("state changes", () => {
  // @req FR-1500
  it("asks the server for changes", () => {
    const { socket } = connect();

    expect(socket.protocol).toBe("dmx-changes");
  });

  // @req FR-1500, US-851
  it("hands the page the complete new state", () => {
    const { socket, states } = connect();
    socket.get(full(1, 100));

    socket.get(change(1, 3, [[["grand_master"], 40]]));
    socket.get(change(3, 4, [[["blackout"], true]]));

    expect(states.at(-1)).toEqual({ grand_master: 40, blackout: true, fixtures: [{ id: 1 }] });
    // The state handed out before is not changed, and unchanged parts are kept.
    expect(states[0]?.grand_master).toBe(100);
    expect(states.at(-1)?.fixtures).toBe(states[0]?.fixtures);
    expect(socket.sent).not.toContain(asked);
  });

  // @req FR-1502
  it("discards changes with another base and asks once for the full state", () => {
    const { socket, states } = connect();
    socket.get(full(1, 100));

    socket.get(change(2, 3, [[["grand_master"], 40]]));
    socket.get(change(3, 4, [[["grand_master"], 30]]));

    expect(states).toHaveLength(1);
    expect(socket.sent.filter((m) => m === asked)).toHaveLength(1);

    socket.get(full(4, 30));
    socket.get(change(4, 5, [[["grand_master"], 20]]));
    expect(states.map((s) => s.grand_master)).toEqual([100, 30, 20]);
  });

  // @req FR-1502
  it("asks for the full state when the changes belong to another run", () => {
    const { socket, states } = connect();
    socket.get(full(1, 100));

    socket.get(change(1, 2, [[["grand_master"], 40]], 8));

    expect(states).toHaveLength(1);
    expect(socket.sent).toContain(asked);
  });

  // @req FR-1508
  it("shows the state as outdated when the full state takes more than 2 s", () => {
    const { socket, statuses } = connect();
    socket.get(full(1, 100));
    socket.get(change(2, 3, []));

    vi.advanceTimersByTime(1999);
    expect(statuses.at(-1)).toBe("connected");
    vi.advanceTimersByTime(1);
    expect(statuses.at(-1)).toBe("outdated");

    socket.get(full(3, 100));
    expect(statuses.at(-1)).toBe("connected");
  });

  // @req FR-1508
  it("shows nothing when the full state comes in time", () => {
    const { socket, statuses } = connect();
    socket.get(full(1, 100));
    socket.get(change(2, 3, []));
    socket.get(full(3, 100));

    vi.advanceTimersByTime(5000);

    expect(statuses).toEqual(["connecting", "connected"]);
  });

  // @req FR-1501, FR-1502
  it("applies no change of an earlier connection", () => {
    const { socket, states } = connect();
    socket.get(full(1, 100));
    socket.close();
    vi.advanceTimersByTime(1000);
    const next = FakeSocket.last;
    next.onopen?.();

    next.get(change(1, 2, [[["grand_master"], 40]]));

    expect(states).toHaveLength(1);
    expect(next.sent).toContain(asked);
  });
});

describe("applying changes", () => {
  // @req FR-1500, NFR-132
  it("gives the states the server built the changes from", () => {
    expect(cases.length).toBeGreaterThan(20);
    for (const c of cases) {
      const before = JSON.stringify(c.old);
      expect(applyChanges(c.old, c.changes as Change[])).toEqual(c.new);
      expect(JSON.stringify(c.old)).toBe(before);
    }
  });

  // @req FR-1502
  it("refuses a path that the state does not have", () => {
    expect(applyChanges({ a: [] }, [[["b", "c"], 1]])).toBeUndefined();
    expect(applyChanges({ a: 1 }, [[["a", "c"], 1]])).toBeUndefined();
  });
});

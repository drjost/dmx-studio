// A device sends control moves at most once per DMX frame period (FR-1505).
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { Connection } from "../src/lib/connection";
import type { ClientMessage } from "../src/protocol/ClientMessage";

class FakeSocket {
  static last: FakeSocket;
  sent: ClientMessage[] = [];
  onopen: (() => void) | null = null;
  onmessage: ((event: { data: string }) => void) | null = null;
  onclose: (() => void) | null = null;
  constructor(public url: string) {
    FakeSocket.last = this;
  }
  send(text: string) {
    this.sent.push(JSON.parse(text) as ClientMessage);
  }
  close() {
    this.onclose?.();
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

function connect(frameRate?: number) {
  const connection = new Connection("ws://x/ws", {
    state: () => {},
    error: () => {},
    status: () => {},
  });
  const socket = FakeSocket.last;
  if (frameRate !== undefined)
    socket.onmessage?.({
      data: JSON.stringify({ type: "State", run: 1, seq: 1, state: { frame_rate: frameRate } }),
    });
  return { connection, socket };
}

const master = (level: number): ClientMessage => ({ type: "SetGrandMaster", level });
const control = (level: number): ClientMessage => ({
  type: "SetControlLevel",
  control: "A",
  level,
});
const group = (level: number): ClientMessage => ({
  type: "SetGroup",
  group: "G",
  attribute: "Intensity",
  level,
  source: "A",
});
const batch = (...messages: ClientMessage[]): ClientMessage => ({ type: "Batch", messages });

describe("control moves", () => {
  // @req FR-1505
  it("sends the first position at once and then the newest once per frame period", () => {
    const { connection, socket } = connect();

    connection.send(master(10));
    connection.send(master(20));
    connection.send(master(30));
    expect(socket.sent).toEqual([master(10)]);

    vi.advanceTimersByTime(24);
    expect(socket.sent).toEqual([master(10)]);
    vi.advanceTimersByTime(1);
    expect(socket.sent).toEqual([master(10), master(30)]);
    vi.advanceTimersByTime(1000);
    expect(socket.sent).toHaveLength(2);
  });

  // @req FR-1505
  it("sends the messages of one control as one batch", () => {
    const { connection, socket } = connect();
    for (const level of [1, 2, 3]) {
      connection.send(control(level));
      connection.send(group(level));
    }
    expect(socket.sent).toEqual([control(1)]);

    vi.advanceTimersByTime(25);

    expect(socket.sent).toEqual([control(1), batch(control(3), group(3))]);
  });

  // @req FR-1505
  it("follows the frame period of the show", () => {
    const { connection, socket } = connect(20);
    connection.send(master(1));
    connection.send(master(2));

    vi.advanceTimersByTime(49);
    expect(socket.sent).toHaveLength(1);
    vi.advanceTimersByTime(1);
    expect(socket.sent).toHaveLength(2);
  });

  // @req FR-1505
  it.each(["pointerup", "pointercancel", "keyup", "change"])(
    "sends the position on %s",
    (event) => {
      const { connection, socket } = connect();
      connection.send(master(1));
      connection.send(master(2));

      window.dispatchEvent(new Event(event));

      expect(socket.sent).toEqual([master(1), master(2)]);
    },
  );

  // @req FR-1505
  it("sends a waiting batch before any other message, which goes out at once", () => {
    const { connection, socket } = connect();
    const press: ClientMessage = { type: "RecallScene", name: "S" };
    connection.send(master(1));
    connection.send(master(2));

    connection.send(press);
    connection.send(press);

    expect(socket.sent).toEqual([master(1), master(2), press, press]);
  });

  // @req FR-1505
  it("keeps moves of different controls apart", () => {
    const { connection, socket } = connect();
    const set = (fixtures: number[], level: number): ClientMessage => ({
      type: "Set",
      fixtures,
      attribute: "Pan",
      level,
    });
    connection.send(set([1], 1));
    connection.send(set([1], 2));
    connection.send(set([2], 3));
    vi.advanceTimersByTime(25);

    expect(socket.sent).toEqual([set([1], 1), batch(set([1], 2), set([2], 3))]);
  });

  // @req FR-1505
  it("batches a batch of moves and drops nothing of a batch of presses", () => {
    const { connection, socket } = connect();
    const moves = (level: number) => batch(control(level), group(level));
    const presses: ClientMessage = { type: "Batch", messages: [{ type: "StopAll" }] };
    connection.send(moves(1));
    connection.send(moves(2));
    connection.send(moves(3));
    connection.send(presses);

    expect(socket.sent).toEqual([moves(1), moves(3), presses]);
  });
});

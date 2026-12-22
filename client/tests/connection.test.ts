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
    });
    const socket = FakeSocket.last;

    socket.onmessage?.({ data: '{"type":"State","state":{"fixture_types":[],"fixtures":[]}}' });
    socket.onmessage?.({ data: '{"type":"Error","message":"no"}' });

    expect(states).toEqual([{ fixture_types: [], fixtures: [] }]);
    expect(errors).toEqual(["no"]);
  });

  // @req FR-001
  it("sends messages as JSON", () => {
    const connection = new Connection("ws://x/ws", { state: () => {}, error: () => {} });

    connection.send({ type: "Set", fixtures: [1], attribute: "Intensity", level: 100 });

    expect(FakeSocket.last.sent).toEqual([
      '{"type":"Set","fixtures":[1],"attribute":"Intensity","level":100}',
    ]);
  });
});

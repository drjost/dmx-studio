// The WebSocket connection to the server.
import type { ClientMessage } from "../protocol/ClientMessage";
import type { ServerMessage } from "../protocol/ServerMessage";
import type { State } from "../protocol/State";

export interface Handlers {
  state: (state: State) => void;
  error: (message: string) => void;
}

/** The WebSocket address of the server that delivered the page. */
// @req FR-008
export function serverUrl(location: { protocol: string; host: string }): string {
  const scheme = location.protocol === "https:" ? "wss:" : "ws:";
  return `${scheme}//${location.host}/ws`;
}

export class Connection {
  private socket: WebSocket;

  constructor(url: string, handlers: Handlers) {
    this.socket = new WebSocket(url);
    this.socket.onmessage = (event: MessageEvent<string>) => {
      const message = JSON.parse(event.data) as ServerMessage;
      if (message.type === "State") handlers.state(message.state);
      else handlers.error(message.message);
    };
  }

  // @req FR-001, FR-004
  send(message: ClientMessage): void {
    this.socket.send(JSON.stringify(message));
  }
}

// The WebSocket connection to the server.
import type { ClientMessage } from "../protocol/ClientMessage";
import type { ServerMessage } from "../protocol/ServerMessage";
import type { State } from "../protocol/State";
import type { MasterStatus } from "./master";

/** connecting: first attempt; connected: state is current; outdated: connection lost. */
export type Status = "connecting" | "connected" | "outdated";

/** The project list, the active project and the switch fade time. */
export type ProjectList = Extract<ServerMessage, { type: "Projects" }>;

export interface Handlers {
  state: (state: State) => void;
  error: (message: string) => void;
  status: (status: Status) => void;
  projects?: (list: ProjectList) => void;
  master?: (status: MasterStatus) => void;
}

/** Time between two attempts to reach the server. */
export const RETRY_MS = 1000;

/** The WebSocket address of the server that delivered the page. */
// @req FR-008
export function serverUrl(location: { protocol: string; host: string }): string {
  const scheme = location.protocol === "https:" ? "wss:" : "ws:";
  return `${scheme}//${location.host}/ws`;
}

export class Connection {
  private socket!: WebSocket;
  private status: Status = "connecting";

  constructor(
    private readonly url: string,
    private readonly handlers: Handlers,
    /** The device ID this device names itself with after each connect. */
    readonly deviceId?: string,
  ) {
    handlers.status("connecting");
    this.open();
  }

  // @req FR-011
  private open(): void {
    const socket = new WebSocket(this.url);
    this.socket = socket;
    socket.onopen = () => this.setStatus("connected");
    socket.onmessage = (event: MessageEvent<string>) => {
      const message = JSON.parse(event.data) as ServerMessage;
      if (message.type === "State") this.handlers.state(message.state);
      else if (message.type === "Error") this.handlers.error(message.message);
      else if (message.type === "Projects") this.handlers.projects?.(message);
    };
    socket.onclose = () => {
      if (this.status === "connected") this.setStatus("outdated");
      setTimeout(() => this.open(), RETRY_MS);
    };
  }

  private setStatus(status: Status): void {
    this.status = status;
    this.handlers.status(status);
  }

  // @req FR-001, FR-004
  send(message: ClientMessage): void {
    this.socket.send(JSON.stringify(message));
  }
}

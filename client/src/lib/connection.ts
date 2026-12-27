// The WebSocket connection to the server.
import type { ClientMessage } from "../protocol/ClientMessage";
import type { EffectPreviewReport } from "../protocol/EffectPreviewReport";
import type { ChannelsReport } from "../protocol/ChannelsReport";
import type { FlowChannel } from "../protocol/FlowChannel";
import type { FlowReport } from "../protocol/FlowReport";
import type { FlowSource } from "../protocol/FlowSource";
import type { NetworkStatus } from "../protocol/NetworkStatus";
import type { NodeList } from "../protocol/NodeList";
import type { ServerMessage } from "../protocol/ServerMessage";
import type { State } from "../protocol/State";
import type { ValuesReport } from "../protocol/ValuesReport";
import type { MasterStatus } from "./master";

/**
 * The report with the sources that give a value only. The report lists every
 * connected source (FR-1023); today's views find those that send nothing in
 * the show themselves (FR-715).
 */
// @req FR-715, FR-1023
export function sendingSources(report: FlowReport): FlowReport {
  return {
    ...report,
    fixtures: report.fixtures.map((f) => ({
      ...f,
      channels: f.channels.map((c) => ({
        ...c,
        sources: c.sources.filter((s) => s.state !== "NotSending"),
        connected: c.sources,
      })),
    })),
  };
}

/** Every source of a channel of a report, also those that send nothing. */
// @req FR-1027
export function connectedSources(channel: FlowChannel): FlowSource[] {
  return (channel as FlowChannel & { connected?: FlowSource[] }).connected ?? channel.sources;
}

/** connecting: first attempt; connected: state is current; outdated: connection lost. */
export type Status = "connecting" | "connected" | "outdated";

/** The project list, the active project and the switch fade time. */
export type ProjectList = Extract<ServerMessage, { type: "Projects" }>;

/** An answer of the fixture library, for this device only (ADR-0045). */
export type LibraryAnswer = Extract<
  ServerMessage,
  { type: "LibraryList" | "OpenedFixtureType" | "Manufacturers" }
>;

export interface Handlers {
  state: (state: State) => void;
  error: (message: string) => void;
  status: (status: Status) => void;
  projects?: (list: ProjectList) => void;
  master?: (status: MasterStatus) => void;
  library?: (answer: LibraryAnswer) => void;
  /** A Signal flow report of what this device watches (FR-374). */
  flow?: (report: FlowReport) => void;
  /** The live values of the universe this device watches (FR-337). */
  channels?: (report: ChannelsReport) => void;
  /** The values this device watches for its Live page (ADR-0120). */
  values?: (report: ValuesReport) => void;
  /** A frame of the effect test run this device watches (FR-999). */
  effectPreview?: (report: EffectPreviewReport) => void;
  /** The watched definition was renamed, or deleted (`to` is null). */
  effectPreviewMoved?: (from: string, to: string | null) => void;
  /** The definitions of the shared effect library (FR-821). */
  effectLibrary?: (names: string[]) => void;
  /** The node list, on every change (FR-085 to FR-090). */
  nodes?: (list: NodeList) => void;
  /** The network settings, on every change (FR-045, FR-046). */
  network?: (status: NetworkStatus) => void;
}

/** Time between two attempts to reach the server. */
export const RETRY_MS = 1000;

/** Time between two pings that tell the server the device is still there. */
export const PING_MS = 1000;

/** The WebSocket address of the server that delivered the page. */
// @req FR-008
export function serverUrl(location: { protocol: string; host: string }): string {
  const scheme = location.protocol === "https:" ? "wss:" : "ws:";
  return `${scheme}//${location.host}/ws`;
}

export class Connection {
  private socket!: WebSocket;
  private status: Status = "connecting";
  private pings: ReturnType<typeof setInterval> | undefined;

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
    socket.onopen = () => {
      this.setStatus("connected");
      // @req FR-072, FR-079
      if (this.deviceId !== undefined) {
        socket.send(JSON.stringify({ type: "Hello", device_id: this.deviceId }));
      }
      // @req FR-210
      // The server ends this device's flashes after 5 s without a ping (Q-196).
      clearInterval(this.pings);
      this.pings = setInterval(() => socket.send(JSON.stringify({ type: "Ping" })), PING_MS);
    };
    socket.onmessage = (event: MessageEvent<string>) => {
      const message = JSON.parse(event.data) as ServerMessage;
      if (message.type === "State") this.handlers.state(message.state);
      else if (message.type === "Error") this.handlers.error(message.message);
      else if (message.type === "Projects") this.handlers.projects?.(message);
      else if (message.type === "Flow") this.handlers.flow?.(sendingSources(message.report));
      else if (message.type === "Channels") this.handlers.channels?.(message.report);
      // @req FR-902
      else if (message.type === "Values") this.handlers.values?.(message.report);
      // @req FR-999
      else if (message.type === "EffectPreview") this.handlers.effectPreview?.(message.report);
      else if (message.type === "EffectPreviewMoved")
        this.handlers.effectPreviewMoved?.(message.from, message.to);
      else if (message.type === "EffectLibrary") this.handlers.effectLibrary?.(message.names);
      // @req FR-085, FR-087, FR-088, FR-090
      else if (message.type === "Nodes") this.handlers.nodes?.(message.nodes);
      // @req FR-045, FR-046
      else if (message.type === "Network") this.handlers.network?.(message.status);
      // @req FR-073, FR-076
      else if (message.type === "Master") this.handlers.master?.(message);
      else if (
        message.type === "LibraryList" ||
        message.type === "OpenedFixtureType" ||
        message.type === "Manufacturers"
      )
        this.handlers.library?.(message);
    };
    socket.onclose = () => {
      clearInterval(this.pings);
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

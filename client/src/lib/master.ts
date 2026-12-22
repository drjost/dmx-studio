// The master device, the master timeout and the fallback look of the DMX
// nodes (US-031, US-032, US-033).
import type { ClientMessage } from "../protocol/ClientMessage";
import type { ServerMessage } from "../protocol/ServerMessage";

/** The master role as this device sees it. */
export type MasterStatus = Extract<ServerMessage, { type: "Master" }>;

/** Key under which the browser keeps the device ID (ADR-0025). */
export const DEVICE_ID_KEY = "dmx-studio-device-id";

/** The device ID kept in `storage`; a new one from `random` the first time. */
export function deviceId(
  storage: Pick<Storage, "getItem" | "setItem">,
  random: () => string,
): string {
  void [storage, random];
  return "";
}

/** What the device shows about its master role. */
export interface MasterView {
  /** Whether this device is the master device, in words. */
  label: string;
  /** The message that makes this device the master device, if it is not. */
  takeOver: ClientMessage | null;
  /** A notice when this device has just lost the master role. */
  notice: string | null;
}

export function masterView(status: MasterStatus, previous: MasterStatus | null): MasterView {
  void [status, previous];
  return { label: "", takeOver: null, notice: null };
}

/** The time left until the fallback look, `elapsedMs` after the status came. */
export function countdownText(status: MasterStatus, elapsedMs: number): string | null {
  void [status, elapsedMs];
  return null;
}

/** The master timeout as the settings show it. */
export function masterTimeoutLabel(seconds: number | null): string {
  void [seconds];
  return "";
}

/** The message that sets the master timeout, or why the value is refused. */
export function masterTimeoutMessage(
  seconds: number | null,
): { message: ClientMessage } | { error: string } {
  void [seconds];
  return { error: "" };
}

/** The message that starts or ends preparing the DMX nodes, or why not. */
export function prepareNodesMessage(
  fallback: string | null,
  active: boolean,
): { message: ClientMessage } | { error: string } {
  void [fallback, active];
  return { error: "" };
}

/** The part of the Screen Wake Lock API that keeps the screen on. */
export interface WakeLock {
  request(type: "screen"): Promise<{ release(): Promise<void> }>;
}

/** Keeps the screen on while this device is the master device and visible. */
export class ScreenKeeper {
  constructor(readonly wakeLock: WakeLock | undefined) {}

  async update(master: boolean, visible: boolean): Promise<void> {
    void [master, visible];
  }
}

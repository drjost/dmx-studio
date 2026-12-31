// The master device, the master timeout and the fallback look of the DMX
// nodes (US-031, US-032, US-033).
import type { ClientMessage } from "../protocol/ClientMessage";
import type { ServerMessage } from "../protocol/ServerMessage";

/** The master role as this device sees it. */
export type MasterStatus = Extract<ServerMessage, { type: "Master" }>;

/** Key under which the browser keeps the device ID (ADR-0025). */
export const DEVICE_ID_KEY = "dmx-studio-device-id";

/** The device ID kept in `storage`; a new one from `random` the first time. */
// @req FR-079
export function deviceId(
  storage: Pick<Storage, "getItem" | "setItem">,
  random: () => string,
): string {
  const kept = storage.getItem(DEVICE_ID_KEY);
  if (kept) return kept;
  const id = random();
  storage.setItem(DEVICE_ID_KEY, id);
  return id;
}

/**
 * A new random device ID (ADR-0025). Browsers offer `crypto.randomUUID` only
 * on HTTPS and localhost; a device that opens the server by its address over
 * plain HTTP builds the same kind of ID from `crypto.getRandomValues`.
 */
// @req FR-079
export function randomDeviceId(
  crypto: Pick<Crypto, "getRandomValues"> & { randomUUID?: () => string } = globalThis.crypto,
): string {
  if (typeof crypto.randomUUID === "function") return crypto.randomUUID();
  const bytes = crypto.getRandomValues(new Uint8Array(16));
  bytes[6] = ((bytes[6] ?? 0) & 0x0f) | 0x40; // version 4
  bytes[8] = ((bytes[8] ?? 0) & 0x3f) | 0x80; // variant 10
  const hex = Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");
  return `${hex.slice(0, 8)}-${hex.slice(8, 12)}-${hex.slice(12, 16)}-${hex.slice(16, 20)}-${hex.slice(20)}`;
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

// @req FR-073, FR-074
export function masterView(status: MasterStatus, previous: MasterStatus | null): MasterView {
  if (status.master) {
    return { label: "This device is the master device", takeOver: null, notice: null };
  }
  return {
    label: "This device is not the master device",
    takeOver: { type: "TakeMaster" },
    notice: previous?.master ? "This device lost the master role to another device." : null,
  };
}

/** The seconds left until the fallback look, `elapsedMs` after the status came. */
export function secondsLeft(status: MasterStatus, elapsedMs: number): number | null {
  if (status.fallback_in_ms === null) return null;
  return Math.max(0, Math.ceil((status.fallback_in_ms - elapsedMs) / 1000));
}

/** The time left until the fallback look, `elapsedMs` after the status came. */
// @req FR-076
export function countdownText(status: MasterStatus, elapsedMs: number): string | null {
  const left = secondsLeft(status, elapsedMs);
  return left === null ? null : countdownLine(left);
}

/** What says that the fallback look comes in `seconds`. */
export function countdownLine(seconds: number): string {
  return `Master device lost: fallback look in ${seconds} s`;
}

/** The shortest and the longest master timeout in seconds (FR-078). */
export const MASTER_TIMEOUT_MIN_S = 5;
export const MASTER_TIMEOUT_MAX_S = 600;

/** The master timeout as the settings show it. */
// @req FR-078, FR-082
export function masterTimeoutLabel(seconds: number | null): string {
  if (seconds === null) return "Off";
  const minutes = Math.floor(seconds / 60);
  const rest = seconds % 60;
  if (minutes === 0) return `${rest} s`;
  return rest === 0 ? `${minutes} min` : `${minutes} min ${rest} s`;
}

/** The message that sets the master timeout, or why the value is refused. */
// @req FR-078
export function masterTimeoutMessage(
  seconds: number | null,
): { message: ClientMessage } | { error: string } {
  if (
    seconds !== null &&
    (!Number.isInteger(seconds) || seconds < MASTER_TIMEOUT_MIN_S || seconds > MASTER_TIMEOUT_MAX_S)
  ) {
    return { error: "The master timeout must be from 5 seconds to 10 minutes, or off." };
  }
  return { message: { type: "SetMasterTimeout", timeout_s: seconds } };
}

/** The message that starts or ends preparing the DMX nodes, or why not. */
// @req FR-081
export function prepareNodesMessage(
  fallback: string | null,
  active: boolean,
): { message: ClientMessage } | { error: string } {
  if (active && fallback === null) {
    return { error: "A fallback look has to be chosen first." };
  }
  return { message: { type: "PrepareNodes", active } };
}

/** The part of the Screen Wake Lock API that keeps the screen on. */
export interface WakeLock {
  request(type: "screen"): Promise<{ release(): Promise<void> }>;
}

/** Keeps the screen on while this device is the master device and visible. */
// @req FR-092
export class ScreenKeeper {
  private sentinel: { release(): Promise<void> } | null = null;

  constructor(readonly wakeLock: WakeLock | undefined) {}

  async update(master: boolean, visible: boolean): Promise<void> {
    if (master && visible) {
      if (this.sentinel || !this.wakeLock) return;
      try {
        this.sentinel = await this.wakeLock.request("screen");
      } catch {
        // The browser may refuse, for example on low battery.
        this.sentinel = null;
      }
      return;
    }
    const sentinel = this.sentinel;
    this.sentinel = null;
    // A hidden page loses its lock anyway; it is asked again when visible.
    if (sentinel && !master) await sentinel.release().catch(() => undefined);
  }
}

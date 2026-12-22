// How Art-Net universes and their targets are shown (US-054).
/* eslint-disable @typescript-eslint/no-unused-vars -- stubs until US-054 is implemented */

/** A network interface of the server with its IPv4 address and prefix length. */
export interface NetworkInterface {
  name: string;
  address: string;
  prefix: number;
}

/** The Port-Address counted from 0 with net:sub-net:universe, e.g. "257 (1:0:1)". */
export function artNetLabel(_portAddress: number): string {
  throw new Error("not implemented yet");
}

/** What nodes that count from 1 show for the Port-Address. */
export function oneBasedHint(_portAddress: number): string {
  throw new Error("not implemented yet");
}

/** A warning if `target` is not in the network of `network`, otherwise `null`. */
export function subnetWarning(
  _universe: number,
  _target: string,
  _network: NetworkInterface,
): string | null {
  throw new Error("not implemented yet");
}

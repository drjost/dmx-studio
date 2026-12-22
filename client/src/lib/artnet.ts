// How Art-Net universes and their targets are shown (US-054).

/** A network interface of the server with its IPv4 address and prefix length. */
export interface NetworkInterface {
  name: string;
  address: string;
  prefix: number;
}

/** The Port-Address counted from 0 with net:sub-net:universe, e.g. "257 (1:0:1)". */
// @req FR-134
export function artNetLabel(portAddress: number): string {
  const net = (portAddress >> 8) & 0x7f;
  const subNet = (portAddress >> 4) & 0x0f;
  const universe = portAddress & 0x0f;
  return `${portAddress} (${net}:${subNet}:${universe})`;
}

/** What nodes that count from 1 show for the Port-Address. */
// @req FR-134
export function oneBasedHint(portAddress: number): string {
  return `nodes that count from 1 show it as universe ${portAddress + 1}`;
}

/** The IPv4 address as a 32-bit number, or `null` if it is none. */
function ipv4(text: string): number | null {
  const parts = (text.split(":")[0] ?? "").trim().split(".");
  if (parts.length !== 4) return null;
  let value = 0;
  for (const part of parts) {
    if (!/^\d{1,3}$/.test(part) || Number(part) > 255) return null;
    value = value * 256 + Number(part);
  }
  return value;
}

/** A warning if `target` is not in the network of `network`, otherwise `null`. */
// @req FR-135
export function subnetWarning(
  universe: number,
  target: string,
  network: NetworkInterface,
): string | null {
  const to = ipv4(target);
  const own = ipv4(network.address);
  if (to === null || own === null) return null;
  const size = 2 ** (32 - network.prefix);
  if (Math.floor(to / size) === Math.floor(own / size)) return null;
  return `universe ${universe} goes to ${target}, which is outside the network of ${network.name} (${network.address}/${network.prefix}); nodes there will not receive it`;
}

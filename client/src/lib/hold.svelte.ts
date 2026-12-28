// The control the operator moves follows the operator, not the echoes of its
// earlier positions (FR-1506, ADR-0170).

/** How long after release the server's position is waited for. */
export const HOLD_MS = 1000;
/** The server's position counts as confirmed when it stays for this long. */
const CONFIRM_MS = 200;
const POLL_MS = 50;

interface Held {
  server: () => number | undefined;
  released: ReturnType<typeof setInterval> | undefined;
}

/** Ends the moves of every control on this device. */
const releases = new Set<() => void>();

/** Called when the operator lets go; also sends what waits to be sent. */
function release(): void {
  for (const end of [...releases]) end();
}

if (typeof window !== "undefined") {
  for (const event of ["pointerup", "pointercancel", "keyup", "change"])
    window.addEventListener(event, release);
}

/** The held positions of the controls of one component. */
// @req FR-1506
export function createHold() {
  const positions: Record<string, number> = $state({});
  const held = new Map<string, Held>();

  function drop(key: string): void {
    clearInterval(held.get(key)?.released);
    held.delete(key);
    Reflect.deleteProperty(positions, key);
    if (held.size === 0) releases.delete(end);
  }

  /** The operator let go: wait for the server, at most `HOLD_MS`. */
  function end(): void {
    for (const [key, entry] of held) {
      if (entry.released !== undefined) continue;
      let waited = 0;
      let same = 0;
      entry.released = setInterval(() => {
        waited += POLL_MS;
        const now = entry.server();
        const mine = positions[key];
        same = now !== undefined && mine !== undefined && Math.abs(now - mine) < 0.5 ? same : -1;
        same += 1;
        if (same * POLL_MS >= CONFIRM_MS || waited >= HOLD_MS) drop(key);
      }, POLL_MS);
    }
  }

  return {
    /** The operator set `value`; `server` reads what the server says. */
    move(key: string, value: number, server: () => number | undefined): void {
      clearInterval(held.get(key)?.released);
      held.set(key, { server, released: undefined });
      positions[key] = value;
      releases.add(end);
    },
    /** What the control shows: the held position, else the server's. */
    show<T extends number | undefined>(key: string, server: T): number | T {
      return positions[key] ?? server;
    },
  };
}

// Durations as the server sends them.

/** A time in seconds as the server sends durations. */
export function duration(seconds: number): { secs: number; nanos: number } {
  const total = Math.max(0, Number.isFinite(seconds) ? seconds : 0);
  let secs = Math.floor(total);
  let nanos = Math.round((total - secs) * 1e9);
  if (nanos >= 1e9) {
    secs += 1;
    nanos = 0;
  }
  return { secs, nanos };
}

/** A duration of the server in seconds. */
export function seconds(value: { secs: number; nanos: number }): number {
  return value.secs + value.nanos / 1e9;
}

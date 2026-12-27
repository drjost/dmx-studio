// A context of the shell that changes as the shell's does: a new object on
// every change.
import type { ScreenContext } from "../../src/screens/context";

export function liveShell(first: ScreenContext): {
  get: () => ScreenContext;
  change: (patch: Partial<ScreenContext>) => void;
} {
  let ctx = $state.raw(first);
  return { get: () => ctx, change: (patch) => (ctx = { ...ctx, ...patch }) };
}

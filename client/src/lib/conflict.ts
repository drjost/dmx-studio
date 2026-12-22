// Keeping the operator's input when another device changes the same setting (US-050).
import type { ClientMessage } from "../protocol/ClientMessage";
import type { RouteSetting } from "../protocol/RouteSetting";
import type { UniverseState } from "../protocol/UniverseState";
import { assignMessage, formFor, type RouteForm } from "./settings";

/** The universe sheet while it is open. */
export interface UniverseEdit {
  universe: number;
  /** The route the sheet was opened with, or last took over. */
  base: RouteSetting | null;
  /** What the operator has entered. */
  form: RouteForm;
  /** The route another device set meanwhile, while the operator has not decided. */
  theirs: RouteSetting | null;
}

function same(a: RouteSetting | null, b: RouteSetting | null): boolean {
  return JSON.stringify(a) === JSON.stringify(b);
}

// @req FR-068
export function openUniverse(universe: number, route: RouteSetting | null): UniverseEdit {
  return { universe, base: route, form: formFor(universe, route), theirs: null };
}

/** The sheet after a new state arrived: the input stays, a change of this universe is noted. */
// @req FR-068
export function onState(edit: UniverseEdit, universes: UniverseState[]): UniverseEdit {
  const now = universes.find((u) => u.universe === edit.universe)?.route ?? null;
  if (same(now, edit.base)) {
    return { ...edit, theirs: null };
  }
  return { ...edit, theirs: now };
}

/** "Use their values": the sheet shows the other device's values, the input is gone. */
// @req FR-068
export function useTheirs(edit: UniverseEdit): UniverseEdit {
  return openUniverse(edit.universe, edit.theirs);
}

/** "Keep mine": the notice closes, the input stays. */
// @req FR-068
export function keepMine(edit: UniverseEdit): UniverseEdit {
  return { ...edit, base: edit.theirs ?? edit.base, theirs: null };
}

/** Apply: the message that sets the operator's input for every device. */
// @req FR-068
export function applyUniverse(edit: UniverseEdit): ClientMessage {
  return assignMessage(edit.universe, edit.form);
}

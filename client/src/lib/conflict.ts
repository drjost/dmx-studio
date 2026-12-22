// Keeping the operator's input when another device changes the same setting (US-050).
/* eslint-disable @typescript-eslint/no-unused-vars -- stubs until US-050 is implemented */
import type { ClientMessage } from "../protocol/ClientMessage";
import type { RouteSetting } from "../protocol/RouteSetting";
import type { UniverseState } from "../protocol/UniverseState";
import type { RouteForm } from "./settings";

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

export function openUniverse(_universe: number, _route: RouteSetting | null): UniverseEdit {
  throw new Error("not implemented yet");
}

/** The sheet after a new state arrived: the input stays, a change of this universe is noted. */
export function onState(_edit: UniverseEdit, _universes: UniverseState[]): UniverseEdit {
  throw new Error("not implemented yet");
}

/** "Use their values": the sheet shows the other device's values, the input is gone. */
export function useTheirs(_edit: UniverseEdit): UniverseEdit {
  throw new Error("not implemented yet");
}

/** "Keep mine": the notice closes, the input stays. */
export function keepMine(_edit: UniverseEdit): UniverseEdit {
  throw new Error("not implemented yet");
}

/** Apply: the message that sets the operator's input for every device. */
export function applyUniverse(_edit: UniverseEdit): ClientMessage {
  throw new Error("not implemented yet");
}

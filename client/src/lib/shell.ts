// The shell of the client: areas, tabs and the safety bar (ADR-0040).
/* eslint-disable @typescript-eslint/no-unused-vars -- stubs until the shell is implemented */
import type { ClientMessage } from "../protocol/ClientMessage";
import type { State } from "../protocol/State";

export type Area = "Play" | "Programme" | "Patch" | "Setup";

/** The areas of the shell in the order of the tabs. */
export const AREAS: Area[] = [];

/** Where the tabs are: at the bottom when upright, in a rail on the left when sideways. */
export function tabPlacement(_width: number, _height: number): "bottom" | "rail" {
  throw new Error("not implemented yet");
}

export interface Notice {
  kind: "blackout" | "freeze" | "output";
  text: string;
}

/** The notices under the top bar, most urgent first. */
export function notices(_state: State): Notice[] {
  throw new Error("not implemented yet");
}

/** The message of the Blackout button: activates or releases blackout. */
export function blackoutMessage(_state: State): ClientMessage {
  throw new Error("not implemented yet");
}

/** The message of the Freeze button: activates or releases freeze. */
export function freezeMessage(_state: State): ClientMessage {
  throw new Error("not implemented yet");
}

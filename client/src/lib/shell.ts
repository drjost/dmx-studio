// The shell of the client: areas, tabs and the safety bar (ADR-0040).
import type { ClientMessage } from "../protocol/ClientMessage";
import type { State } from "../protocol/State";

export type Area = "Play" | "Programme" | "Patch" | "Setup";

/** The areas of the shell in the order of the tabs. */
export const AREAS: Area[] = ["Play", "Programme", "Patch", "Setup"];

/** Where the tabs are: at the bottom when upright, in a rail on the left when sideways. */
// @req NFR-012
export function tabPlacement(width: number, height: number): "bottom" | "rail" {
  return width > height ? "rail" : "bottom";
}

export interface Notice {
  kind: "fallback" | "preparing" | "blackout" | "freeze" | "output" | "grandmaster";
  text: string;
}

/** The notices under the top bar, most urgent first. */
// @req FR-026, FR-028, FR-136, FR-203
export function notices(state: State): Notice[] {
  const list: Notice[] = [];
  // @req FR-077
  if (state.fallback_active) {
    list.push({
      kind: "fallback",
      text: "Fallback look: the master device was lost. Change a value or recall a scene to end it.",
    });
  }
  // @req FR-081
  if (state.preparing_nodes) {
    list.push({
      kind: "preparing",
      text: "Preparing the DMX nodes: the fallback look is sent. End it in Setup › Master device.",
    });
  }
  if (state.blackout) {
    list.push({
      kind: "blackout",
      text: "Blackout: every light is dark. Tap Blackout again to restore.",
    });
  }
  if (!state.output_enabled) {
    list.push({
      kind: "output",
      text: "DMX output off: nothing is sent. Switch it on in Setup › Output.",
    });
  }
  if (state.frozen) {
    list.push({
      kind: "freeze",
      text: "Frozen: output held. Changes are applied after Freeze is released.",
    });
  }
  if (state.grand_master < 100) {
    list.push({
      kind: "grandmaster",
      text: `Grand master at ${Math.round(state.grand_master)} %: every light is dimmed.`,
    });
  }
  return list;
}

/** The message of the Blackout button: activates or releases blackout. */
// @req FR-026, FR-027
export function blackoutMessage(state: State): ClientMessage {
  return { type: "SetBlackout", active: !state.blackout };
}

/** The message of the Freeze button: activates or releases freeze. */
// @req FR-028
export function freezeMessage(state: State): ClientMessage {
  return { type: "SetFreeze", active: !state.frozen };
}

/** The message that sets the grand master to `level` percent, kept within 0 to 100. */
// @req FR-202
export function grandMasterMessage(level: number): ClientMessage {
  return { type: "SetGrandMaster", level: Math.min(100, Math.max(0, level)) };
}

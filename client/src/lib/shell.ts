// The shell of the client (ADR-0063): screens, phone and wide layout, tabs,
// masters and notices.
//
// Adding a screen: add its name to `View` (and to `WIDE_SCREENS`,
// `PHONE_TABS` or `MORE_ITEMS` where it is reached), then register its
// component in `client/src/screens/index.ts`. The shell in `App.svelte`
// needs no change.
import { percentText } from "./format";
import type { ClientMessage } from "../protocol/ClientMessage";
import type { State } from "../protocol/State";

/** The screens of the wide navigation, in its order. */
export type Screen = "Setup" | "Live" | "Channels" | "Signal flow" | "Effects";

/** Everything the shell can show: the screens and the views behind the menus. */
export type View = Screen | "Settings" | "Projects";

/** The tabs of the phone layout. */
export type PhoneTab = "Live" | "Channels" | "Setup" | "More";

/** The entries of More on the phone. */
export type MoreItem =
  "Signal flow" | "Effects" | "Page editor" | "Fixture library" | "Projects" | "Settings";

// @req FR-501
export const WIDE_SCREENS: Screen[] = ["Setup", "Live", "Channels", "Signal flow", "Effects"];

// @req FR-500
export const PHONE_TABS: PhoneTab[] = ["Live", "Channels", "Setup", "More"];

// @req FR-511, FR-526, FR-1277
export const MORE_ITEMS: MoreItem[] = [
  "Signal flow",
  "Effects",
  "Page editor",
  "Fixture library",
  "Projects",
  "Settings",
];

/** The menu at the show name in the top bar of the wide layout. */
// @req FR-526
export const SHOW_MENU: View[] = ["Projects", "Settings"];

/** Where the output state in the top bar leads. */
// @req FR-526
export const OUTPUT_TARGET = { view: "Settings", section: "Output" } as const;

/** Width from which the wide layout is shown. */
const WIDE = 1024;
/** Width from which side panels stand beside the workspace. */
const SIDE = 1280;
/** Full output state fits from 1400 px, measured with the master-device crown and up to 128 universes. */
const FULL_OUTPUT_STATE = 1400;

/** The layout for a screen `width` CSS pixels wide, whatever the input device. */
// @req FR-500, FR-501
export function layoutFor(width: number): "phone" | "wide" {
  return width < WIDE ? "phone" : "wide";
}

/**
 * How side panels (library, property panel, macros, Link panel) open: as a
 * bottom sheet on the phone, as a drawer over the workspace below 1280 px,
 * beside the workspace from 1280 px.
 */
// @req FR-502
export function panelMode(width: number): "sheet" | "drawer" | "side" {
  if (width < WIDE) return "sheet";
  return width < SIDE ? "drawer" : "side";
}

/** Where the tabs are: at the bottom when upright, in a rail on the left when sideways. */
// @req NFR-012, FR-552
export function tabPlacement(width: number, height: number): "bottom" | "rail" {
  return width > height ? "rail" : "bottom";
}

export interface Frame {
  layout: "phone" | "wide";
  /** bottom or rail: phone tabs; top: the navigation in the top bar. */
  tabs: "bottom" | "rail" | "top";
  /** bar: above the phone tabs; right: strip on the right edge; top: in the top bar; strip: Live's strip. */
  masters: "bar" | "right" | "top" | "strip";
}

/** Where tabs and masters are for a screen of `width` by `height` showing `view`. */
// @req FR-500, FR-501, FR-503, FR-552, FR-553, FR-1621, NFR-012
export function frame(width: number, height: number, view: View, liveEditing = false): Frame {
  if (layoutFor(width) === "wide") {
    return {
      layout: "wide",
      tabs: "top",
      masters: view === "Live" && !liveEditing ? "strip" : "top",
    };
  }
  const tabs = tabPlacement(width, height);
  return { layout: "phone", tabs, masters: tabs === "rail" ? "right" : "bar" };
}

/** The view a More entry opens; it is shown in the wide layout. */
// @req FR-511
export function moreTarget(item: MoreItem): { view: View; wide: true } {
  const view: View = item === "Page editor" ? "Live" : item === "Fixture library" ? "Setup" : item;
  return { view, wide: true };
}

/** The output state of the top bar, e.g. "Output on · 2 universes". */
// @req FR-553
export function outputState(state: State): string {
  if (!state.output_enabled) return "Output off";
  const sent = state.universes.filter((u) => u.route !== null).length;
  return `Output on · ${sent} ${sent === 1 ? "universe" : "universes"}`;
}

/**
 * The output state of a top bar `width` CSS pixels wide: below 1400 px only
 * "On" with the number of universes, or "Off", so that nothing overlaps.
 */
// @req FR-553
export function outputStateShort(state: State, width: number): string {
  const full = outputState(state);
  if (width >= FULL_OUTPUT_STATE) return full;
  return state.output_enabled
    ? `On · ${state.universes.filter((u) => u.route !== null).length}`
    : "Off";
}

/** The number of running effect instances, shown beside the output state. */
// @req FR-553, FR-991
export function runningCount(state: State): number {
  return state.running_effects?.length ?? 0;
}

/** Stop all of the masters: one stop for the running effect instances. */
// @req FR-503, FR-991
export function stopAllMessages(state: State): ClientMessage[] {
  return runningCount(state) > 0 ? [{ type: "StopAllEffects" }] : [];
}

export interface Notice {
  kind: "fallback" | "preparing" | "blackout" | "freeze" | "output" | "grandmaster" | "load";
  text: string;
}

/** The states of the show for the message bar, most urgent first. */
// @req FR-026, FR-028, FR-136, FR-203, FR-225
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
      text: "Preparing the DMX nodes: the fallback look is sent. End it in Settings › Master device.",
    });
  }
  if (state.blackout) {
    list.push({
      kind: "blackout",
      text: "Blackout: all light is off. Press Blackout again to end it.",
    });
  }
  if (!state.output_enabled) {
    list.push({
      kind: "output",
      text: "DMX output off: nothing is sent. Switch it on in Settings › Output.",
    });
  }
  if (state.frozen) {
    list.push({
      kind: "freeze",
      text: "Freeze: the output is held. Changes take effect when Freeze is switched off.",
    });
  }
  if (state.grand_master < 100) {
    list.push({
      kind: "grandmaster",
      text: `Grand master at ${percentText(state.grand_master)}: every light is dimmed.`,
    });
  }
  // @req FR-225
  if (state.load_messages?.length) {
    list.push({ kind: "load", text: state.load_messages.join(" ") });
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

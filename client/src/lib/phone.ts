// The phone layout as the board Phone draws it (FR-500 to FR-511, ADR-0090):
// header words, tab icons, the More list, the words on control cards and the
// address check of the quick fix. Free of the DOM.
import { addressText } from "./format";
import { writable } from "svelte/store";
import type { Control } from "../protocol/Control";
import type { MixRule } from "../protocol/MixRule";
import type { State } from "../protocol/State";
import type { MoreItem, PhoneTab, View } from "./shell";
import { buttonState, pickerParts } from "./controls";
import { isLinked } from "./livecard";
import { targetsOf } from "./pages";
import { SETTINGS_SECTIONS } from "./phonesettings";

/** The page the Live tab shows; the header reads it as its subtitle. */
export const phoneSubtitle = writable("");

/** The tempo and beat the phone header shows, or none (FR-914). */
export const phoneTempo = writable<{ bpm: number; beat: number; beats: number } | null>(null);

/** The icons of the tab bar (24 x 24 paths of the board Phone). */
export const PHONE_ICONS: Record<PhoneTab, string> = {
  Live: "M4 4h7v7H4zM13 4h7v7h-7zM4 13h7v7H4zM13 13h7v7h-7z",
  Channels: "M6 4v16M12 4v16M18 4v16M4 14h4M10 8h4M16 12h4",
  Setup: "M4 6h16M4 12h16M4 18h10",
  More: "M5 12h.01M12 12h.01M19 12h.01",
};

/**
 * Title and subtitle of the phone header: the tab, and beside it the Live page
 * or the show; for a view opened from More, or a section of Settings, its name
 * as it stands in the list it was opened from.
 */
// @req FR-500, FR-660, FR-1208
export function phoneHeader(
  tab: PhoneTab | View,
  page: string,
  project: string | undefined,
  more?: MoreItem,
  section?: string,
): { title: string; subtitle: string } {
  if (more) {
    const part =
      more === "Settings" ? SETTINGS_SECTIONS.find((s) => s.id === section)?.name : undefined;
    const name = part ?? MORE_LIST.find((m) => m.item === more)?.name ?? more;
    return { title: name, subtitle: project ?? "" };
  }
  return { title: tab, subtitle: tab === "Live" ? page : (project ?? "") };
}

/**
 * Where the back button of the header leads: from a section of Settings to the
 * list of sections, else to the list of More.
 */
// @req FR-1208
export function phoneBack(
  more: MoreItem,
  section: string | undefined,
): { more: MoreItem | undefined; section: undefined } {
  const part = more === "Settings" && SETTINGS_SECTIONS.some((s) => s.id === section);
  return { more: part ? more : undefined, section: undefined };
}

/** The views of More that have a layout of their own for the phone. */
const OWN_LAYOUT: View[] = ["Effects", "Signal flow", "Settings", "Projects"];

/** Whether a view opened from More is drawn in the wide layout. */
// @req FR-511, FR-992, FR-1031, FR-1201
export function drawnWide(more: View | undefined): boolean {
  return more !== undefined && !OWN_LAYOUT.includes(more);
}

/** The output state at the right of the phone header (FR-660). */
// @req FR-660
export function phoneOutputText(outputEnabled: boolean): string {
  return outputEnabled ? "Output on" : "Output off";
}

/** What More lists: the name, a line of words and the view it opens (board Phone). */
export const MORE_LIST: { item: MoreItem; name: string; sub: string }[] = [
  { item: "Signal flow", name: "Signal flow", sub: "Why a channel has its value" },
  { item: "Effects", name: "Effects", sub: "Definitions and their effects" },
  { item: "Connections", name: "Connections", sub: "Every control against every fixture" },
  { item: "Page editor", name: "Page editor", sub: "Arrange controls and links" },
  {
    item: "Fixture library",
    name: "Patch from the library",
    sub: "Add fixtures, modes, group channels",
  },
  { item: "Projects", name: "Projects", sub: "Switch, import and export shows" },
  { item: "Settings", name: "Settings", sub: "Output, network, master device" },
];

/** The line under the name of a button card: what pressing does. */
// @req FR-504
export function buttonSub(control: Control, show: State, held = false): string {
  const first = targetsOf(control)[0];
  // @req FR-846
  if (!first) return isLinked(control, show) ? "switch" : "No target or action";
  const status = buttonState(control, show, held);
  if (status === "Flashing") return "flashing";
  switch (first.type) {
    case "Scene":
      return "scene";
    case "Flash":
      return "hold to flash";
    case "Effect":
      return status === "Running" ? "running" : "effect";
    case "Palette":
      return "colours";
    case "Blackout":
      return "blackout";
    case "Freeze":
      return "freeze";
    default:
      return first.type.toLowerCase();
  }
}

/** Whether the button card shows its button as on. */
export function buttonOn(control: Control, show: State, held = false): boolean {
  const status = buttonState(control, show, held);
  return status === "Active" || status === "Running" || status === "Flashing";
}

/** The words over a position pad, e.g. "pan 55 · tilt 40". */
// @req FR-504
export function padText(x: number, y: number): string {
  return `pan ${Math.round(x)} · tilt ${Math.round(y)}`;
}

/** The range of a fixture as written under its name, e.g. "1.1–8". */
export function channelRange(universe: number, address: number, channels: number): string {
  return addressText(universe, address, address + Math.max(channels, 1) - 1);
}

/** "4 fixtures", "1 fixture". */
export function fixtureCount(n: number): string {
  return `${n} ${n === 1 ? "fixture" : "fixtures"}`;
}

/** The result of checking a start address in the quick fix. */
export interface AddressCheck {
  kind: "ok" | "clash" | "bad";
  /** The words under the field. */
  text: string;
  /** The names of the fixtures that share channels. */
  clashes: string[];
}

/**
 * Whether fixture `id` fits at `address` in `universe`: inside 1 to 512, and
 * free or sharing channels with named fixtures (board Phone).
 */
// @req FR-508
export function checkAddress(
  show: State,
  id: number,
  universe: number,
  address: number,
): AddressCheck {
  const f = show.fixtures.find((x) => x.id === id);
  const n = f ? Math.max(f.channels.length, 1) : 1;
  if (!Number.isInteger(address) || address < 1 || address + n - 1 > 512) {
    return {
      kind: "bad",
      text: `Address 1 to ${513 - n} for this fixture.`,
      clashes: [],
    };
  }
  const clashes = show.fixtures
    .filter(
      (x) =>
        x.id !== id &&
        x.universe === universe &&
        address <= x.address + x.channels.length - 1 &&
        x.address <= address + n - 1,
    )
    .map((x) => x.name);
  if (clashes.length > 0) {
    return {
      kind: "clash",
      text: `Also used by ${clashes.join(", ")}. You will be asked to confirm.`,
      clashes,
    };
  }
  return { kind: "ok", text: `Uses ${address}–${address + n - 1}.`, clashes: [] };
}

/** The reading of a slider value for a function row: whole numbers, 16 bit as they are. */
export function rowValue(value: number): string {
  return String(Math.round(value));
}

/** The rule that decides a channel as the board Phone words it: a name and a hint. */
// @req FR-375, FR-347
export function ruleWords(rule: MixRule): { name: string; hint: string } {
  return {
    ByHand: { name: "BY HAND", hint: "set on this page" },
    Highest: { name: "HTP", hint: "highest value wins" },
    Latest: { name: "LTP", hint: "latest change wins" },
    // @req FR-1035, FR-1036
    Top: { name: "TOP", hint: "highest row wins" },
    Lowest: { name: "LOWEST", hint: "lowest value wins" },
    Add: { name: "ADD", hint: "all values added up" },
    Average: { name: "AVERAGE", hint: "the average of all values" },
    OneSource: { name: "ONE SOURCE", hint: "nothing else sends" },
    Nothing: { name: "NOTHING SENDS", hint: "the channel stays at 0" },
  }[rule];
}

/** The colour of a function row: the colour of its light, amber for intensity, else muted. */
// @req FR-335
export function functionColour(attribute: string | null, light: string | null): string {
  if (attribute === "Intensity") return "var(--warn)";
  return light ?? "var(--muted)";
}

/**
 * The least cells high a control card is on the phone: a palette of six swatches
 * of 44 pixels in two rows needs three, as do the sliders of a mixer (FR-504, NFR-020).
 */
// The sliders under a colour wheel add their 44 pixels in rows of 54.
// @req FR-504, NFR-020, FR-1244
export function cardMinHeight(control: Control): number {
  const palette =
    control.kind === "ColourRow" ||
    control.kind === "ColourGrid" ||
    control.kind === "ColourMixer" ||
    control.kind === "ColourPicker" ||
    (control.kind === "Button" && targetsOf(control)[0]?.type === "Palette");
  const sliders = control.kind === "ColourPicker" ? pickerParts(control).length : 0;
  return (palette ? 3 : 2) + Math.ceil((sliders * 44) / 54);
}

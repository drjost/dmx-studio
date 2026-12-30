// How the Channels screen draws a channel as on the prototype board
// Channels: an icon disc and a colour per function, the tint and glow that
// follow the value, the source under the fader (ADR-0072, ADR-0093). The
// engine mixes; this module only chooses looks and words.
import { addressText as rangeAt } from "./format";
import type { Attribute } from "../protocol/Attribute";
import type { ChannelsReport } from "../protocol/ChannelsReport";
import type { State } from "../protocol/State";
import { shownNameOf } from "./controlname";
import { faderValue, type Fader } from "./channelsview";

const SUN =
  "M12 8a4 4 0 1 0 0 8 4 4 0 0 0 0-8zM12 2v2M12 20v2M2 12h2M20 12h2M4.9 4.9l1.4 1.4M17.7 17.7l1.4 1.4M4.9 19.1l1.4-1.4M17.7 6.3l1.4-1.4";

/** The look of a function: the colour and the icon (a light colour has none but the sun). */
export interface ChannelLook {
  colour: string;
  /** The path of the icon (24 x 24), or `null` for a plain colour disc. */
  icon: string | null;
  /** Whether the function is light: its tint and glow follow the value. */
  light: boolean;
  label: string;
}

// @req FR-335, NFR-043, FR-701, FR-702, FR-703, FR-704, FR-705, FR-706, FR-707, FR-708, FR-709
const LOOKS: Record<string, ChannelLook> = {
  // @req FR-1474
  Intensity: { colour: "var(--attr-intensity)", icon: SUN, light: true, label: "Intensity" },
  Red: { colour: "var(--attr-red)", icon: null, light: true, label: "Red" },
  Green: { colour: "var(--attr-green)", icon: null, light: true, label: "Green" },
  Blue: { colour: "var(--attr-blue)", icon: null, light: true, label: "Blue" },
  White: { colour: "var(--attr-white)", icon: null, light: true, label: "White" },
  Amber: { colour: "var(--attr-amber)", icon: null, light: true, label: "Amber" },
  UV: { colour: "var(--attr-uv)", icon: null, light: true, label: "UV" },
  Lime: { colour: "var(--attr-lime)", icon: null, light: true, label: "Lime" },
  Cyan: { colour: "var(--attr-cyan)", icon: null, light: true, label: "Cyan" },
  Magenta: { colour: "var(--attr-magenta)", icon: null, light: true, label: "Magenta" },
  Yellow: { colour: "var(--attr-yellow)", icon: null, light: true, label: "Yellow" },
  ColorTemperature: {
    colour: "var(--attr-temperature)",
    icon: "M10 4a2 2 0 1 1 4 0v10a4 4 0 1 1-4 0zM12 9v7",
    light: false,
    label: "Colour temperature",
  },
  Shutter: {
    colour: "var(--attr-strobe)",
    icon: "M13 2L4 14h7l-1 8 9-12h-7z",
    light: false,
    label: "Shutter",
  },
  Frost: {
    colour: "var(--label)",
    icon: "M12 2v20M3.3 7l17.4 10M3.3 17L20.7 7",
    light: false,
    label: "Frost",
  },
  Pan: {
    colour: "var(--accent-text)",
    icon: "M3 12h18M7 8l-4 4 4 4M17 8l4 4-4 4",
    light: false,
    label: "Pan",
  },
  Tilt: {
    colour: "var(--accent-text)",
    icon: "M12 3v18M8 7l4-4 4 4M8 17l4 4 4-4",
    light: false,
    label: "Tilt",
  },
  Strobe: {
    colour: "var(--attr-strobe)",
    icon: "M13 2L4 14h7l-1 8 9-12h-7z",
    light: false,
    label: "Strobe",
  },
  Speed: {
    colour: "var(--muted)",
    icon: "M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18zM12 7v5l3 3",
    light: false,
    label: "Speed",
  },
  ColorWheel: {
    colour: "var(--attr-raw)",
    icon: "M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18zM12 3v9M12 12l7.8 4.5M12 12l-7.8 4.5",
    light: false,
    label: "Colour wheel",
  },
  Gobo: {
    colour: "var(--label)",
    icon: "M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18zM12 7.5v.01M8 14v.01M16 14v.01M12 12v.01",
    light: false,
    label: "Gobo",
  },
  GoboRotation: {
    colour: "var(--label)",
    icon: "M20 12a8 8 0 1 1-3-6.2M20 4v5h-5",
    light: false,
    label: "Gobo rotation",
  },
  Prism: { colour: "var(--label)", icon: "M12 3l9 16H3z", light: false, label: "Prism" },
  PrismRotation: {
    colour: "var(--label)",
    icon: "M20 12a8 8 0 1 1-3-6.2M20 4v5h-5M12 8l4 7H8z",
    light: false,
    label: "Prism rotation",
  },
  Focus: {
    colour: "var(--label)",
    icon: "M3 8V3h5M16 3h5v5M21 16v5h-5M8 21H3v-5M12 9a3 3 0 1 0 0 6 3 3 0 0 0 0-6z",
    light: false,
    label: "Focus",
  },
  Zoom: {
    colour: "var(--label)",
    icon: "M3 8V3h5M16 3h5v5M21 16v5h-5M8 21H3v-5",
    light: false,
    label: "Zoom",
  },
  Iris: {
    colour: "var(--label)",
    icon: "M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18zM12 9a3 3 0 1 0 0 6 3 3 0 0 0 0-6z",
    light: false,
    label: "Iris",
  },
  Macro: { colour: "var(--muted)", icon: "M4 6h16M4 12h16M4 18h10", light: false, label: "Macro" },
};

const RAW: ChannelLook = {
  colour: "var(--muted)",
  icon: "M4 6h16M4 12h16M4 18h10",
  light: false,
  label: "Raw",
};

/** The look of a function; a raw channel keeps the name of its fixture file (FR-560). */
// @req FR-335, FR-560
export function channelLook(
  attribute: Attribute | string | null,
  name: string | null,
): ChannelLook {
  if (attribute === null)
    return { colour: "var(--accent-text)", icon: null, light: false, label: "–" };
  if (attribute.startsWith("Raw:")) return { ...RAW, label: name ?? "Raw" };
  return LOOKS[attribute] ?? { ...RAW, label: attribute };
}

/** A colour, such as a CSS variable, at the opacity `alpha`. */
export function fade(colour: string, alpha: number): string {
  return `color-mix(in srgb, ${colour} ${Math.round(alpha * 1000) / 10}%, transparent)`;
}

/** The tint behind a light channel, the disc and the glow of one that is on (FR-335). */
// @req FR-335
export function channelPaint(
  look: ChannelLook,
  fraction: number,
): { tint: string; disc: string; iconColour: string; glow: string } {
  if (!look.light) {
    return {
      tint: "transparent",
      disc: "var(--surface-disc)",
      iconColour: look.colour,
      glow: "none",
    };
  }
  return {
    tint: fade(look.colour, 0.05 + fraction * 0.12),
    disc: look.icon ? "var(--surface-disc)" : fade(look.colour, 0.2 + fraction * 0.8),
    iconColour: fade(look.colour, 0.35 + fraction * 0.65),
    glow:
      fraction > 0.05
        ? `0 0 ${Math.round(6 + fraction * 16)}px ${fade(look.colour, fraction * 0.7)}`
        : "none",
  };
}

/** The label under a fader: "Pan · 16" for a 16-bit fader. */
// @req FR-336
export function faderLabel(look: ChannelLook, fader: Fader): string {
  return look.label + (fader.max === 65535 ? " · 16" : "");
}

/** The address under a fader: "73+74" for a coarse and a fine channel. */
// @req FR-336
export function addressText(fader: Fader): string {
  return fader.addresses.join("+");
}

/** What sends to a channel, worded as under the fader, with the kind that colours it. */
export interface ChannelSourceText {
  text: string;
  kind: "hand" | "effect" | "group" | "scene" | "control" | "none";
}

/** The source of a fader's value (FR-338): by hand, a group channel, an effect, a scene, a control. */
// @req FR-338, FR-396
export function channelSource(
  report: ChannelsReport | undefined,
  fader: Fader,
  byHand: boolean,
  show?: State,
): ChannelSourceText {
  if (byHand) return { text: "By hand", kind: "hand" };
  const source = report?.sources.find((s) => s.address === fader.addresses[0]);
  if (!source) return { text: "", kind: "none" };
  if (source.kind === "ByHand")
    return {
      text: source.group ? `Group ${source.group}` : "By hand",
      kind: source.group ? "group" : "hand",
    };
  // @req FR-1584
  if (source.kind === "GroupFader") {
    return { text: `${source.group} › ${source.channel}`, kind: "group" };
  }
  if (source.kind === "Effect") return { text: source.name, kind: "effect" };
  if (source.kind === "Scene") {
    return { text: `${source.kind} ${source.name}`, kind: "scene" };
  }
  if (source.kind === "Programmer") return { text: source.name, kind: "hand" };
  return { text: shownNameOf(show, source.name), kind: "control" };
}

/** The colour of the source text under a fader. */
// @req FR-1483
export const SOURCE_COLOURS: Record<ChannelSourceText["kind"], string> = {
  hand: "var(--kind-hand)",
  effect: "var(--kind-effect)",
  group: "var(--kind-group-channel)",
  scene: "var(--kind-scene)",
  control: "var(--kind-control)",
  none: "var(--muted)",
};

/** The width of a strip in pixels: 16-bit faders are wider. */
export function stripWidth(fader: Fader): number {
  return fader.max === 65535 ? 72 : 58;
}

/** The value of a fader as a fraction of its range, from live values. */
export function faderFraction(values: number[], fader: Fader): number {
  return faderValue(values, fader) / fader.max;
}

/** The colour swatches of the property panel: name, colour and the red, green and blue levels. */
// @req FR-349
export const SWATCHES: { name: string; hex: string; rgb: [number, number, number] }[] = [
  { name: "Red", hex: "var(--attr-red)", rgb: [255, 0, 0] },
  { name: "Amber", hex: "var(--attr-amber)", rgb: [255, 140, 0] },
  { name: "Green", hex: "var(--attr-green)", rgb: [0, 255, 0] },
  { name: "Cyan", hex: "var(--attr-cyan)", rgb: [0, 200, 255] },
  { name: "Blue", hex: "var(--attr-blue)", rgb: [0, 0, 255] },
  { name: "White", hex: "var(--attr-white)", rgb: [255, 255, 255] },
];

/** The words of a fixture's channel range: "U1 · 73–84" (universe, first, last). */
// @req FR-349
export function addressRange(universe: number, first: number, last: number): string {
  return rangeAt(universe, first, last);
}

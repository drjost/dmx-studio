// How the Channels screen draws a channel as on the prototype board
// Channels: an icon disc and a colour per function, the tint and glow that
// follow the value, the source under the fader (ADR-0072, ADR-0093). The
// engine mixes; this module only chooses looks and words.
import type { Attribute } from "../protocol/Attribute";
import type { ChannelsReport } from "../protocol/ChannelsReport";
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
  Intensity: { colour: "#ffe7a3", icon: SUN, light: true, label: "Dimmer" },
  Red: { colour: "#ff453a", icon: null, light: true, label: "Red" },
  Green: { colour: "#32d74b", icon: null, light: true, label: "Green" },
  Blue: { colour: "#2f8cff", icon: null, light: true, label: "Blue" },
  White: { colour: "#f2f2f7", icon: null, light: true, label: "White" },
  Amber: { colour: "#ff9f0a", icon: null, light: true, label: "Amber" },
  UV: { colour: "#bf5af2", icon: null, light: true, label: "UV" },
  Lime: { colour: "#b5f22e", icon: null, light: true, label: "Lime" },
  Cyan: { colour: "#40c8e0", icon: null, light: true, label: "Cyan" },
  Magenta: { colour: "#e45ad2", icon: null, light: true, label: "Magenta" },
  Yellow: { colour: "#ffd60a", icon: null, light: true, label: "Yellow" },
  ColorTemperature: {
    colour: "#ffc78a",
    icon: "M10 4a2 2 0 1 1 4 0v10a4 4 0 1 1-4 0zM12 9v7",
    light: false,
    label: "Colour temperature",
  },
  Shutter: {
    colour: "#f5f5f5",
    icon: "M13 2L4 14h7l-1 8 9-12h-7z",
    light: false,
    label: "Shutter",
  },
  Frost: {
    colour: "#c4cad3",
    icon: "M12 2v20M3.3 7l17.4 10M3.3 17L20.7 7",
    light: false,
    label: "Frost",
  },
  Pan: {
    colour: "#8ab8ff",
    icon: "M3 12h18M7 8l-4 4 4 4M17 8l4 4-4 4",
    light: false,
    label: "Pan",
  },
  Tilt: {
    colour: "#8ab8ff",
    icon: "M12 3v18M8 7l4-4 4 4M8 17l4 4 4-4",
    light: false,
    label: "Tilt",
  },
  Strobe: { colour: "#f5f5f5", icon: "M13 2L4 14h7l-1 8 9-12h-7z", light: false, label: "Strobe" },
  Speed: {
    colour: "#a0a8b4",
    icon: "M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18zM12 7v5l3 3",
    light: false,
    label: "Speed",
  },
  ColorWheel: {
    colour: "#e0c341",
    icon: "M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18zM12 3v9M12 12l7.8 4.5M12 12l-7.8 4.5",
    light: false,
    label: "Colour wheel",
  },
  Gobo: {
    colour: "#c4cad3",
    icon: "M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18zM12 7.5v.01M8 14v.01M16 14v.01M12 12v.01",
    light: false,
    label: "Gobo",
  },
  GoboRotation: {
    colour: "#c4cad3",
    icon: "M20 12a8 8 0 1 1-3-6.2M20 4v5h-5",
    light: false,
    label: "Gobo rotation",
  },
  Prism: { colour: "#c4cad3", icon: "M12 3l9 16H3z", light: false, label: "Prism" },
  PrismRotation: {
    colour: "#c4cad3",
    icon: "M20 12a8 8 0 1 1-3-6.2M20 4v5h-5M12 8l4 7H8z",
    light: false,
    label: "Prism rotation",
  },
  Focus: {
    colour: "#c4cad3",
    icon: "M3 8V3h5M16 3h5v5M21 16v5h-5M8 21H3v-5M12 9a3 3 0 1 0 0 6 3 3 0 0 0 0-6z",
    light: false,
    label: "Focus",
  },
  Zoom: {
    colour: "#c4cad3",
    icon: "M3 8V3h5M16 3h5v5M21 16v5h-5M8 21H3v-5",
    light: false,
    label: "Zoom",
  },
  Iris: {
    colour: "#c4cad3",
    icon: "M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18zM12 9a3 3 0 1 0 0 6 3 3 0 0 0 0-6z",
    light: false,
    label: "Iris",
  },
  Macro: { colour: "#a0a8b4", icon: "M4 6h16M4 12h16M4 18h10", light: false, label: "Macro" },
};

const RAW: ChannelLook = {
  colour: "#a0a8b4",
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
  if (attribute === null) return { colour: "#8ab8ff", icon: null, light: false, label: "–" };
  if (attribute.startsWith("Raw:")) return { ...RAW, label: name ?? "Raw" };
  return LOOKS[attribute] ?? { ...RAW, label: attribute };
}

/** `#rrggbb` as `rgba(r,g,b,a)`. */
export function hexA(hex: string, alpha: number): string {
  const n = parseInt(hex.slice(1), 16);
  return `rgba(${n >> 16}, ${(n >> 8) & 255}, ${n & 255}, ${alpha})`;
}

/** The tint behind a light channel, the disc and the glow of one that is on (FR-335). */
// @req FR-335
export function channelPaint(
  look: ChannelLook,
  fraction: number,
): { tint: string; disc: string; iconColour: string; glow: string } {
  if (!look.light) {
    return { tint: "transparent", disc: "#1a1e25", iconColour: look.colour, glow: "none" };
  }
  return {
    tint: hexA(look.colour, 0.05 + fraction * 0.12),
    disc: look.icon ? "#1a1e25" : hexA(look.colour, 0.2 + fraction * 0.8),
    iconColour: hexA(look.colour, 0.35 + fraction * 0.65),
    glow:
      fraction > 0.05
        ? `0 0 ${Math.round(6 + fraction * 16)}px ${hexA(look.colour, fraction * 0.7)}`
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
  kind: "hand" | "animation" | "group" | "scene" | "none";
}

/** The source of a fader's value (FR-338): by hand, a group channel, an animation, a scene. */
// @req FR-338
export function channelSource(
  report: ChannelsReport | undefined,
  fader: Fader,
  byHand: boolean,
): ChannelSourceText {
  if (byHand) return { text: "By hand", kind: "hand" };
  const source = report?.sources.find((s) => s.address === fader.addresses[0]);
  if (!source) return { text: "", kind: "none" };
  if (source.kind === "ByHand")
    return {
      text: source.group ? `Group ${source.group}` : "By hand",
      kind: source.group ? "group" : "hand",
    };
  if (source.kind === "Animation" || source.kind === "Effect")
    return { text: source.name, kind: "animation" };
  if (source.kind === "Scene" || source.kind === "Fader") {
    return { text: `${source.kind} ${source.name}`, kind: "scene" };
  }
  return { text: source.name, kind: "scene" };
}

/** The colour of the source text under a fader. */
export const SOURCE_COLOURS: Record<ChannelSourceText["kind"], string> = {
  hand: "#f5c26b",
  animation: "#8ab8ff",
  group: "#3fb8af",
  scene: "#a0a8b4",
  none: "#a0a8b4",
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
  { name: "Red", hex: "#ff3b30", rgb: [255, 0, 0] },
  { name: "Amber", hex: "#ff9f0a", rgb: [255, 140, 0] },
  { name: "Green", hex: "#30d158", rgb: [0, 255, 0] },
  { name: "Cyan", hex: "#40c8e0", rgb: [0, 200, 255] },
  { name: "Blue", hex: "#0a84ff", rgb: [0, 0, 255] },
  { name: "White", hex: "#f2f2f2", rgb: [255, 255, 255] },
];

/** The words of a fixture's channel range: "1.73 – 84" (universe, first, last). */
// @req FR-349
export function addressRange(universe: number, first: number, last: number): string {
  return `${universe}.${first} – ${last}`;
}

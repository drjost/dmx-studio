// How a button looks: any colour, dimmed and hatched while off, full while on,
// text in contrast and the own symbols (FR-1452 to FR-1457, ADR-0152). Free of
// the DOM; LiveControl and the scene list draw it.
import type { ButtonSymbol } from "../protocol/ButtonSymbol";
import type { Control } from "../protocol/Control";
import { COLOURS, colourOf } from "./pages";

// @req NFR-120: visible fixed colours use the shared CSS tokens.
export const INK_LIGHT = "var(--white)";
export const INK_DARK = "var(--surface-deep)";

/** The ground of a card, into which an off button is dimmed. */
const GROUND_RGB = [22, 26, 32] as const;
/** How much of its colour an off button keeps. */
const OFF_SHARE = 0.55;

const HEX = /^#[0-9a-f]{6}$/i;

export const isHex = (text: string): boolean => HEX.test(text);

/** The CSS colour of a `fill`: a control colour name or "#RRGGBB". */
export function fillColour(fill: string | undefined): string | undefined {
  if (!fill) return undefined;
  if (isHex(fill)) return fill;
  return COLOURS[fill as keyof typeof COLOURS];
}

const TOKEN = /^var\((--[\w-]+)\)$/;

/**
 * "#RRGGBB" for a colour: itself, or the value of the CSS variable it names
 * (NFR-120 keeps the control colours in app.css); undefined if unknown.
 */
// @req FR-1453, FR-1455, NFR-120
export function hexOf(colour: string): string | undefined {
  if (isHex(colour)) return colour;
  const name = TOKEN.exec(colour)?.[1];
  if (!name || typeof document === "undefined") return undefined;
  const value = getComputedStyle(document.documentElement).getPropertyValue(name).trim();
  if (isHex(value)) return value;
  // "#rgb" as written in app.css for white and black.
  return /^#[0-9a-f]{3}$/i.test(value) ? value.replace(/[0-9a-f]/gi, "$&$&") : undefined;
}

const parts = (hex: string): [number, number, number] => [
  parseInt(hex.slice(1, 3), 16),
  parseInt(hex.slice(3, 5), 16),
  parseInt(hex.slice(5, 7), 16),
];

/** The relative luminance of WCAG 2. */
function luminance(hex: string): number {
  const [r, g, b] = parts(hex).map((v) => {
    const c = v / 255;
    return c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
  }) as [number, number, number];
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

const contrast = (a: number, b: number) => (Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05);

/** White or near-black, whichever has the higher contrast ratio to `fill`. */
// @req FR-1455
export function contrastInk(fill: string): string {
  const hex = hexOf(fill);
  if (!hex) return INK_DARK;
  const on = luminance(hex);
  return contrast(on, 1) >= contrast(on, 0) ? INK_LIGHT : INK_DARK;
}

/** The colour dimmed into the ground of the card. */
// @req FR-1453
export function offFill(colour: string): string {
  const hex = hexOf(colour);
  // Without a known value the browser mixes it into the ground of the card.
  if (!hex)
    return `color-mix(in srgb, ${colour} ${Math.round(OFF_SHARE * 100)}%, var(--surface-2))`;
  const a = parts(hex);
  const b = GROUND_RGB;
  return `#${a
    .map((v, i) =>
      Math.round(v * OFF_SHARE + (b[i] ?? 0) * (1 - OFF_SHARE))
        .toString(16)
        .padStart(2, "0"),
    )
    .join("")}`;
}

export interface ButtonLook {
  fill: string;
  ink: string;
  /** The stripes of an off button. */
  hatch: string | undefined;
  symbol: ButtonSymbol | undefined;
}

/** The fill, text colour, stripes and symbol of a button that is on or off. */
// @req FR-1453, FR-1454, FR-1456
export function buttonLook(control: Control, on: boolean): ButtonLook {
  const off = fillColour(control.fill) ?? colourOf(control);
  const fill = on ? (fillColour(control.on_fill) ?? off) : offFill(off);
  const ink = contrastInk(fill);
  const stripe =
    ink === INK_LIGHT
      ? "color-mix(in srgb, var(--white) 9%, transparent)"
      : "color-mix(in srgb, var(--black) 14%, transparent)";
  return {
    fill,
    ink,
    hatch: on
      ? undefined
      : `repeating-linear-gradient(135deg, ${stripe} 0 6px, transparent 6px 12px)`,
    symbol: on ? (control.on_symbol ?? control.symbol) : control.symbol,
  };
}

/** A symbol on a 24-pixel grid with a 2-pixel stroke (FR-1457). */
export interface SymbolPath {
  d: string;
  /** Transport and star shapes are filled. */
  filled?: boolean;
}

// @req FR-1457
export const SYMBOLS: Record<Exclude<ButtonSymbol, "Number">, SymbolPath> = {
  Play: { d: "M8 5l11 7-11 7z", filled: true },
  Stop: { d: "M6 6h12v12H6z", filled: true },
  Pause: { d: "M7 5h3v14H7zM14 5h3v14h-3z", filled: true },
  Blackout: { d: "M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18zM5.6 5.6l12.8 12.8" },
  Strobe: { d: "M13 2L5 14h6l-1 8 9-13h-6z", filled: true },
  Star: {
    d: "M12 3l2.7 5.6 6.1.8-4.5 4.2 1.1 6.1L12 16.8l-5.4 2.9 1.1-6.1-4.5-4.2 6.1-.8z",
    filled: true,
  },
  Fog: {
    d: "M3 8c3-2 6 2 9 0s6-2 9 0M3 13c3-2 6 2 9 0s6-2 9 0M3 18c3-2 6 2 9 0s6-2 9 0",
  },
  Bulb: {
    d: "M9 18h6M10 21h4M12 3a6 6 0 0 0-3 11c.7.6 1 1.5 1 2.3V17h4v-.7c0-.8.3-1.7 1-2.3a6 6 0 0 0-3-11z",
  },
  Left: { d: "M20 12H4M10 6l-6 6 6 6" },
  Right: { d: "M4 12h16M14 6l6 6-6 6" },
};

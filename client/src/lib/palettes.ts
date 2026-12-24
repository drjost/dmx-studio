// Colour palettes and their buttons (US-026).
import type { ClientMessage } from "../protocol/ClientMessage";
import type { Control } from "../protocol/Control";
import type { Palette } from "../protocol/Palette";
import type { Rgb } from "../protocol/Rgb";

/** One button of a palette: the colour's name and its CSS colour. */
export interface PaletteButton {
  name: string;
  css: string;
}

/** The CSS colour `#rrggbb` of red, green and blue in percent. */
export function cssColour(colour: Rgb): string {
  const hex = (percent: number) =>
    Math.round((Math.min(100, Math.max(0, percent)) / 100) * 255)
      .toString(16)
      .padStart(2, "0");
  return `#${hex(colour.red)}${hex(colour.green)}${hex(colour.blue)}`;
}

/** Red, green and blue in percent of a CSS colour `#rrggbb`. */
export function rgbOf(css: string): Rgb {
  const part = (i: number) =>
    Math.round((parseInt(css.slice(1 + 2 * i, 3 + 2 * i), 16) / 255) * 1000) / 10;
  return { red: part(0), green: part(1), blue: part(2) };
}

/** The buttons of a palette, one per colour in the order of the palette. */
// @req FR-057, FR-059, FR-063
export function paletteButtons(palette: Palette): PaletteButton[] {
  return palette.colours.map((c) => ({ name: c.name, css: cssColour(c.colour) }));
}

/**
 * The message a touch on the colour `colour` of a palette control sends: for
 * the group of its link, else for the selected fixtures; none if neither.
 */
// @req FR-058, FR-059
export function paletteMessage(
  control: Control,
  colour: string,
  selection: number[],
): ClientMessage | null {
  const link = control.targets?.[0] ?? control.link;
  if (link?.type !== "Palette") return null;
  if (link.group !== undefined) {
    return { type: "ApplyPaletteColourToGroup", group: link.group, palette: link.palette, colour };
  }
  if (selection.length === 0) return null;
  return { type: "ApplyPaletteColour", fixtures: selection, palette: link.palette, colour };
}

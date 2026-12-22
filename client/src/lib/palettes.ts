// Colour palettes and their buttons (US-026).
import type { Palette } from "../protocol/Palette";

/** One button of a palette: the colour's name and its CSS colour. */
export interface PaletteButton {
  name: string;
  css: string;
}

/** The buttons of a palette, one per colour in the order of the palette. */
export function paletteButtons(palette: Palette): PaletteButton[] {
  void palette;
  return [];
}

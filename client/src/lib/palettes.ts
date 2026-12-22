// Colour palettes and their buttons (US-026).
import type { ClientMessage } from "../protocol/ClientMessage";
import type { Control } from "../protocol/Control";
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

/**
 * The message a touch on the colour `colour` of a palette control sends: for
 * the group of its link, else for the selected fixtures; none if neither.
 */
export function paletteMessage(
  control: Control,
  colour: string,
  selection: number[],
): ClientMessage | null {
  void [control, colour, selection];
  return null;
}

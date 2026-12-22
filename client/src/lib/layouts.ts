// Column count of control-page layouts (US-052).
/* eslint-disable @typescript-eslint/no-unused-vars -- stubs until US-052 is implemented */

/** A control on the grid of a page; `x` and `y` count cells from 1. */
export interface Control {
  name: string;
  x: number;
  y: number;
  w: number;
  h: number;
}

export interface Page {
  name: string;
  controls: Control[];
}

export interface Layout {
  name: string;
  columns: number;
  pages: Page[];
}

/** The column counts the operator can choose. */
export function columnChoices(): number[] {
  throw new Error("not implemented yet");
}

/** The layout with `columns` columns, or unchanged with the controls that would not fit. */
export function setColumns(
  _layout: Layout,
  _columns: number,
): { layout: Layout; notFitting: string[] } {
  throw new Error("not implemented yet");
}

/** CSS `grid-template-columns` for the pages of the layout. */
export function gridColumns(_layout: Layout): string {
  throw new Error("not implemented yet");
}

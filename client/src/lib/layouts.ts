// Column count of control-page layouts (US-052, ADR-0022).

/** A control on the grid of a page; `x` and `y` count cells from 1. */
export interface Control {
  name: string;
  x: number;
  y: number;
  w: number;
  h: number;
  /** The group the control acts on, if it is linked to one. */
  group?: string;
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

const CHOICES = [4, 8, 12];

/** The column counts the operator can choose. */
// @req FR-131
export function columnChoices(): number[] {
  return [...CHOICES];
}

/**
 * The layout with `columns` columns; controls keep their cells. If a control
 * would reach beyond the last column, the layout stays as it is and the
 * controls that would not fit are named.
 */
// @req FR-131, FR-140
export function setColumns<L extends Layout>(
  layout: L,
  columns: number,
): { layout: L; notFitting: string[] } {
  if (!CHOICES.includes(columns)) {
    return { layout, notFitting: [] };
  }
  const notFitting = layout.pages
    .flatMap((page) => page.controls)
    .filter((control) => control.x + control.w - 1 > columns)
    .map((control) => control.name);
  if (notFitting.length > 0) {
    return { layout, notFitting };
  }
  return { layout: { ...layout, columns }, notFitting: [] };
}

/** CSS `grid-template-columns` for the pages of the layout. */
// @req FR-131
export function gridColumns(layout: Layout): string {
  return `repeat(${layout.columns}, minmax(0, 1fr))`;
}

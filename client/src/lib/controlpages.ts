// Control pages: editing on the grid, links and the layout of a device (US-014, ADR-0022).
import type { ClientMessage } from "../protocol/ClientMessage";
import type { Control } from "../protocol/Control";
import type { ControlKind } from "../protocol/ControlKind";
import type { Layout } from "../protocol/Layout";
import type { Link } from "../protocol/Link";
import type { State } from "../protocol/State";

/** Rows of every page (ADR-0022). */
export const ROWS = 8;

/** Size of a new control in cells (ADR-0022). */
export const DEFAULT_SIZE: Record<ControlKind, { w: number; h: number }> = {
  Button: { w: 1, h: 1 },
  Fader: { w: 1, h: 4 },
  ColourPicker: { w: 2, h: 2 },
  PositionPad: { w: 2, h: 2 },
};

/** A layout after an edit; with `error`, the layout is the one before it. */
export interface Change {
  layout: Layout;
  error: string | null;
}

/** Where a page needs to store the layout chosen on this device. */
export type DeviceStorage = Pick<Storage, "getItem" | "setItem">;

// @req FR-039
export function addControl(
  layout: Layout,
  _page: number,
  _kind: ControlKind,
  _x: number,
  _y: number,
): Change {
  return { layout, error: null };
}

// @req FR-039
export function moveControl(
  layout: Layout,
  _page: number,
  _index: number,
  _dx: number,
  _dy: number,
): Change {
  return { layout, error: null };
}

// @req FR-039
export function resizeControl(
  layout: Layout,
  _page: number,
  _index: number,
  _dw: number,
  _dh: number,
): Change {
  return { layout, error: null };
}

// @req FR-039
export function removeControl(layout: Layout, _page: number, _index: number): Change {
  return { layout, error: null };
}

// @req FR-040
export function linkControl(
  layout: Layout,
  _page: number,
  _index: number,
  _link: Link | null,
): Change {
  return { layout, error: null };
}

/** The cells of a page that no control covers; edit mode offers "add" there. */
// @req FR-039
export function emptyCells(_layout: Layout, _page: number): { x: number; y: number }[] {
  return [];
}

/** The message that saves an edit for every device; none outside edit mode or after a refused edit. */
// @req FR-041
export function editMessage(_editing: boolean, _change: Change): ClientMessage | null {
  return null;
}

/** Whether the control is linked to a scene that no longer exists. */
// @req FR-040
export function linkMissing(_control: Control, _show: State): boolean {
  return false;
}

/** The message a press on a button sends; none if its target is missing. */
// @req FR-040
export function pressMessage(_control: Control, _show: State): ClientMessage | null {
  return null;
}

/** The message a fader at `level` percent sends; none if its target is missing. */
// @req FR-040
export function faderMessage(
  _control: Control,
  _show: State,
  _selection: number[],
  _level: number,
): ClientMessage | null {
  return null;
}

/** The pages shown at once: two neighbouring 4-column pages on a phone held sideways. */
// @req NFR-012
export function visiblePages(
  _layout: Layout,
  _page: number,
  _width: number,
  _height: number,
): number[] {
  return [];
}

/** Remembers on this device which layout it shows. */
// @req FR-042
export function chooseLayout(_storage: DeviceStorage, _name: string): void {}

/** The layout this device shows: the one chosen here, else the first. */
// @req FR-042
export function chosenLayout(_storage: DeviceStorage, _layouts: Layout[]): Layout | undefined {
  return undefined;
}

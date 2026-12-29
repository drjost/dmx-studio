// Control pages: the grid, links and the layout of a device (US-014, ADR-0064).
// The edit mode of concept 2 is in pages.ts, operating the controls in controls.ts.
import type { ClientMessage } from "../protocol/ClientMessage";
import type { Control } from "../protocol/Control";
import type { ControlKind } from "../protocol/ControlKind";
import type { Layout } from "../protocol/Layout";
import type { Link } from "../protocol/Link";
import type { State } from "../protocol/State";
import { targetsOf } from "./pages";

/** Rows and columns of every page (FR-382, ADR-0064). */
export const ROWS = 6;
export const COLUMNS = 8;

/** Size of a new control in cells (FR-391). */
export const DEFAULT_SIZE: Record<ControlKind, { w: number; h: number }> = {
  Button: { w: 1, h: 1 },
  Fader: { w: 1, h: 3 },
  ColourPicker: { w: 2, h: 2 },
  PositionPad: { w: 2, h: 2 },
  Knob: { w: 1, h: 1 },
  Crossfader: { w: 3, h: 1 },
  GoboWheel: { w: 3, h: 1 },
  Label: { w: 2, h: 1 },
  ColourMixer: { w: 3, h: 2 },
  Positions: { w: 4, h: 1 },
  ColourRow: { w: 3, h: 1 },
  ColourGrid: { w: 3, h: 2 },
  FixtureColours: { w: 4, h: 1 },
  FixturePlan: { w: 3, h: 2 },
  LevelMeter: { w: 2, h: 2 },
  Status: { w: 2, h: 2 },
  SceneList: { w: 2, h: 3 },
};

/** The first target of a control, or its one link of ADR-0022. */
export function firstLink(control: Control): Link | null {
  return targetsOf(control)[0] ?? null;
}

/** A layout after an edit; with `error`, the layout is the one before it. */
export interface Change {
  layout: Layout;
  error: string | null;
}

/** Where a page needs to store the layout chosen on this device. */
export type DeviceStorage = Pick<Storage, "getItem" | "setItem">;

const NAMES: Record<ControlKind, string> = {
  Button: "Button",
  Fader: "Fader",
  ColourPicker: "Colour",
  PositionPad: "Position",
  Knob: "Knob",
  Crossfader: "Crossfader",
  GoboWheel: "Gobo wheel",
  Label: "Label",
  ColourMixer: "Mixer",
  Positions: "Positions",
  ColourRow: "Colour row",
  ColourGrid: "Colour grid",
  FixtureColours: "Fixture colours",
  FixturePlan: "Fixture plan",
  LevelMeter: "Level meter",
  Status: "Status",
  SceneList: "Scene list",
};

const STORAGE_KEY = "dmx-studio.layout";

function overlaps(a: Control, b: Control): boolean {
  return a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h;
}

/** Why `control` cannot stand on the page among `others`, or null. */
// @req FR-382
function problem(layout: Layout, control: Control, others: Control[]): string | null {
  void layout;
  const inside =
    control.x >= 1 &&
    control.y >= 1 &&
    control.w >= 1 &&
    control.h >= 1 &&
    control.x + control.w - 1 <= COLUMNS &&
    control.y + control.h - 1 <= ROWS;
  if (!inside) return `"${control.name}" would leave the page`;
  const hit = others.find((other) => overlaps(control, other));
  return hit ? `"${control.name}" would cover "${hit.name}"` : null;
}

/** The layout with control `index` of page `page` replaced, if it fits. */
function replace(layout: Layout, page: number, index: number, control: Control | null): Change {
  const target = layout.pages[page];
  if (!target || !target.controls[index]) return { layout, error: "There is no such control." };
  const others = target.controls.filter((_, i) => i !== index);
  if (control) {
    const error = problem(layout, control, others);
    if (error) return { layout, error };
  }
  const controls = target.controls.flatMap((c, i) =>
    i !== index ? [c] : control ? [control] : [],
  );
  return {
    layout: { ...layout, pages: layout.pages.map((p, i) => (i === page ? { ...p, controls } : p)) },
    error: null,
  };
}

// @req FR-039
export function addControl(
  layout: Layout,
  page: number,
  kind: ControlKind,
  x: number,
  y: number,
): Change {
  const target = layout.pages[page];
  if (!target) return { layout, error: "There is no such page." };
  const taken = new Set(layout.pages.flatMap((p) => p.controls.map((c) => c.name)));
  let n = 1;
  while (taken.has(`${NAMES[kind]} ${n}`)) n += 1;
  const control: Control = {
    name: `${NAMES[kind]} ${n}`,
    kind,
    x,
    y,
    ...DEFAULT_SIZE[kind],
  };
  const error = problem(layout, control, target.controls);
  if (error) return { layout, error };
  const controls = [...target.controls, control];
  return {
    layout: { ...layout, pages: layout.pages.map((p, i) => (i === page ? { ...p, controls } : p)) },
    error: null,
  };
}

// @req FR-039
export function moveControl(
  layout: Layout,
  page: number,
  index: number,
  dx: number,
  dy: number,
): Change {
  const control = layout.pages[page]?.controls[index];
  if (!control) return { layout, error: "There is no such control." };
  return replace(layout, page, index, { ...control, x: control.x + dx, y: control.y + dy });
}

// @req FR-039
export function resizeControl(
  layout: Layout,
  page: number,
  index: number,
  dw: number,
  dh: number,
): Change {
  const control = layout.pages[page]?.controls[index];
  if (!control) return { layout, error: "There is no such control." };
  return replace(layout, page, index, { ...control, w: control.w + dw, h: control.h + dh });
}

// @req FR-039
export function removeControl(layout: Layout, page: number, index: number): Change {
  return replace(layout, page, index, null);
}

// @req FR-040
export function linkControl(
  layout: Layout,
  page: number,
  index: number,
  link: Link | null,
): Change {
  const control = layout.pages[page]?.controls[index];
  if (!control) return { layout, error: "There is no such control." };
  return replace(layout, page, index, { ...control, link: undefined, targets: link ? [link] : [] });
}

/** The cells of a page that no control covers; edit mode offers "add" there. */
// @req FR-039
export function emptyCells(layout: Layout, page: number): { x: number; y: number }[] {
  const controls = layout.pages[page]?.controls ?? [];
  const cells: { x: number; y: number }[] = [];
  for (let y = 1; y <= ROWS; y++) {
    for (let x = 1; x <= COLUMNS; x++) {
      const cell = { name: "", kind: "Button" as const, x, y, w: 1, h: 1 };
      if (!controls.some((c) => overlaps(cell, c))) cells.push({ x, y });
    }
  }
  return cells;
}

/** The message that saves an edit for every device; none outside edit mode or after a refused edit. */
// @req FR-041, FR-039
export function editMessage(editing: boolean, change: Change): ClientMessage | null {
  if (!editing || change.error !== null) return null;
  return { type: "SetLayout", layout: change.layout };
}

/** Whether the control is linked to a scene that no longer exists, also through a flash. */
// @req FR-040, FR-206
export function linkMissing(control: Control, show: State): boolean {
  const link = firstLink(control);
  const scene =
    link?.type === "Scene"
      ? link.name
      : link?.type === "Flash" && link.target.type === "Scene"
        ? link.target.name
        : null;
  return scene !== null && !show.scenes.some((s) => s.name === scene);
}

/** The message a press on a button sends; none if its target is missing. */
// @req FR-040, FR-206, FR-207
export function pressMessage(control: Control, show: State): ClientMessage | null {
  const link = firstLink(control);
  if (!link || linkMissing(control, show)) return null;
  switch (link.type) {
    case "Scene":
      return { type: "RecallScene", name: link.name };
    case "Blackout":
      return { type: "SetBlackout", active: !show.blackout };
    case "Freeze":
      return { type: "SetFreeze", active: !show.frozen };
    case "Flash":
      return { type: "PressFlash", target: link.target };
    default:
      return null;
  }
}

/** The message the release of a button sends: the end of its flash; none for other buttons. */
// @req FR-208
export function releaseMessage(control: Control, show: State): ClientMessage | null {
  void show;
  const link = firstLink(control);
  return link?.type === "Flash" ? { type: "ReleaseFlash", target: link.target } : null;
}

/** The message a fader at `level` percent sends; none if its target is missing. */
// @req FR-040
export function faderMessage(
  control: Control,
  show: State,
  selection: number[],
  level: number,
): ClientMessage | null {
  const link = firstLink(control);
  if (!link || linkMissing(control, show)) return null;
  // A scene has no fader (ADR-0127).
  if (link.type === "Scene") return null;
  // @req FR-116, FR-117
  if (link.type === "Crossfader") {
    return { type: "MoveCrossfader", crossfader: link.number, position: level };
  }
  // The control names itself, so that Signal flow shows it as a source
  // and the mix treats it as one (FR-1037).
  // @req FR-054, FR-360
  if (link.type === "Attribute" && link.group !== undefined) {
    const group = link.group;
    return { type: "SetGroup", group, attribute: link.attribute, level, source: control.name };
  }
  if (link.type === "Attribute" && selection.length > 0) {
    return {
      type: "Set",
      fixtures: selection,
      attribute: link.attribute,
      level,
      source: control.name,
    };
  }
  return null;
}

/** The pages shown at once: one page at a time, also on a phone held sideways (FR-552). */
// @req NFR-012, FR-552
export function visiblePages(
  layout: Layout,
  page: number,
  width: number,
  height: number,
): number[] {
  void layout;
  void width;
  void height;
  return [page];
}

/** Columns of a control page in the phone layout. */
const PHONE_COLUMNS = 4;
/** Every control is at least this many cells high on the phone (FR-504). */
const PHONE_MIN_HEIGHT = 2;

/**
 * The controls of a page placed for the phone: 4 columns, in the page order of
 * the wide layout (row by row, left to right), each at least 2 cells high and
 * at most 4 wide, each in the first free place after the one before.
 */
// @req FR-504
export function phoneGrid(
  controls: Control[],
  minHeight: (control: Control) => number = () => PHONE_MIN_HEIGHT,
): Control[] {
  const ordered = [...controls].sort((a, b) => a.y - b.y || a.x - b.x);
  const taken = new Set<string>();
  const free = (x: number, y: number, w: number, h: number) => {
    for (let dy = 0; dy < h; dy++) {
      for (let dx = 0; dx < w; dx++) if (taken.has(`${x + dx}:${y + dy}`)) return false;
    }
    return true;
  };
  let cursor = 0;
  return ordered.map((control) => {
    // @req FR-914: the colours and the plan of a group take the full width.
    // @req NFR-020: more than three sliders of 44 pixels need the full width too.
    const full =
      control.kind === "FixtureColours" ||
      control.kind === "FixturePlan" ||
      (control.kind === "ColourMixer" && (control.mixer ?? "Rgb") !== "Rgb");
    const w = full ? PHONE_COLUMNS : Math.min(Math.max(control.w, 1), PHONE_COLUMNS);
    // The status card holds less than on the wide layout, so it takes only what it shows.
    const wide = control.kind === "Status" ? 0 : control.h;
    // @req FR-1458: a button one cell high takes one row of 54 pixels.
    const oneRow =
      control.kind === "Button" && control.h === 1 && targetsOf(control)[0]?.type !== "Palette";
    const h = oneRow ? 1 : Math.max(wide, minHeight(control), PHONE_MIN_HEIGHT);
    let slot = cursor;
    for (;;) {
      const x = (slot % PHONE_COLUMNS) + 1;
      const y = Math.floor(slot / PHONE_COLUMNS) + 1;
      if (x + w - 1 <= PHONE_COLUMNS && free(x, y, w, h)) break;
      slot += 1;
    }
    const x = (slot % PHONE_COLUMNS) + 1;
    const y = Math.floor(slot / PHONE_COLUMNS) + 1;
    for (let dy = 0; dy < h; dy++) {
      for (let dx = 0; dx < w; dx++) taken.add(`${x + dx}:${y + dy}`);
    }
    cursor = slot + w;
    return { ...control, x, y, w, h };
  });
}

/** One tab per page of the layout, in page order. */
// @req FR-505
export function pageTabs(layout: Layout): { index: number; name: string }[] {
  return layout.pages.map((p, index) => ({ index, name: p.name }));
}

/** The page after (1) or before (-1) `current` of `count` pages, in a circle. */
// @req FR-1270
export function stepPage(count: number, current: number, step: 1 | -1): number {
  return count > 0 ? (current + step + count) % count : 0;
}

/** Remembers on this device which layout it shows. */
// @req FR-042
export function chooseLayout(storage: DeviceStorage, name: string): void {
  storage.setItem(STORAGE_KEY, name);
}

/** The layout this device shows: the one chosen here, else the first. */
// @req FR-042
export function chosenLayout(storage: DeviceStorage, layouts: Layout[]): Layout | undefined {
  const name = storage.getItem(STORAGE_KEY);
  return layouts.find((l) => l.name === name) ?? layouts[0];
}

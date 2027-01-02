// Control pages and their individual grids (ADR-0188):
// pages, the drawer, dropping items, moving, resizing and styling controls.
// Free of the DOM so that it can be tested; every function returns the new
// layout, which the page sends with SetLayout while in edit mode.
import { addressText } from "./format";
import { drivenByRows, isOutputControl, rowTargets, sameTarget } from "./rows";
import type { Control } from "../protocol/Control";
import type { ControlColour } from "../protocol/ControlColour";
import type { ControlKind } from "../protocol/ControlKind";
import type { Function as ControlFunction } from "../protocol/Function";
import type { Layout } from "../protocol/Layout";
import type { Link } from "../protocol/Link";
import type { Page } from "../protocol/Page";
import type { State } from "../protocol/State";
import { defaultGrid } from "./colourgrid";
import { DISPLAY_KINDS, displayLabel, isDisplay } from "./displays";
import { groupChannelLabel } from "./mixing";
import { actionLink, actionTargets, hasActions, toActions, withTargets } from "./actions";
import type { Action } from "../protocol/Action";

/** Default grid on the wide layout. */
export const COLUMNS = 8;
export const ROWS = 6;
export const MIN_SIZE = 3;
export const MAX_SIZE = { columns: 16, rows: 12 };

// @req FR-1622
export function pageSize(page?: Page) {
  return { columns: page?.columns ?? COLUMNS, rows: page?.rows ?? ROWS };
}

/** A layout after an edit; with `error`, the layout is the one before it. */
export interface Edit {
  layout: Layout;
  error: string | null;
  /** The page to show after the edit. */
  page?: number;
  /** The control to select after the edit, by index on the shown page. */
  selected?: number;
}

/** Something the Controls library offers to drag onto a page (FR-1620). */
export type DrawerItem =
  | { type: "Kind"; kind: ControlKind }
  | { type: "Scene"; name: string }
  | { type: "Effect"; name: string }
  | { type: "Group"; name: string }
  | { type: "Palette"; name: string }
  | { type: "Function"; function: ControlFunction };

export type DrawerTab = "Controls" | "Scenes" | "Effects" | "Groups" | "Palettes" | "Functions";

/** Library branches apart from Displays, which accompanies Controls (FR-1620). */
export const DRAWER_TABS: DrawerTab[] = [
  "Controls",
  "Scenes",
  "Effects",
  "Groups",
  "Palettes",
  "Functions",
];

/** The control kinds of the Controls tab, with their names and default sizes (FR-391). */
export const KINDS: { kind: ControlKind; name: string; w: number; h: number }[] = [
  { kind: "Fader", name: "Fader", w: 1, h: 3 },
  { kind: "Button", name: "Button", w: 1, h: 1 },
  { kind: "ColourPicker", name: "Colour picker", w: 2, h: 2 },
  { kind: "PositionPad", name: "XY pad", w: 2, h: 2 },
  { kind: "Knob", name: "Knob", w: 1, h: 1 },
  { kind: "Crossfader", name: "Crossfader", w: 3, h: 1 },
  { kind: "SceneList", name: "Scene list", w: 2, h: 3 },
  { kind: "GoboWheel", name: "Gobo wheel", w: 3, h: 1 },
  { kind: "Label", name: "Label", w: 2, h: 1 },
  { kind: "ColourMixer", name: "Colour mixer", w: 3, h: 2 },
  { kind: "Positions", name: "Positions", w: 4, h: 1 },
  // @req FR-1160
  { kind: "ColourGrid", name: "Colour grid", w: 3, h: 2 },
];

/** Name and size of a kind; the colour row comes from a palette (FR-390). */
export function kindInfo(kind: ControlKind): { name: string; w: number; h: number } {
  if (kind === "ColourRow") return { name: "Colour row", w: 3, h: 1 };
  // @req FR-906
  return [...KINDS, ...DISPLAY_KINDS].find((k) => k.kind === kind) ?? { name: kind, w: 1, h: 1 };
}

/** The functions of the Functions tab. */
export const FUNCTIONS: { function: ControlFunction; name: string }[] = [
  { function: "NextScene", name: "Next scene" },
  { function: "ReleaseAllChannels", name: "Release all channels" },
  { function: "StopAllEffects", name: "Stop all effects" },
];

/**
 * The functions that change the page of this device: a MIDI control offers
 * them (FR-1272), a button has them as actions of their own (FR-1271).
 */
// @req FR-1272
export const PAGE_FUNCTIONS: { function: ControlFunction; name: string; step: 1 | -1 }[] = [
  { function: "NextPage", name: "Next page", step: 1 },
  { function: "PreviousPage", name: "Previous page", step: -1 },
];

/**
 * The functions of the state slot and "No scene": a MIDI control offers them
 * (FR-1412, FR-1421), a button has them as actions of their own.
 */
// @req FR-1412, FR-1421
export const STATE_FUNCTIONS: { function: ControlFunction; name: string }[] = [
  { function: "SaveState", name: "Save state" },
  { function: "RecallState", name: "Recall state" },
  { function: "NoScene", name: "No scene" },
];

/** The items of a Controls library branch, each with the name it shows (FR-1620). */
// @req FR-1620
export function drawerItems(show: State, tab: DrawerTab): { name: string; item: DrawerItem }[] {
  switch (tab) {
    case "Controls":
      return KINDS.map((k) => ({ name: k.name, item: { type: "Kind", kind: k.kind } }));
    case "Scenes":
      return show.scenes.map((s) => ({ name: s.name, item: { type: "Scene", name: s.name } }));
    // @req FR-818
    case "Effects":
      return (show.effects?.instances ?? []).map((i) => ({
        name: i.name,
        item: { type: "Effect", name: i.name },
      }));
    case "Groups":
      return show.groups.map((g) => ({ name: g.name, item: { type: "Group", name: g.name } }));
    case "Palettes":
      return show.palettes.map((p) => ({ name: p.name, item: { type: "Palette", name: p.name } }));
    case "Functions":
      return FUNCTIONS.map((f) => ({
        name: f.name,
        item: { type: "Function", function: f.function },
      }));
  }
}

/** The targets of a control; a control of ADR-0022 has its one link (FR-544). */
export function targetsOf(control: Control): Link[] {
  // @req FR-1050: the targets that the press list of a button names.
  if (hasActions(control)) return actionTargets(control);
  // @req FR-1220: a fader or knob names its targets on its rows.
  if (drivenByRows(control)) {
    return [...rowTargets(control.rows ?? []), ...(control.targets ?? [])];
  }
  // @req FR-1239: so do an XY pad and a colour mixer; a new target has no row yet.
  if (isOutputControl(control) && control.rows?.length) {
    const found = rowTargets(control.rows);
    const rest = (control.targets ?? []).filter((t) => !found.some((f) => sameTarget(f, t)));
    return [...found, ...rest];
  }
  if (control.targets && control.targets.length > 0) return control.targets;
  return control.link ? [control.link] : [];
}

/** The name a target shows. */
export function targetName(link: Link, show?: State): string {
  switch (link.type) {
    case "Scene":
    case "Effect":
    case "Group":
      return link.name;
    case "Palette":
      return link.group === undefined ? "Colour names" : `Colours · ${link.group}`;
    case "MasterPalette":
      return `Palette ${link.palette}`;
    case "Attribute":
      return link.group === undefined ? link.attribute : `${link.attribute} · ${link.group}`;
    case "Fixture":
      return show?.fixtures.find((f) => f.id === link.fixture)?.name ?? `Fixture ${link.fixture}`;
    case "Channel":
      return addressText(link.universe, link.channel);
    case "GroupChannel":
      // @req FR-714
      return `${link.group} · ${show ? groupChannelLabel(show, link.group, link.channel) : link.channel}`;
    case "Function":
      return (
        [...FUNCTIONS, ...PAGE_FUNCTIONS, ...STATE_FUNCTIONS].find(
          (f) => f.function === link.function,
        )?.name ?? link.function
      );
    case "Crossfader":
      return `Crossfader ${link.number}`;
    case "Clip":
      return `${link.scene} · ${link.column}`;
    case "Row":
      return `Row ${link.scene}`;
    case "StopColumn":
      return `Stop ${link.column}`;
    case "Flash": {
      const target = link.target;
      if (target.type === "Scene") return `Flash ${target.name}`;
      if (target.type === "Control") return `Flash ${target.control}`;
      return `Flash ${target.fixtures.length} fixture${target.fixtures.length === 1 ? "" : "s"}`;
    }
    case "Blackout":
    case "Freeze":
      return link.type;
    case "Button":
      return link.control;
  }
}

/** What the control shows as its label: the label set, else its first target, else its kind (FR-396). */
// @req FR-396
export function labelOf(control: Control, show?: State): string {
  if (control.label !== undefined && control.label.trim() !== "") return control.label;
  // @req FR-906
  if (isDisplay(control)) return displayLabel(control);
  // @req FR-1073
  const lists = control.kind === "Button" ? toActions(control) : control;
  // The hold of a Switch input is no action the operator counts.
  const actions = [...(lists.press ?? []), ...(lists.release ?? [])].filter(
    (a) => a.type !== "FlashSwitch",
  );
  if (actions[0]) {
    const name = actionName(actions[0], show);
    return actions.length > 1 ? `${name} +${actions.length - 1}` : name;
  }
  const first = targetsOf(control)[0];
  return first ? targetName(first, show) : kindInfo(control.kind).name;
}

/** The name of what an action works on; of an action without a target, its own. */
// @req FR-1073
export function actionName(action: Action, show?: State): string {
  const link = actionLink(action);
  if (link) return targetName(link, show);
  switch (action.type) {
    case "StopEffect":
    case "RestartEffect":
    case "EffectSpeed":
    case "EffectSize":
      return action.name;
    case "SetChannel":
      return targetName(action.target, show);
    case "GoToPage":
      return action.page ?? "First page";
    case "SaveState":
      return "Save state";
    case "RecallState":
      return "Recall state";
    case "NoScene":
      return "No scene";
    case "NextPage":
      return "Next page";
    case "PreviousPage":
      return "Previous page";
    case "FlashSwitch":
      return "Switch input";
    case "NextPalette":
      return "Next palette";
    case "PreviousPalette":
      return "Previous palette";
    case "GrandMaster":
      return "Grand master";
    case "TapTempo":
      return "Tap tempo";
    case "DoubleTempo":
      return "Double tempo";
    case "HalveTempo":
      return "Halve tempo";
    case "SetTempo":
      return "Tempo";
    case "FadeTime":
      return "Fade time";
    case "NextRecallInstantly":
      return "Instant recall";
    default:
      return action.type;
  }
}

/** The CSS colours of the six control colours (prototype board Live). */
export const COLOURS: Record<ControlColour, string> = {
  Amber: "var(--control-amber)",
  Blue: "var(--control-blue)",
  Teal: "var(--control-teal)",
  Pink: "var(--control-pink)",
  Purple: "var(--control-purple)",
  Grey: "var(--control-grey)",
};

/** The colour of each type of target (prototype board Live). */
// @req FR-1483
const TARGET_COLOURS: Record<Link["type"], string> = {
  Scene: "var(--kind-scene)",
  Flash: "var(--accent-text)",
  Effect: "var(--kind-effect)",
  Group: "var(--kind-group-channel)",
  Fixture: "var(--kind-group-channel)",
  Attribute: "var(--kind-group-channel)",
  Palette: "var(--kind-palette)",
  MasterPalette: "var(--kind-palette)",
  Function: "var(--muted)",
  Blackout: "var(--muted)",
  Freeze: "var(--muted)",
  Crossfader: "var(--kind-scene)",
  Channel: "var(--attr-raw)",
  GroupChannel: "var(--kind-group-channel)",
  Clip: "var(--kind-scene)",
  Row: "var(--kind-scene)",
  StopColumn: "var(--muted)",
  Button: "var(--muted)",
};

/** The colour a control shows: the one chosen, else that of the type of its first target (FR-396). */
// @req FR-396
export function colourOf(control: Control): string {
  // @req FR-1452: a button may have any colour.
  if (control.fill) {
    return control.fill.startsWith("#") ? control.fill : COLOURS[control.fill as ControlColour];
  }
  if (control.colour) return COLOURS[control.colour];
  const first = targetsOf(control)[0];
  return first ? TARGET_COLOURS[first.type] : COLOURS.Grey;
}

function overlaps(
  a: { x: number; y: number; w: number; h: number },
  b: { x: number; y: number; w: number; h: number },
): boolean {
  return a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h;
}

export function inside(page: Page, r: { x: number; y: number; w: number; h: number }): boolean {
  const { columns, rows } = pageSize(page);
  return (
    r.x >= 1 &&
    r.y >= 1 &&
    r.w >= 1 &&
    r.h >= 1 &&
    r.x + r.w - 1 <= columns &&
    r.y + r.h - 1 <= rows
  );
}

/** Whether a rectangle lies whole on free cells of the page, ignoring control `skip`. */
// @req FR-1622
export function fits(
  page: Page,
  rect: { x: number; y: number; w: number; h: number },
  skip = -1,
): boolean {
  return inside(page, rect) && !page.controls.some((c, i) => i !== skip && overlaps(rect, c));
}

/** The index of the control that covers a cell, or -1. */
export function controlAt(page: Page, x: number, y: number): number {
  return page.controls.findIndex((c) => overlaps({ x, y, w: 1, h: 1 }, c));
}

/** The cells of a page that no control covers. */
export function freeCells(page: Page): { x: number; y: number }[] {
  const cells: { x: number; y: number }[] = [];
  const { columns, rows } = pageSize(page);
  for (let y = 1; y <= rows; y++) {
    for (let x = 1; x <= columns; x++) if (controlAt(page, x, y) < 0) cells.push({ x, y });
  }
  return cells;
}

/** A size made lower and then narrower until it fits at x, y; null if not even 1 × 1 fits (FR-390). */
// @req FR-390, FR-391
export function fitSize(
  page: Page,
  x: number,
  y: number,
  w: number,
  h: number,
): { w: number; h: number } | null {
  let size = { w, h };
  for (;;) {
    if (fits(page, { x, y, ...size })) return size;
    if (size.h > 1) size = { ...size, h: size.h - 1 };
    else if (size.w > 1) size = { ...size, w: size.w - 1 };
    else return null;
  }
}

function uniqueName(base: string, taken: string[]): string {
  if (!taken.includes(base)) return base;
  let n = 2;
  while (taken.includes(`${base} ${n}`)) n += 1;
  return `${base} ${n}`;
}

/** A name for a new control that no control of the layout has. */
function controlName(layout: Layout, kind: ControlKind): string {
  const taken = new Set(layout.pages.flatMap((p) => p.controls.map((c) => c.name)));
  const base = kindInfo(kind).name;
  let n = 1;
  while (taken.has(`${base} ${n}`)) n += 1;
  return `${base} ${n}`;
}

function withPage(layout: Layout, index: number, page: Page): Layout {
  return { ...layout, pages: layout.pages.map((p, i) => (i === index ? page : p)) };
}

function refuse(layout: Layout, error: string): Edit {
  return { layout, error };
}

// ---- Pages (FR-383 to FR-387) ----

// @req FR-1622, FR-1623
export function resizePage(
  layout: Layout,
  index: number,
  axis: keyof typeof MAX_SIZE,
  delta: -1 | 1,
): Edit {
  const page = layout.pages[index];
  if (!page) return refuse(layout, "There is no such page.");
  const size = pageSize(page);
  size[axis] += delta;
  if (size[axis] < MIN_SIZE || size[axis] > MAX_SIZE[axis]) {
    return refuse(layout, `Choose between ${MIN_SIZE} and ${MAX_SIZE[axis]} ${axis}.`);
  }
  const resized = { ...page, ...size };
  const blocked = page.controls.find((control) => !inside(resized, control));
  if (blocked) {
    const label = labelOf(blocked);
    const name =
      label === blocked.name || blocked.label?.trim() ? label : `${label} (${blocked.name})`;
    return refuse(
      layout,
      `“${name}” does not fit on ${size.columns} × ${size.rows}. Move or delete it first.`,
    );
  }
  return { layout: withPage(layout, index, resized), error: null, page: index };
}

/** Adds an empty page "Page n" after the last page and shows it. */
// @req FR-383
export function addPage(layout: Layout): Edit {
  const name = uniqueName(
    `Page ${layout.pages.length + 1}`,
    layout.pages.map((p) => p.name),
  );
  const pages = [...layout.pages, { name, controls: [] }];
  return { layout: { ...layout, pages }, error: null, page: pages.length - 1 };
}

/** Copies a page with all its controls directly after it as "name copy" and shows the copy. */
// @req FR-384
export function duplicatePage(layout: Layout, index: number): Edit {
  const page = layout.pages[index];
  if (!page) return refuse(layout, "There is no such page.");
  const name = uniqueName(
    `${page.name} copy`,
    layout.pages.map((p) => p.name),
  );
  const taken = layout.pages.flatMap((p) => p.controls.map((c) => c.name));
  const controls = page.controls.map((c) => {
    const copy: Control = plain(c);
    delete copy.linked;
    copy.name = uniqueName(c.name, taken);
    taken.push(copy.name);
    return copy;
  });
  const pages = [...layout.pages];
  pages.splice(index + 1, 0, { name, controls, ...pageSize(page) });
  return { layout: { ...layout, pages }, error: null, page: index + 1 };
}

// Plain copies also of objects that came from a Svelte state.
function plain<T>(value: T): T {
  return JSON.parse(JSON.stringify(value)) as T;
}

/** Renames a page; an empty name or the name of another page is refused with the reason. */
// @req FR-385
export function renamePage(layout: Layout, index: number, name: string): Edit {
  const page = layout.pages[index];
  if (!page) return refuse(layout, "There is no such page.");
  const trimmed = name.trim();
  if (trimmed === "") return refuse(layout, "A page needs a name.");
  if (layout.pages.some((p, i) => i !== index && p.name === trimmed)) {
    return refuse(layout, `Another page is already called “${trimmed}”.`);
  }
  const renamed = withPage(layout, index, { ...page, name: trimmed });
  return { layout: followPage(renamed, page.name, trimmed), error: null, page: index };
}

/** The "Go to page" actions of the buttons of the layout follow a renamed page. */
// @req FR-1074
function followPage(layout: Layout, from: string, to: string): Layout {
  const follow = (list: Action[]) =>
    list.map((a) => (a.type === "GoToPage" && a.page === from ? { ...a, page: to } : a));
  return {
    ...layout,
    pages: layout.pages.map((p) => ({
      ...p,
      controls: p.controls.map((c) =>
        c.press || c.release
          ? {
              ...c,
              ...(c.press ? { press: follow(c.press) } : {}),
              ...(c.release ? { release: follow(c.release) } : {}),
            }
          : c,
      ),
    })),
  };
}

/** Moves a page one place to the left (-1) or right (+1). */
// @req FR-386
export function movePage(layout: Layout, index: number, step: -1 | 1): Edit {
  const to = index + step;
  if (!layout.pages[index] || to < 0 || to >= layout.pages.length) {
    return refuse(layout, "The page cannot move further.");
  }
  const pages = [...layout.pages];
  const [page] = pages.splice(index, 1);
  if (page) pages.splice(to, 0, page);
  return { layout: { ...layout, pages }, error: null, page: to };
}

/** Whether deleting the page needs a confirmation: it holds controls (FR-387). */
// @req FR-387
export function deleteNeedsConfirmation(layout: Layout, index: number): boolean {
  return (layout.pages[index]?.controls.length ?? 0) > 0;
}

/** Whether a page can be deleted: not while it is the only one (FR-387). */
// @req FR-387
export function canDeletePage(layout: Layout): boolean {
  return layout.pages.length > 1;
}

/** Deletes a page and shows the page to its left. */
// @req FR-387
export function deletePage(layout: Layout, index: number): Edit {
  if (!canDeletePage(layout)) return refuse(layout, "The last page cannot be deleted.");
  if (!layout.pages[index]) return refuse(layout, "There is no such page.");
  const pages = layout.pages.filter((_, i) => i !== index);
  return { layout: { ...layout, pages }, error: null, page: Math.max(index - 1, 0) };
}

/** A new layout on the 8 × 6 grid with one empty page. */
export function newLayout(name: string): Layout {
  return { name, columns: COLUMNS, rows: ROWS, pages: [{ name: "Page 1", controls: [] }] };
}

/** The layout with the list of controls that did not fit after conversion dismissed (FR-544). */
// @req FR-544
export function dismissLeftOut(layout: Layout, index: number): Edit {
  const page = layout.pages[index];
  if (!page) return refuse(layout, "There is no such page.");
  return { layout: withPage(layout, index, { ...page, left_out: [] }), error: null, page: index };
}

/** The text naming the controls that did not fit the grid, or null (FR-544). */
// @req FR-544
export function leftOutText(page: Page | undefined): string | null {
  const names = page?.left_out ?? [];
  if (names.length === 0) return null;
  return `Did not fit the 8 × 6 grid: ${names.join(", ")}. Place them again.`;
}

// ---- Controls (FR-390 to FR-398) ----

/** The target a drawer item becomes. */
export function linkOf(item: Exclude<DrawerItem, { type: "Kind" }>): Link {
  switch (item.type) {
    case "Scene":
      return { type: "Scene", name: item.name };
    case "Effect":
      return { type: "Effect", name: item.name };
    case "Group":
      return { type: "Group", name: item.name };
    case "Palette":
      return { type: "Palette", palette: item.name };
    case "Function":
      return { type: "Function", function: item.function };
  }
}

/** Kind, size and behaviour of the control a drawer item creates (FR-390, FR-391). */
export function created(item: DrawerItem): Pick<Control, "kind" | "w" | "h" | "behaviour"> {
  switch (item.type) {
    case "Kind": {
      const info = kindInfo(item.kind);
      return { kind: item.kind, w: info.w, h: info.h };
    }
    case "Scene":
    case "Function":
      return { kind: "Button", w: 1, h: 1, behaviour: "Go" };
    case "Effect":
      return { kind: "Button", w: 1, h: 1, behaviour: "Toggle" };
    case "Group":
      return { kind: "Fader", w: 1, h: 3, behaviour: "Level" };
    case "Palette":
      return { kind: "ColourRow", w: 3, h: 1 };
  }
}

function sameLink(a: Link, b: Link): boolean {
  const key = (l: Link) => JSON.stringify(l);
  return key(a) === key(b);
}

/**
 * Drops a drawer item on the cell x, y: on an empty cell it creates a control
 * there (FR-390, FR-391); on a control it adds the item to its targets
 * unless it has it (FR-392). The control is selected.
 */
// @req FR-390, FR-391, FR-392
export function dropItem(
  layout: Layout,
  index: number,
  x: number,
  y: number,
  item: DrawerItem,
): Edit {
  const page = layout.pages[index];
  if (!page) return refuse(layout, "There is no such page.");
  const hit = controlAt(page, x, y);
  if (hit >= 0) {
    if (item.type === "Kind") return refuse(layout, "Drop a control kind on an empty cell.");
    const control = page.controls[hit];
    if (!control) return refuse(layout, "There is no such control.");
    // @req FR-907
    if (isDisplay(control)) return refuse(layout, "A display has no targets.");
    // @req FR-1138
    if (control.kind === "SceneList") {
      return refuse(layout, "Choose the scenes of a scene list in its properties.");
    }
    // A scene has no fader (ADR-0127).
    if (item.type === "Scene" && (control.kind === "Fader" || control.kind === "Knob")) {
      return refuse(layout, "A scene has no fader; drop it on a button.");
    }
    const link = linkOf(item);
    const targets = targetsOf(control);
    if (targets.some((t) => sameLink(t, link))) {
      return { layout, error: null, page: index, selected: hit };
    }
    const changed = withDropped(control, link);
    const controls = page.controls.map((c, i) => (i === hit ? changed : c));
    return {
      layout: withPage(layout, index, { ...page, controls }),
      error: null,
      page: index,
      selected: hit,
    };
  }
  const base = created(item);
  const size = fitSize(page, x, y, base.w, base.h);
  if (!size) return refuse(layout, "There is no free cell there.");
  const control: Control = {
    name: controlName(layout, base.kind),
    kind: base.kind,
    x,
    y,
    ...size,
    ...(base.behaviour ? { behaviour: base.behaviour } : {}),
    ...(item.type === "Kind" ? {} : { targets: [linkOf(item)] }),
    // @req FR-1160
    ...(base.kind === "ColourGrid" ? { grid: defaultGrid() } : {}),
  };
  const controls = [...page.controls, control];
  return {
    layout: withPage(layout, index, { ...page, controls }),
    error: null,
    page: index,
    selected: controls.length - 1,
  };
}

/** The targets of a control without those its rows name. */
export const ownTargets = (control: Control) =>
  drivenByRows(control) || (isOutputControl(control) && control.rows?.length)
    ? (control.targets ?? [])
    : targetsOf(control);

/**
 * The control with the dropped target added. On a fader or knob a group,
 * fixture or effect gets its first row from the server, which must find no
 * behaviour of before the rows: a group drives Intensity (FR-1221).
 */
// @req FR-1221, FR-1234
function withDropped(control: Control, link: Link): Control {
  const changed = withLinks(control, [...ownTargets(control), link]);
  const level = control.kind === "Fader" || control.kind === "Knob";
  if (!level || !["Group", "Fixture", "Effect"].includes(link.type)) return changed;
  const { behaviour: _behaviour, attribute: _attribute, sends: _sends, ...rest } = changed;
  void _behaviour;
  void _attribute;
  void _sends;
  return rest;
}

/** Replaces control `at` of the page by `control` if it fits whole on free cells. */
function replaceControl(layout: Layout, index: number, at: number, control: Control): Edit {
  const page = layout.pages[index];
  if (!page?.controls[at]) return refuse(layout, "There is no such control.");
  if (!fits(page, control, at)) {
    return refuse(layout, `“${labelOf(control)}” does not fit there.`);
  }
  const controls = page.controls.map((c, i) => (i === at ? control : c));
  return {
    layout: withPage(layout, index, { ...page, controls }),
    error: null,
    page: index,
    selected: at,
  };
}

/** Moves a control with its top-left cell to x, y if it fits there, else leaves it (FR-394). */
// @req FR-394
export function moveControlTo(
  layout: Layout,
  index: number,
  at: number,
  x: number,
  y: number,
): Edit {
  const control = layout.pages[index]?.controls[at];
  if (!control) return refuse(layout, "There is no such control.");
  return replaceControl(layout, index, at, { ...control, x, y });
}

/** Makes a control one cell wider/narrower (dw) or higher/lower (dh) if it stays on free cells of the grid (FR-1622). */
// @req FR-1622
export function resizeControlBy(
  layout: Layout,
  index: number,
  at: number,
  dw: number,
  dh: number,
): Edit {
  const control = layout.pages[index]?.controls[at];
  if (!control) return refuse(layout, "There is no such control.");
  return replaceControl(layout, index, at, { ...control, w: control.w + dw, h: control.h + dh });
}

/** The control with these targets; those of a button with lists change its actions. */
function withLinks(control: Control, targets: Link[]): Control {
  return hasActions(control)
    ? withTargets(control, targets)
    : { ...control, link: undefined, targets };
}

/**
 * The control with a change applied. Targets and send amounts of a button
 * with action lists change the actions concerned.
 */
// @req FR-1054
function changed(control: Control, change: Partial<Control>): Control {
  const operates = "targets" in change || "sends" in change;
  // The lists themselves are written as they are (FR-1070).
  if ("press" in change || !hasActions(control) || !operates) return { ...control, ...change };
  const { targets, link: _link, sends, ...rest } = change;
  void _link;
  const next = { ...(targets ? withTargets(control, targets) : control), ...rest };
  if (!("sends" in change) || !next.press) return next;
  // A send amount is the level of a flashed channel.
  const level = (universe: number, channel: number) =>
    sends?.find((s) => s.target === `channel:${universe}.${channel}`)?.amount ?? 100;
  const press = next.press.map((a) =>
    a.type === "FlashChannel" ? { ...a, level: level(a.universe, a.channel) } : a,
  );
  return { ...next, press };
}

/** Changes settings of a control that do not move it (label, colour, targets, behaviour …). */
// @req FR-389, FR-396
export function updateControl(
  layout: Layout,
  index: number,
  at: number,
  change: Partial<Omit<Control, "x" | "y" | "w" | "h" | "name">>,
): Edit {
  const control = layout.pages[index]?.controls[at];
  if (!control) return refuse(layout, "There is no such control.");
  return replaceControl(layout, index, at, changed(control, change));
}

/** Sets the label of a control; an empty label shows the name of its first target (FR-396). */
// @req FR-396
export function setLabel(layout: Layout, index: number, at: number, label: string): Edit {
  const control = layout.pages[index]?.controls[at];
  if (!control) return refuse(layout, "There is no such control.");
  const { label: _old, ...rest } = control;
  void _old;
  const next: Control = label.trim() === "" ? rest : { ...rest, label };
  return replaceControl(layout, index, at, next);
}

/** Sets one of the six control colours, or none to follow the first target (FR-396). */
// @req FR-396
export function setColour(
  layout: Layout,
  index: number,
  at: number,
  colour: ControlColour | null,
): Edit {
  const control = layout.pages[index]?.controls[at];
  if (!control) return refuse(layout, "There is no such control.");
  const { colour: _old, ...rest } = control;
  void _old;
  return replaceControl(layout, index, at, colour ? { ...rest, colour } : rest);
}

/** Removes target `t` from the targets of a control. */
export function removeTarget(layout: Layout, index: number, at: number, t: number): Edit {
  const control = layout.pages[index]?.controls[at];
  if (!control) return refuse(layout, "There is no such control.");
  const targets = ownTargets(control).filter((_, i) => i !== t);
  return replaceControl(layout, index, at, withLinks(control, targets));
}

/** Places a copy on the first free place where it fits, row by row from the top left, and selects it (FR-397). */
// @req FR-397
export function duplicateControl(layout: Layout, index: number, at: number): Edit {
  const page = layout.pages[index];
  const control = page?.controls[at];
  if (!page || !control) return refuse(layout, "There is no such control.");
  const { columns, rows } = pageSize(page);
  for (let y = 1; y <= rows; y++) {
    for (let x = 1; x <= columns; x++) {
      const rect = { x, y, w: control.w, h: control.h };
      if (!fits(page, rect)) continue;
      const copy: Control = {
        ...plain(control),
        ...rect,
        name: uniqueName(
          control.name,
          layout.pages.flatMap((p) => p.controls.map((c) => c.name)),
        ),
      };
      delete copy.linked;
      const controls = [...page.controls, copy];
      return {
        layout: withPage(layout, index, { ...page, controls }),
        error: null,
        page: index,
        selected: controls.length - 1,
      };
    }
  }
  return refuse(layout, `There is no free place for a copy of “${labelOf(control)}”.`);
}

/** Removes a control at once and frees its cells; its targets stay as they are (FR-398). */
// @req FR-398, FR-719
export function deleteControl(layout: Layout, index: number, at: number): Edit {
  const page = layout.pages[index];
  if (!page?.controls[at]) return refuse(layout, "There is no such control.");
  const controls = page.controls.filter((_, i) => i !== at);
  return { layout: withPage(layout, index, { ...page, controls }), error: null, page: index };
}

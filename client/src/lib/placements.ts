// Linked copies of a control (FR-717 to FR-720): placements are controls with
// `linked` and the same name, on any page of any layout. They share
// everything but position and size; being named alike they are one source.
import type { Control } from "../protocol/Control";
import type { Layout } from "../protocol/Layout";
import { pageSize, fits, labelOf } from "./pages";

interface Placement {
  layout: Layout;
  page: number;
  control: Control;
}

function all(layouts: Layout[]): Placement[] {
  return layouts.flatMap((layout) =>
    layout.pages.flatMap((p, page) => p.controls.map((control) => ({ layout, page, control }))),
  );
}

function placements(layouts: Layout[], name: string): Placement[] {
  return all(layouts).filter((p) => p.control.linked && p.control.name === name);
}

/** The number of placements of a control; 1 for a control that is not linked. */
export function placementCount(layouts: Layout[], control: Control): number {
  return control.linked ? Math.max(1, placements(layouts, control.name).length) : 1;
}

/**
 * The pages of the placements of the linked control `name`, each once; with
 * the layout in front where they lie in more than one. Empty for a control
 * with fewer than two placements (FR-720).
 */
// @req FR-720
export function pageNames(layouts: Layout[], name: string): string[] {
  const found = placements(layouts, name);
  if (found.length < 2) return [];
  const several = new Set(found.map((p) => p.layout.name)).size > 1;
  const names = found.map((p) => {
    const page = p.layout.pages[p.page]?.name ?? "";
    // A page named after its layout needs no prefix.
    return several && !page.startsWith(p.layout.name) ? `${p.layout.name} › ${page}` : page;
  });
  return [...new Set(names)];
}

function renamed(layouts: Layout[], match: (c: Control) => boolean, name: string): Layout[] {
  return layouts.map((l) => ({
    ...l,
    pages: l.pages.map((p) => ({
      ...p,
      controls: p.controls.map((c) => (match(c) ? { ...c, name } : c)),
    })),
  }));
}

function freeName(layouts: Layout[], base: string): string {
  const taken = new Set(all(layouts).map((p) => p.control.name));
  let n = 2;
  while (taken.has(`${base} ${n}`)) n += 1;
  return `${base} ${n}`;
}

function changedOf(before: Layout[], after: Layout[]): Layout[] {
  return after.filter((l, i) => JSON.stringify(l) !== JSON.stringify(before[i]));
}

/** What placing a linked copy changes; with `error`, nothing. */
export interface LinkedCopy {
  layouts: Layout[];
  error: string | null;
  /** The name the control has afterwards. */
  name: string;
}

/**
 * Places control `at` of page `page` of the layout `from` also on page
 * `toPage` of the layout `to`, at the first free place where it fits. A
 * control whose name an unrelated control has is renamed first, so that
 * placements are never mistaken for it.
 */
// @req FR-717
export function linkedCopy(
  layouts: Layout[],
  from: string,
  page: number,
  at: number,
  to: string,
  toPage: number,
): LinkedCopy {
  const source = layouts.find((l) => l.name === from)?.pages[page]?.controls[at];
  const target = layouts.find((l) => l.name === to)?.pages[toPage];
  const refuse = (error: string): LinkedCopy => ({ layouts: [], error, name: source?.name ?? "" });
  if (!source || !target) return refuse("There is no such control or page.");
  let rect: { x: number; y: number; w: number; h: number } | undefined;
  const { columns, rows } = pageSize(target);
  for (let y = 1; y <= rows && !rect; y++) {
    for (let x = 1; x <= columns && !rect; x++) {
      if (fits(target, { x, y, w: source.w, h: source.h })) {
        rect = { x, y, w: source.w, h: source.h };
      }
    }
  }
  if (!rect) return refuse(`There is no free place for a copy of “${labelOf(source)}”.`);

  const own = (c: Control) => c === source || (!!source.linked && !!c.linked);
  const isPlacement = (c: Control) => c.name === source.name && own(c);
  const taken = all(layouts).some((p) => p.control.name === source.name && !isPlacement(p.control));
  const name = taken ? freeName(layouts, source.name) : source.name;
  const linked = layouts.map((l) => ({
    ...l,
    pages: l.pages.map((p) => ({
      ...p,
      controls: p.controls.map((c) => (isPlacement(c) ? { ...c, name, linked: true } : c)),
    })),
  }));
  const copy: Control = {
    ...(JSON.parse(JSON.stringify(source)) as Control),
    ...rect,
    name,
    linked: true,
  };
  const after = linked.map((l) =>
    l.name !== to
      ? l
      : {
          ...l,
          pages: l.pages.map((p, i) =>
            i === toPage ? { ...p, controls: [...p.controls, copy] } : p,
          ),
        },
  );
  return { layouts: changedOf(layouts, after), error: null, name };
}

/** Everything placements share, as a comparable text. */
function content(control: Control): string {
  const { x: _x, y: _y, w: _w, h: _h, ...rest } = control;
  void [_x, _y, _w, _h];
  return JSON.stringify(rest, Object.keys(rest).sort());
}

function shared(from: Control, to: Control): Control {
  return { ...from, x: to.x, y: to.y, w: to.w, h: to.h };
}

/**
 * The layouts to save after an edit turned one of `layouts` into `after`: a
 * change at one placement goes to all of them (FR-718), and a new control
 * gets no name that a linked control elsewhere has.
 */
// @req FR-718
export function shareEdit(layouts: Layout[], after: Layout): Layout[] {
  const before = layouts.find((l) => l.name === after.name);
  if (!before) return [after];
  let next = layouts.map((l) => (l === before ? after : l));
  const old = before.pages.flatMap((p) => p.controls);
  for (const control of after.pages.flatMap((p) => p.controls)) {
    const earlier = old.filter((c) => c.name === control.name);
    if (control.linked) {
      if (earlier.length === 0 || earlier.some((c) => content(c) === content(control))) continue;
      next = next.map((l) => ({
        ...l,
        pages: l.pages.map((p) => ({
          ...p,
          controls: p.controls.map((c) =>
            c.linked && c.name === control.name ? shared(control, c) : c,
          ),
        })),
      }));
    } else if (earlier.length === 0 && placements(layouts, control.name).length > 0) {
      next = renamed(
        next,
        (c) => !c.linked && c.name === control.name,
        freeName(next, control.name),
      );
    }
  }
  const result = next.filter(
    (l, i) => l.name === after.name || JSON.stringify(l) !== JSON.stringify(layouts[i]),
  );
  return result;
}

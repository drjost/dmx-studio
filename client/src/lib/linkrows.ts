// Link rows of XY pads and colour mixers for the Link panel of before them
// (ADR-0136): the server keeps what they drive on `rows`, their panel still
// reads and writes targets and send amounts. This adapter translates both
// ways, until their panel shows the rows (FR-1239); delete it then. Faders and
// knobs show their rows and need no adapter.

import type { Control } from "../protocol/Control";
import type { Layout } from "../protocol/Layout";
import type { Link } from "../protocol/Link";
import type { LinkRow } from "../protocol/LinkRow";

const ADAPTED = ["PositionPad", "ColourMixer"];

const same = (a: Link, b: Link) => JSON.stringify(a) === JSON.stringify(b);

/** The key of a target in `sends`, as the target picker names it. */
function sendKey(t: Link): string | undefined {
  if (t.type === "Group") return `group:${t.name}`;
  if (t.type === "Fixture") return `fixture:${String(t.fixture)}`;
  return undefined;
}

/** The targets and send amounts that the rows amount to. */
function summary(rows: LinkRow[]) {
  const targets: Link[] = [];
  const sends: { target: string; amount: number }[] = [];
  for (const row of rows) {
    if (targets.some((t) => same(t, row.target))) continue;
    targets.push(row.target);
    const key = sendKey(row.target);
    if (key !== undefined && row.send !== undefined) sends.push({ target: key, amount: row.send });
  }
  return { targets, sends };
}

/** A control as the panel of before the rows reads it; it keeps its rows. */
function shown(control: Control): Control {
  const rows = control.rows;
  if (!rows?.length || !ADAPTED.includes(control.kind)) return control;
  const s = summary(rows);
  const out: Control = { ...control, targets: [...s.targets, ...(control.targets ?? [])] };
  if (s.sends.length > 0) out.sends = s.sends;
  return out;
}

/** The row with a send amount chosen in the old panel. */
function changed(row: LinkRow, control: Control, was: ReturnType<typeof summary>): LinkRow {
  const key = sendKey(row.target);
  const amount = (list: { target: string; amount: number }[]) =>
    list.find((s) => s.target === key)?.amount ?? 100;
  const send = amount(control.sends ?? []);
  return send === amount(was.sends) ? row : { ...row, send };
}

/** A control as the server reads it: rows, and only the targets that have none yet. */
function sent(control: Control): Control {
  const rows = control.rows;
  if (!rows?.length || !ADAPTED.includes(control.kind)) return control;
  const was = summary(rows);
  const targets = control.targets ?? [];
  const rest = { ...control };
  delete rest.sends;
  return {
    ...rest,
    targets: targets.filter((t) => !rows.some((r) => same(r.target, t))),
    rows: rows
      .filter((r) => targets.some((t) => same(t, r.target)))
      .map((r) => changed(r, control, was)),
  };
}
function eachControl(layout: Layout, f: (control: Control) => Control): Layout {
  if (!layout.pages.some((p) => p.controls.some((c) => c.rows?.length))) return layout;
  return {
    ...layout,
    pages: layout.pages.map((p) => ({ ...p, controls: p.controls.map(f) })),
  };
}

export const shownLayout = (layout: Layout): Layout => eachControl(layout, shown);

export const sentLayout = (layout: Layout): Layout => eachControl(layout, sent);

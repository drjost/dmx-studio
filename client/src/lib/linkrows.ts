// Link rows for the Link panel of before them (ADR-0136): the server keeps what
// a fader, knob, XY pad or colour mixer drives on `rows`, the panel still reads
// and writes targets with one behaviour, attribute and send amounts. This
// adapter translates both ways, so that the old panel keeps working until the
// panel of rows (FR-1234) takes its place; delete it then.

import type { Behaviour } from "../protocol/Behaviour";
import type { Control } from "../protocol/Control";
import type { Layout } from "../protocol/Layout";
import type { Link } from "../protocol/Link";
import type { LinkRow } from "../protocol/LinkRow";
import type { RowDrive } from "../protocol/RowDrive";

const ADAPTED = ["Fader", "Knob", "PositionPad", "ColourMixer"];

/** Whether the server drives the targets of this fader or knob from its rows. */
export const drivenByRows = (control: Control): boolean =>
  (control.kind === "Fader" || control.kind === "Knob") && (control.rows?.length ?? 0) > 0;

const same = (a: Link, b: Link) => JSON.stringify(a) === JSON.stringify(b);

/** The key of a target in `sends`, as the target picker names it. */
function sendKey(t: Link): string | undefined {
  if (t.type === "Group") return `group:${t.name}`;
  if (t.type === "Fixture") return `fixture:${String(t.fixture)}`;
  if (t.type === "GroupChannel") return `groupchannel:${t.group}/${t.channel}`;
  if (t.type === "Channel") return `channel:${String(t.universe)}.${String(t.channel)}`;
  return undefined;
}

function behaviourOfDrive(drive: RowDrive): Behaviour {
  if (drive.to === "Speed" || drive.to === "Size" || drive.to === "ChannelValue") return drive.to;
  return drive.to === "Attribute" ? "Attribute" : "Level";
}

/** The targets, behaviour, attribute and send amounts that the rows amount to. */
function summary(rows: LinkRow[]) {
  const targets: Link[] = [];
  const sends: { target: string; amount: number }[] = [];
  for (const row of rows) {
    if (targets.some((t) => same(t, row.target))) continue;
    targets.push(row.target);
    const key = sendKey(row.target);
    if (key !== undefined && row.send !== undefined) sends.push({ target: key, amount: row.send });
  }
  const first = rows[0]?.drive;
  return {
    targets,
    sends,
    behaviour: first && behaviourOfDrive(first),
    attribute: first?.to === "Attribute" ? first.attribute : undefined,
  };
}

/** A control as the panel of before the rows reads it; it keeps its rows. */
function shown(control: Control): Control {
  const rows = control.rows;
  if (!rows?.length || !ADAPTED.includes(control.kind)) return control;
  const s = summary(rows);
  const out: Control = { ...control, targets: [...s.targets, ...(control.targets ?? [])] };
  if (s.sends.length > 0) out.sends = s.sends;
  if (control.kind === "Fader" || control.kind === "Knob") {
    if (s.behaviour) out.behaviour = s.behaviour;
    if (s.attribute) out.attribute = s.attribute;
  }
  return out;
}

/** The row with a behaviour or attribute chosen in the old panel. */
function changed(row: LinkRow, control: Control, was: ReturnType<typeof summary>): LinkRow {
  let { drive } = row;
  const target = row.target.type;
  if (control.behaviour !== was.behaviour) {
    if (target === "Effect" && (control.behaviour === "Speed" || control.behaviour === "Size")) {
      drive = { to: control.behaviour };
    } else if (target === "GroupChannel" || target === "Channel") {
      drive = { to: control.behaviour === "ChannelValue" ? "ChannelValue" : "Value" };
    } else if (target === "Group" || target === "Fixture") {
      drive = { to: "Attribute", attribute: control.attribute ?? "Intensity" };
    }
  } else if (control.attribute !== was.attribute && drive.to === "Attribute") {
    drive = { to: "Attribute", attribute: control.attribute ?? "Intensity" };
  }
  const key = sendKey(row.target);
  const amount = (list: { target: string; amount: number }[]) =>
    list.find((s) => s.target === key)?.amount ?? 100;
  const send = amount(control.sends ?? []);
  return { ...row, drive, ...(send === amount(was.sends) ? {} : { send }) };
}

/** A control as the server reads it: rows, and only the targets that have none yet. */
function sent(control: Control): Control {
  const rows = control.rows;
  if (!rows?.length || !ADAPTED.includes(control.kind)) return control;
  const was = summary(rows);
  const targets = control.targets ?? [];
  const rest = { ...control };
  delete rest.behaviour;
  delete rest.attribute;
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

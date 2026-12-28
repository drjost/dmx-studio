// What the link rows of a fader or knob amount to (ADR-0136), for the places
// that ask which targets a control has or how it acts. Free of the DOM and of
// the other modules, so that all of them can use it.
import type { Attribute } from "../protocol/Attribute";
import type { Behaviour } from "../protocol/Behaviour";
import type { Control } from "../protocol/Control";
import type { Link } from "../protocol/Link";
import type { LinkRow } from "../protocol/LinkRow";

/** Whether the server drives the targets of this fader or knob from its rows. */
export const drivenByRows = (control: Control): boolean =>
  (control.kind === "Fader" || control.kind === "Knob") && (control.rows?.length ?? 0) > 0;

export const sameTarget = (a: Link, b: Link) => JSON.stringify(a) === JSON.stringify(b);

/** The targets of the rows, each once, in the order of the rows. */
export function rowTargets(rows: LinkRow[]): Link[] {
  return rows
    .map((r) => r.target)
    .filter((t, i, all) => all.findIndex((other) => sameTarget(other, t)) === i);
}

/** How a fader or knob with rows acts: as its first row says (FR-1237). */
export function rowBehaviour(control: Control): Behaviour {
  const drive = control.rows?.[0]?.drive.to;
  if (drive === "Speed" || drive === "Size") return drive;
  if (drive === "ChannelValue") {
    return control.kind === "Fader" && control.rows?.length === 1 ? "ChannelValue" : "Level";
  }
  return drive === "Attribute" ? "Attribute" : "Level";
}

/** The attribute a control drives: that of its first row, else the one set on it. */
export function attributeOf(control: Control): Attribute | undefined {
  if (!drivenByRows(control)) return control.attribute;
  const drive = control.rows?.[0]?.drive;
  return drive?.to === "Attribute" ? drive.attribute : undefined;
}

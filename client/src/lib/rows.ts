// What the link rows of a fader or knob amount to (ADR-0136), for the places
// that ask which targets a control has or how it acts. Free of the DOM and of
// the other modules, so that all of them can use it.
import type { Attribute } from "../protocol/Attribute";
import type { Behaviour } from "../protocol/Behaviour";
import type { Control } from "../protocol/Control";
import type { Link } from "../protocol/Link";
import type { LinkRow } from "../protocol/LinkRow";
import type { RowOutput } from "../protocol/RowOutput";

/** Whether the server drives the targets of this fader or knob from its rows. */
export const drivenByRows = (control: Control): boolean =>
  (control.kind === "Fader" || control.kind === "Knob") && (control.rows?.length ?? 0) > 0;

export const sameTarget = (a: Link, b: Link) => JSON.stringify(a) === JSON.stringify(b);

/** Whether the control is an XY pad or colour mixer, whose targets stand on output rows. */
// @req FR-1239
export const isOutputControl = (control: Control): boolean =>
  control.kind === "PositionPad" || control.kind === "ColourMixer";

/**
 * Whether the server feeds rows from outputs of this control: an XY pad, a
 * colour mixer or the white, amber and UV of a colour picker.
 */
// @req FR-1239, FR-1245
export const hasOutputRows = (control: Control): boolean =>
  (isOutputControl(control) || control.kind === "ColourPicker") && (control.rows?.length ?? 0) > 0;

/** The outputs of a control that its rows can name, as the server lists them. */
// @req FR-1239, FR-1245
export function outputsOf(control: Control): RowOutput[] {
  if (control.kind === "PositionPad") return ["X", "Y"];
  const parts: Record<string, RowOutput[]> = {
    Rgb: [],
    Rgbw: ["White"],
    Rgba: ["Amber"],
    Rgbaw: ["White", "Amber"],
    RgbawUv: ["White", "Amber", "Uv"],
  };
  const extra = parts[control.mixer ?? "Rgb"] ?? [];
  if (control.kind === "ColourPicker") return extra;
  return control.kind === "ColourMixer" ? ["Red", "Green", "Blue", ...extra] : [];
}

/** The short name of an output on a row: R, G, B, W, A, UV, X or Y. */
export const outputName = (output: RowOutput): string =>
  ({ X: "X", Y: "Y", Red: "R", Green: "G", Blue: "B", White: "W", Amber: "A", Uv: "UV" })[output];

/** The targets of the rows, each once, in the order of the rows. */
export function rowTargets(rows: LinkRow[]): Link[] {
  return rows
    .map((r) => r.target)
    .filter((t, i, all) => all.findIndex((other) => sameTarget(other, t)) === i);
}

/** How a fader or knob with rows acts: as its first row says (FR-1589). */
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

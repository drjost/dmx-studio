// The name the operator sees for a Live control as a source: its label, or
// its internal name where the label is blank. Commands keep the internal name.
import type { Control } from "../protocol/Control";
import type { State } from "../protocol/State";

// @req FR-396
export function shownName(control: Pick<Control, "name" | "label">): string {
  return control.label?.trim() || control.name;
}

/** The shown name of the control `name`; `name` itself where no page holds it. */
// @req FR-396
export function shownNameOf(show: State | undefined, name: string): string {
  const control = (show?.layouts ?? [])
    .flatMap((l) => l.pages)
    .flatMap((p) => p.controls)
    .find((c) => c.name === name);
  return control ? shownName(control) : name;
}

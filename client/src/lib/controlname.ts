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

/**
 * Names the controls that feed effect inputs, by internal name: the shown
 * name, with the internal name behind it where another control an input can
 * take shows the same, as "Speed (Rainbow Speed)". Make it once per list.
 */
// @req FR-396, FR-961, FR-982, FR-990, FR-1232
export function inputControlNames(show: State): (name: string) => string {
  const shown = new Map<string, string>();
  const users = new Map<string, Set<string>>();
  for (const c of (show.layouts ?? []).flatMap((l) => l.pages).flatMap((p) => p.controls)) {
    // A linked control lies on several pages under one name.
    if (!shown.has(c.name)) shown.set(c.name, shownName(c));
    // The kinds of `faderNames` and `buttonNames`.
    if (c.kind !== "Fader" && c.kind !== "Knob" && c.kind !== "Button") continue;
    const text = shownName(c);
    users.set(text, (users.get(text) ?? new Set()).add(c.name));
  }
  return (name) => {
    const text = shown.get(name) ?? name;
    const same = users.get(text);
    const others = (same?.size ?? 0) - (same?.has(name) ? 1 : 0);
    return text !== name && others > 0 ? `${text} (${name})` : text;
  };
}

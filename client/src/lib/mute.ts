// The mute of a Live control or an effect instance as a source of the mix
// (ADR-0137): which controls are sources, what is muted and the commands.
import type { ClientMessage } from "../protocol/ClientMessage";
import type { Control } from "../protocol/Control";
import type { State } from "../protocol/State";

/**
 * Whether the control sends values to output channels or effect inputs
 * (FR-1278). Buttons, displays, group masters and Speed or Size rows are no
 * sources.
 */
// @req FR-1278, FR-1282
export function isSource(show: State, control: Control): boolean {
  if (control.kind === "Button" || control.kind === "Label") return false;
  const rows = control.rows ?? [];
  const sends = rows.some((r) => !["GroupMaster", "Speed", "Size"].includes(r.drive.to));
  if (sends) return true;
  const targets = control.targets ?? [];
  if (control.kind === "ColourGrid" && targets.length > 0) return true;
  const colour = targets.some((t) => t.type === "GroupChannel" && t.channel === "Colour");
  if (control.kind === "ColourPicker" && colour) return true;
  return (show.effects?.instances ?? []).some((i) =>
    Object.values(i.inputs ?? {}).some((c) => c.from === "Control" && c.control === control.name),
  );
}

/** The command that mutes or unmutes a control. */
export const controlMute = (control: string, on: boolean): ClientMessage => ({
  type: "SetControlMute",
  control,
  on,
});

/** The command that mutes or unmutes an effect instance. */
export const effectMute = (instance: string, on: boolean): ClientMessage => ({
  type: "SetEffectMute",
  instance,
  on,
});

/** The source of a name, as a Mute toggle shows and changes it. */
export interface SourceMute {
  name: string;
  muted: boolean;
  toggle: ClientMessage;
}

/**
 * The mute of the control `name`; none for a button, a name no page holds or
 * a control whose rows only drive a group master, Speed or Size, which a mute
 * would not change (FR-1278). A mute that is on can always be switched off.
 */
// @req FR-1281, FR-1278
export function muteOfControl(show: State, name: string): SourceMute | undefined {
  const found = show.layouts
    .flatMap((l) => l.pages)
    .flatMap((p) => p.controls)
    .find((c) => c.name === name);
  if (!found || found.kind === "Button" || found.kind === "Label") return undefined;
  const rowsOnly = (found.rows ?? []).length > 0 && !isSource(show, found);
  if (rowsOnly && !found.muted) return undefined;
  const muted = found.muted ?? false;
  return { name, muted, toggle: controlMute(name, !muted) };
}

/** The mute of the effect instance `name`. */
// @req FR-1281, FR-1283
export function muteOfEffect(show: State, name: string): SourceMute | undefined {
  const found = show.effects?.instances?.find((i) => i.name === name);
  if (!found) return undefined;
  const muted = found.muted ?? false;
  return { name, muted, toggle: effectMute(name, !muted) };
}

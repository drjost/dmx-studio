// The mute of a Live control or an effect instance as a source of the mix
// (ADR-0137): which controls are sources, what is muted and the commands.
import type { ClientMessage } from "../protocol/ClientMessage";
import type { Control } from "../protocol/Control";
import type { State } from "../protocol/State";
import { shownName } from "./controlname";
import { isDisplay } from "./displays";

/**
 * Whether the control sends values to output channels or effect inputs
 * (FR-1278). Buttons, displays, group masters and Speed or Size rows are no
 * sources.
 */
// @req FR-1278, FR-1282, FR-1540
export function isSource(show: State, control: Control): boolean {
  if (["Button", "SceneList", "ColourRow", "Label"].includes(control.kind) || isDisplay(control))
    return false;
  const rows = control.rows ?? [];
  const sends =
    ["Fader", "Knob", "PositionPad", "ColourMixer", "ColourPicker"].includes(control.kind) &&
    rows.some((r) => !["GroupMaster", "Speed", "Size"].includes(r.drive.to));
  if (sends) return true;
  const targets = control.targets ?? [];
  if (control.kind === "ColourGrid" && targets.length > 0) return true;
  const colour = targets.some((t) => t.type === "GroupChannel" && t.channel === "Colour");
  if (control.kind === "ColourPicker" && colour) return true;
  return (show.effects?.instances ?? []).some((i) =>
    Object.values(i.inputs ?? {}).some((c) => c.from === "Control" && c.control === control.name),
  );
}

/** Whether the control is connected as a master of an output channel. */
// @req FR-1602
export const isMaster = (show: State, control: string): boolean =>
  (show.masters ?? []).some((m) => m.input.from === "Control" && m.input.control === control);

/** Whether the control only dims: a master that is no source. */
// @req FR-1602
export const onlyMaster = (show: State, control: Control): boolean =>
  isMaster(show, control.name) && !isSource(show, control);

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

/** The mute of a source, as a Mute toggle shows and changes it. */
export interface SourceMute {
  /** The name shown, for a control its Live label; `toggle` has the internal name. */
  name: string;
  muted: boolean;
  /** Set for a control that is only a master: muted, it no longer dims. */
  master?: true;
  toggle: ClientMessage;
}

/**
 * The mute of the control `name`; none for a missing name, or for one that is
 * neither a source nor a master and has no press mute. A mute that is on can
 * always be switched off.
 */
// @req FR-396, FR-1281, FR-1278, FR-1466, FR-1540, FR-1602
export function muteOfControl(show: State, name: string): SourceMute | undefined {
  const found = show.layouts
    .flatMap((l) => l.pages)
    .flatMap((p) => p.controls)
    .find((c) => c.name === name);
  if (!found || found.kind === "Label" || isDisplay(found)) return undefined;
  const presses = ["Button", "SceneList", "ColourRow"].includes(found.kind);
  const master = onlyMaster(show, found);
  if (!presses && !master && !isSource(show, found) && !found.muted) return undefined;
  const muted = found.muted ?? false;
  return {
    name: shownName(found),
    muted,
    ...(master ? { master } : {}),
    toggle: controlMute(name, !muted),
  };
}

/** The mute of the effect instance `name`. */
// @req FR-1281, FR-1283
export function muteOfEffect(show: State, name: string): SourceMute | undefined {
  const found = show.effects?.instances?.find((i) => i.name === name);
  if (!found) return undefined;
  const muted = found.muted ?? false;
  return { name, muted, toggle: effectMute(name, !muted) };
}

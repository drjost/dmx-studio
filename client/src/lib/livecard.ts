// What a live control card shows besides its own control (UI prototype 2,
// board Live): the sub line with its targets, the value text of a fader, the
// dial of a knob and the colour of a mixer channel.
import { recalledScenes } from "./controls";
import { sceneSummary } from "./scenes";
import type { Behaviour } from "../protocol/Behaviour";
import type { Control } from "../protocol/Control";
import type { Link } from "../protocol/Link";
import type { State } from "../protocol/State";
import { behaviourOf, type MixerChannel } from "./controls";
import { fedSwitches } from "./effects";
import { colourOf, targetName, targetsOf, type DrawerTab } from "./pages";
import { hasActions } from "./actions";

/** The inputs of effect instances that read the position of a control ("Glow · Speed"). */
// @req FR-989
function fedInputs(control: Control, show?: State): string[] {
  // A button feeds only Switch inputs.
  // @req FR-846
  if (control.kind === "Button") {
    return show ? fedSwitches(show, control.name).map((s) => `${s.instance} · ${s.input}`) : [];
  }
  return (show?.effects?.instances ?? []).flatMap((instance) =>
    Object.entries(instance.inputs ?? {}).flatMap(([input, from]) =>
      from?.from === "Control" && from.control === control.name
        ? [`${instance.name} · ${input}`]
        : [],
    ),
  );
}

/** Whether a control operates anything: a target, or an input of an instance. */
// @req FR-989
export function isLinked(control: Control, show?: State): boolean {
  return (
    targetsOf(control).length > 0 || hasActions(control) || fedInputs(control, show).length > 0
  );
}

function recalledScene(control: Control, show?: State) {
  const [name] = recalledScenes(control);
  return show?.scenes.find((s) => s.name === name);
}

/** The targets of a control in one line ("Back chase + Strobe"); "Not linked" without targets. */
// @req FR-393, FR-400
export function subText(control: Control, show?: State): string {
  const targets = targetsOf(control);
  if (control.kind === "Label" && targets.length === 0) return "";
  // A fader with targets shows them alone; a button also the inputs it switches.
  const fed = targets.length === 0 || control.kind === "Button" ? fedInputs(control, show) : [];
  // @req FR-1137: a button of a scene that is not current says what it holds.
  const scene = control.kind === "Button" ? recalledScene(control, show) : undefined;
  if (scene && show?.current_scene !== scene.name) return sceneSummary(scene);
  const named = [...targets.map((t) => targetName(t, show)), ...fed].join(" + ");
  if (named) return named;
  // A button whose actions name nothing, such as "Tap tempo".
  return hasActions(control) ? "Actions" : idleText(control.kind);
}

/** What a control without a target says. */
// @req FR-1476
export function idleText(kind: Control["kind"]): string {
  return kind === "Button" ? "No target or action" : "No target";
}

/** The value a fader shows: the attribute in front for the behaviour Attribute (FR-401). */
// @req FR-401
export function valueText(control: Control, level: number, withAttribute = true): string {
  const n = Math.round(level);
  if (withAttribute && behaviourOf(control) === "Attribute" && control.attribute) {
    return `${control.attribute} ${String(n)}%`;
  }
  return `${String(n)}%`;
}

/** The dial of a knob: the length of the arc (of 89.5, the 270 degrees of the dial) and the end of its needle. */
// @req FR-402
export function dial(level: number, travel = 100): { arc: string; x: number; y: number } {
  const value = Math.max(0, Math.min(100, (level / travel) * 100));
  const angle = ((225 - value * 2.7) * Math.PI) / 180;
  return {
    arc: `${((value / 100) * 89.5).toFixed(1)} 200`,
    x: Number((24 + Math.cos(angle) * 13).toFixed(1)),
    y: Number((24 - Math.sin(angle) * 13).toFixed(1)),
  };
}

/** The colour of a mixer channel and its short name (FR-407). */
// @req FR-407
export const MIXER_LOOK: Record<MixerChannel, { colour: string; letter: string }> = {
  Red: { colour: "var(--attr-red)", letter: "R" },
  Green: { colour: "var(--attr-green)", letter: "G" },
  Blue: { colour: "var(--attr-blue)", letter: "B" },
  White: { colour: "var(--attr-white)", letter: "W" },
  Amber: { colour: "var(--attr-amber)", letter: "A" },
  UV: { colour: "var(--attr-uv)", letter: "UV" },
};

/** The colour a mixer makes of its channels (0 to 255 each), as a CSS colour. */
// @req FR-407
export function mixerColour(values: Partial<Record<MixerChannel, number>>): string {
  const v = (c: MixerChannel) => (values[c] ?? 0) / 255;
  const parts = [
    v("Red") + v("Amber") + v("White") * 0.9 + v("UV") * 0.3,
    v("Green") + v("Amber") * 0.55 + v("White") * 0.9,
    v("Blue") + v("White") * 0.9 + v("UV") * 0.8,
  ];
  return `rgb(${parts.map((p) => String(Math.round(Math.min(1, p) * 255))).join(",")})`;
}

/** The colour a hue (degrees) and a radius (0 to 1) of the colour wheel make. */
// @req FR-404
export function wheelColour(hue: number, radius: number): string {
  return `hsl(${String(Math.round(hue))},${String(Math.round(radius * 100))}%,${String(Math.round(100 - radius * 50))}%)`;
}

/** The colour mark and the hint of a drawer chip: what a drop of it creates (FR-388, FR-390, FR-391). */
// @req FR-388
export function chipLook(
  tab: DrawerTab,
  size?: { w: number; h: number },
): { colour: string; hint: string } {
  switch (tab) {
    case "Controls":
      return {
        colour: "var(--text)",
        hint: size ? `${String(size.w)}×${String(size.h)}` : "empty",
      };
    case "Scenes":
      return { colour: "var(--kind-scene)", hint: "→ button" };
    case "Effects":
      return { colour: "var(--kind-effect)", hint: "→ toggle" };
    case "Groups":
      return { colour: "var(--kind-group-channel)", hint: "→ fader" };
    case "Palettes":
      return { colour: "var(--kind-palette)", hint: "→ colour row" };
    case "Functions":
      return { colour: "var(--muted)", hint: "→ button" };
  }
}

/** The help line under a behaviour in the Link panel (FR-399, FR-401, FR-402). */
// @req FR-399, FR-401, FR-402
export const BEHAVIOUR_HELP: Record<Behaviour, string> = {
  Go: "Recall the scene, start the effect.",
  Toggle: "Press to switch on, press again to switch off.",
  Flash: "Active only while held down.",
  Level: "Scales the intensity of the targets (scene, group).",
  Attribute: "Sets one attribute of the group, e.g. red, white or zoom.",
  Speed: "Speed of the running effects, 0–200%.",
  Size: "How strongly the running effects count, 0–100%.",
  Palette: "Makes the palette the master palette.",
  ChannelValue: "Shows and sets the value of its one channel, like every such fader of it.",
};

/** What a kind of target is, in words, under its name in the Link panel (FR-393). */
// @req FR-393
export function typeName(link: Link): string {
  switch (link.type) {
    case "Scene":
      return "Scene";
    case "Effect":
      return "Effect";
    case "Palette":
      return "Palette";
    case "MasterPalette":
      return "Master palette";
    case "Function":
      return "Function";
    case "Group":
      return "Group master";
    case "GroupChannel":
      return "Group channel";
    case "Channel":
      return "Channel";
    case "Fixture":
      return "Fixture";
    case "Attribute":
      return "Attribute";
    case "Blackout":
      return "Blackout";
    case "Freeze":
      return "Freeze";
    case "Flash":
      return "Flash";
    case "Button":
      return "Live button";
    case "Crossfader":
      return "Crossfader";
    case "Clip":
      return "Session clip";
    case "Row":
      return "Session row";
    case "StopColumn":
      return "Session stop";
  }
}

/** The colour mark of a target of a control, as in the drawer (board Live). */
export function targetColour(link: Link): string {
  return colourOf({ name: "", kind: "Button", x: 1, y: 1, w: 1, h: 1, targets: [link] });
}

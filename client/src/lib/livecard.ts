// What a live control card shows besides its own control (UI prototype 2,
// board Live): the sub line with its targets, the value text of a fader, the
// dial of a knob and the colour of a mixer channel.
import { buttonState, fixturesOf, mixerChannels, recalledScenes } from "./controls";
import { sceneSummary } from "./scenes";
import { isFlashAction, toActions } from "./actions";
import { DISPLAY_KINDS, isDisplay } from "./displays";
import { groupChannelLabel } from "./mixing";
import type { LinkRow } from "../protocol/LinkRow";
import type { Behaviour } from "../protocol/Behaviour";
import type { Control } from "../protocol/Control";
import type { Link } from "../protocol/Link";
import type { State } from "../protocol/State";
import { behaviourOf, type MixerChannel } from "./controls";
import { channelFunction, driveName, faceText } from "./linkpanel";
import { drivenByRows } from "./rows";
import { fedSwitches } from "./effects";
import { actionName, colourOf, targetName, targetsOf, type DrawerTab } from "./pages";
import { hasActions } from "./actions";
import { isMaster, isSource } from "./mute";
import { controlMasterTargets } from "./masters";

// @req FR-1596, FR-1602
function masterTargets(control: Control, show?: State): string[] {
  return show
    ? controlMasterTargets(show, control.name).map((target) =>
        target.type === "Group"
          ? target.group
          : (show.fixtures.find((fixture) => fixture.id === target.fixture)?.name ??
            `#${target.fixture}`),
      )
    : [];
}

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

/** Whether a control operates anything: a target, an effect input, or a master input. */
// @req FR-989, FR-1596, FR-1602
export function isLinked(control: Control, show?: State): boolean {
  return (
    targetsOf(control).length > 0 ||
    hasActions(control) ||
    fedInputs(control, show).length > 0 ||
    masterTargets(control, show).length > 0
  );
}

function recalledScene(control: Control, show?: State) {
  const [name] = recalledScenes(control);
  return show?.scenes.find((s) => s.name === name);
}

/** The targets of a control in one line ("Back chase + Strobe"); "No target" without targets. */
// @req FR-393, FR-400, FR-1602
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
  const masters = masterTargets(control, show);
  if (masters.length > 0) return `Master: ${masters.join(" + ")}`;
  // A button whose actions name nothing, such as "Tap tempo".
  return hasActions(control) ? "Actions" : idleText(control.kind);
}

/** What a control without a target says. */
// @req FR-1476
export function idleText(kind: Control["kind"]): string {
  return kind === "Button" ? "No target or action" : "No target";
}

/** The value a fader shows: the attribute in front for the behaviour Attribute (FR-401). */
// @req FR-1588, FR-1238
export function valueText(
  control: Control,
  level: number,
  withAttribute = true,
  show?: State,
): string {
  const n = Math.round(level);
  // With rows: the setting of the first one, on faders and knobs alike.
  if (show && drivenByRows(control)) return faceText(show, control, `${String(n)}%`);
  if (withAttribute && behaviourOf(control) === "Attribute" && control.attribute) {
    return `${control.attribute} ${String(n)}%`;
  }
  return `${String(n)}%`;
}

/** The dial of a knob: the length of the arc (of 89.5, the 270 degrees of the dial) and the end of its needle. */
// @req FR-1589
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
// @req FR-399, FR-1588, FR-1589
export const BEHAVIOUR_HELP: Record<Behaviour, string> = {
  Go: "Recall the scene, start the effect.",
  Toggle: "Press to switch on, press again to switch off.",
  Flash: "Active only while held down.",
  Level: "Sends a level to the targets (scene, group).",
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
      return "Group";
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

// ---- The unified card (FR-1430 to FR-1469, ADR-0151) ----

/** What the description place of a card says. */
export interface Description {
  text: string;
  /** Whether the operator typed it; a default shows in grey italics. */
  own: boolean;
}

/** The setting of a row as a fader or knob names it. */
function rowSetting(show: State, row: LinkRow): string {
  const { target, drive } = row;
  if (target.type === "GroupChannel") {
    return `${target.group} · ${groupChannelLabel(show, target.group, target.channel)}`;
  }
  if (drive.to === "Value" || drive.to === "ChannelValue") return channelFunction(show, target);
  const setting = drive.to === "Input" || drive.to === "Feed" ? drive.name : driveName(drive);
  return target.type === "Effect" ? `${target.name} · ${setting}` : setting;
}

// @req FR-1438
function faderDefault(control: Control, show: State): string {
  if (targetsOf(control)[0]?.type === "Crossfader") return "Scenes";
  const [first, ...more] = control.rows ?? [];
  if (!first) return "";
  return `${rowSetting(show, first)}${more.length > 0 ? ` +${more.length}` : ""}`;
}

// @req FR-1439
function padDefault(control: Control): string {
  const names = (control.rows ?? []).flatMap((r) =>
    r.drive.to === "Output" ? [r.drive.attribute] : [],
  );
  return names.length > 0 ? [...new Set(names)].join(" / ") : "Pan / Tilt";
}

// @req FR-1439
function buttonDefault(control: Control, show: State): string {
  const palette = targetsOf(control).find((t) => t.type === "Palette");
  if (palette?.type === "Palette") return palette.palette;
  const scene = recalledScene(control, show);
  if (scene) return sceneSummary(scene);
  const [first] = (toActions(control).press ?? []).filter((a) => a.type !== "FlashSwitch");
  return first ? actionName(first, show) : "";
}

function defaultText(control: Control, show: State): string {
  switch (control.kind) {
    case "Fader":
    case "Knob":
      return faderDefault(control, show);
    case "PositionPad":
      return padDefault(control);
    case "ColourPicker":
    case "ColourGrid":
      return "Colour";
    case "ColourMixer":
      return mixerChannels(control.mixer ?? "Rgb")[0] ?? "Colour";
    case "ColourRow": {
      const palette = targetsOf(control).find((t) => t.type === "Palette");
      return palette?.type === "Palette" ? palette.palette : "Master palette";
    }
    case "Crossfader":
    case "SceneList":
      return "Scenes";
    case "Positions":
      return "Position";
    case "GoboWheel":
      return "Gobo";
    case "Button":
      return buttonDefault(control, show);
    case "Label":
      return "";
    default:
      return DISPLAY_KINDS.find((k) => k.kind === control.kind)?.name ?? "";
  }
}

/** The description of a card: the operator's, else the default of its kind. */
// @req FR-1437, FR-1438, FR-1439
export function description(control: Control, show: State): Description {
  if (control.kind !== "Label" && control.caption?.trim()) {
    return { text: control.caption, own: true };
  }
  return { text: defaultText(control, show), own: false };
}

/** A value of a card, in its full and its short form. */
export interface Value {
  full: string;
  /** Without "%" and with parts cut to a letter; absent where there is none. */
  short?: string;
  /** A colour shown before the value. */
  swatch?: string;
}

/** The position of a fader, knob or crossfader. */
// @req FR-1441, FR-1442
export function percentValue(level: number): Value {
  const n = String(Math.round(level));
  return { full: `${n}%`, short: n };
}

/** Both axes of an XY pad, named by the attributes of its rows. */
// @req FR-1443
export function xyValue(control: Control, x: number, y: number): Value {
  const named = (output: "X" | "Y", fallback: string) => {
    for (const row of control.rows ?? []) {
      if (row.drive.to === "Output" && row.drive.output === output) return row.drive.attribute;
    }
    return fallback;
  };
  const [a, b] = [named("X", "Pan"), named("Y", "Tilt")];
  const [px, py] = [Math.round(x), Math.round(y)];
  return {
    full: `${a} ${px}% · ${b} ${py}%`,
    short: `${a[0]} ${px} · ${b[0]} ${py}`,
  };
}

/** A part from 0 to 255 in percent. */
export const partPercent = (value: number) => Math.round((value / 255) * 100);

/** Hue and saturation of a colour picker and the levels of its White, Amber and UV. */
// @req FR-1444
export function pickerValue(
  point: { hue: number; saturation: number } | undefined,
  levels: Partial<Record<MixerChannel, number>>,
  parts: MixerChannel[],
  swatch?: string,
): Value | undefined {
  const extras = (["White", "Amber", "UV"] as const)
    .filter((p) => parts.includes(p))
    .map((p) => `${MIXER_LOOK[p].letter} ${partPercent(levels[p] ?? 0)}`)
    .join(" ");
  const hue = point && `H ${Math.round(point.hue)}° S ${Math.round(point.saturation)}`;
  const full = [hue, extras].filter(Boolean).join(" · ");
  if (!full) return undefined;
  const short = point ? `H ${Math.round(point.hue)} S ${Math.round(point.saturation)}` : extras;
  return { full, short, ...(swatch ? { swatch } : {}) };
}

/** Every shown part of a colour mixer with its letter. */
// @req FR-1445
export function mixerValue(
  mix: Partial<Record<MixerChannel, number>>,
  parts: MixerChannel[],
): Value {
  const level = (p: MixerChannel) => partPercent(mix[p] ?? 0);
  return {
    full: parts.map((p) => `${MIXER_LOOK[p].letter} ${level(p)}`).join(" "),
    short: parts.map((p) => String(level(p))).join(" "),
    swatch: mixerColour(mix),
  };
}

/**
 * The text of the value in a bottom row `width` wide, whose full form is
 * `fullWidth` and short form `shortWidth` wide; `alone` where even the short
 * form leaves no room for the description. Nothing is measured yet at 0.
 */
// @req FR-1433, FR-1434
export function fitValue(
  value: Value,
  width: number,
  fullWidth: number,
  shortWidth: number,
): { text: string; alone: boolean } {
  if (width === 0 || fullWidth <= width) return { text: value.full, alone: false };
  const short = value.short ?? value.full;
  return { text: short, alone: (value.short ? shortWidth : fullWidth) > width };
}

/** The parts of a colour picker or mixer that its fixtures have. */
// @req FR-1448
export function shownParts(control: Control, show: State, selection: number[]): MixerChannel[] {
  const parts = mixerChannels(control.mixer ?? "Rgb");
  const reached = new Set(fixturesOf(control, show, selection));
  const fixtures = show.fixtures.filter((f) => reached.has(f.id));
  if (fixtures.length === 0) return parts;
  return parts.filter((p) => fixtures.some((f) => f.channels.includes(p)));
}

/** Whether a button can be on at all: it latches, flashes or an action has a state. */
function hasOnState(control: Control): boolean {
  const lists = toActions(control);
  return (
    !!lists.latch ||
    (lists.press ?? []).some(
      (a) =>
        isFlashAction(a) ||
        a.type === "RecallScene" ||
        a.type === "StartEffect" ||
        a.type === "ToggleEffect" ||
        ((a.type === "Blackout" || a.type === "Freeze") && a.mode !== "Off") ||
        a.type === "MasterPalette" ||
        a.type === "SetChannel",
    )
  );
}

export const onState = hasOnState;

/** The word in the value place of a button (FR-1451). */
// @req FR-1451
export function buttonWord(
  control: Control,
  show: State,
  held: boolean,
): "Held" | "Current" | "On" | "Off" | "" {
  if (!hasOnState(control)) return "";
  const status = buttonState(control, show, held);
  const flashes = (toActions(control).press ?? []).some(isFlashAction);
  if (status === "Flashing" || (held && flashes)) return "Held";
  if (show.current_scene && recalledScenes(control).includes(show.current_scene)) return "Current";
  return status === "Go" || status === "Off" ? "Off" : "On";
}

/** Whether the card of a control has an "M": all but displays and labels. */
// @req FR-1432
export const hasMute = (control: Control): boolean =>
  control.kind !== "Label" && !isDisplay(control);

/** Whether that "M" mutes a press control, a source or a master. */
// @req FR-1432, FR-1466, FR-1591, FR-1282, FR-1602
export const canMute = (control: Control, show: State): boolean =>
  hasMute(control) &&
  (control.muted === true ||
    ["Button", "SceneList", "ColourRow"].includes(control.kind) ||
    isSource(show, control) ||
    isMaster(show, control.name));

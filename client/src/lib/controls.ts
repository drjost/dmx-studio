// Operating the controls of a page (FR-393, FR-399 to FR-413): what each
// kind and behaviour sends for all of its targets. Free of the DOM.
import type { Animation } from "../protocol/Animation";
import type { Attribute } from "../protocol/Attribute";
import type { Behaviour } from "../protocol/Behaviour";
import type { ClientMessage } from "../protocol/ClientMessage";
import type { Control } from "../protocol/Control";
import type { FixtureState } from "../protocol/FixtureState";
import type { Function as ControlFunction } from "../protocol/Function";
import type { Link } from "../protocol/Link";
import type { MixerMode } from "../protocol/MixerMode";
import type { PaletteColour } from "../protocol/PaletteColour";
import type { PositionPreset } from "../protocol/PositionPreset";
import type { Rgb } from "../protocol/Rgb";
import type { State } from "../protocol/State";
import { channelLink, channelValue } from "./channelvalue";
import { fedSwitches } from "./effects";
import { colourLinks, colourValueMessages } from "./groupcolour";
import { fixtureSend, sendOf, shapedLevel } from "./linking";
import { slotNames } from "./show";
import { targetsOf } from "./pages";

/** The behaviour of a control: the one set, else the one its kind and first target suggest. */
// @req FR-393, FR-399, FR-401
export function behaviourOf(control: Control): Behaviour {
  // @req FR-721: Channel value needs a fader linked to one channel.
  if (control.behaviour === "ChannelValue") {
    return control.kind === "Fader" && channelLink(control) ? "ChannelValue" : "Level";
  }
  if (control.behaviour) return control.behaviour;
  const targets = targetsOf(control);
  if (control.kind === "Button") {
    if (targets[0]?.type === "Flash") return "Flash";
    // @req FR-818
    const startable = (t: Link) => t.type === "Animation" || t.type === "Effect";
    if (targets.length > 0 && targets.every(startable)) return "Toggle";
    return "Go";
  }
  if (control.kind === "Fader" || control.kind === "Knob") {
    if (control.attribute) return "Attribute";
    return control.kind === "Knob" ? "Attribute" : "Level";
  }
  return "Go";
}

/** The behaviours a kind offers (FR-399, FR-401, FR-402). */
export function behavioursOf(control: Control): Behaviour[] {
  if (control.kind === "Button") return ["Go", "Toggle", "Flash"];
  if (control.kind === "Fader") {
    const faders: Behaviour[] = ["Level", "Attribute", "Speed", "Size"];
    return channelLink(control) ? [...faders, "ChannelValue"] : faders;
  }
  if (control.kind === "Knob") return ["Attribute", "Speed", "Size"];
  return [];
}

function groupMembers(show: State, name: string): number[] {
  return show.groups.find((g) => g.name === name)?.fixtures ?? [];
}

/** Whether a control names fixtures itself (groups or fixtures), rather than working on the selection. */
export function hasFixtureTargets(control: Control): boolean {
  return targetsOf(control).some(
    (t) =>
      t.type === "Group" ||
      t.type === "Fixture" ||
      ((t.type === "Attribute" || t.type === "Palette") && t.group !== undefined),
  );
}

/**
 * The fixtures of a control in the order of its targets, a group in the order
 * of its members, each once; a control without groups or fixtures works on
 * the fixtures selected in Channels (Q-301).
 */
// @req FR-410
export function fixturesOf(control: Control, show: State, selection: number[]): number[] {
  if (!hasFixtureTargets(control)) return [...selection];
  const ids: number[] = [];
  const add = (id: number) => {
    if (!ids.includes(id)) ids.push(id);
  };
  for (const t of targetsOf(control)) {
    if (t.type === "Group") groupMembers(show, t.name).forEach(add);
    else if (t.type === "Fixture") add(t.fixture);
    else if ((t.type === "Attribute" || t.type === "Palette") && t.group !== undefined) {
      groupMembers(show, t.group).forEach(add);
    }
  }
  return ids;
}

function fixtureStates(show: State, ids: number[]): FixtureState[] {
  return ids.flatMap((id) => show.fixtures.filter((f) => f.id === id));
}

function channelTargets(control: Control): { universe: number; channel: number }[] {
  return targetsOf(control).flatMap((t) =>
    t.type === "Channel" ? [{ universe: t.universe, channel: t.channel }] : [],
  );
}

function runningAnimation(show: State, name: string): Animation | undefined {
  return show.animations?.find((a) => a.name === name);
}

function animationTargets(control: Control): Extract<Link, { type: "Animation" }>[] {
  return targetsOf(control).flatMap((t) => (t.type === "Animation" ? [t] : []));
}

/** The messages a function sends (FR-390). */
export function functionMessages(fn: ControlFunction, show: State): ClientMessage[] {
  switch (fn) {
    case "NextScene": {
      if (show.scenes.length === 0) return [];
      const at = show.scenes.findIndex((s) => s.name === show.current_scene);
      const next = show.scenes[(at + 1) % show.scenes.length];
      return next ? [{ type: "RecallScene", name: next.name }] : [];
    }
    case "ReleaseAllChannels":
      return show.universes.flatMap((u) =>
        u.set_channels.map((channel): ClientMessage => ({
          type: "ReleaseChannel",
          universe: u.universe,
          channel,
        })),
      );
    case "StopAllAnimations":
      return (show.animations ?? []).map((a): ClientMessage => ({
        type: "StopAnimation",
        name: a.name,
      }));
  }
}

/** The names of the effect instances a control operates. */
function effectTargets(control: Control): string[] {
  return targetsOf(control).flatMap((t) => (t.type === "Effect" ? [t.name] : []));
}

/** Whether the instance `name` runs, or waits to start (FR-818). */
// @req FR-818
function effectStarted(show: State, name: string): boolean {
  const queued = show.queued_effects?.find((q) => q.name === name);
  return queued ? queued.start : (show.running_effects?.includes(name) ?? false);
}

/** Whether everything a control starts runs: its animations and instances. */
function allRunning(control: Control, show: State, ran: (name: string) => boolean): boolean {
  const animations = animationTargets(control);
  const effects = effectTargets(control);
  return (
    animations.length + effects.length > 0 &&
    animations.every((a) => runningAnimation(show, a.name)) &&
    effects.every(ran)
  );
}

function startMessage(link: Extract<Link, { type: "Animation" }>): ClientMessage | null {
  return link.animation ? { type: "StartAnimation", animation: link.animation } : null;
}

/**
 * The messages a press on a button sends for all of its targets (FR-393,
 * FR-399): Go recalls scenes, starts animations and runs functions; Toggle
 * starts its targets, or stops them if all its animations run; Flash
 * applies its targets while held (see releaseMessages).
 */
// @req FR-393, FR-399
export function pressMessages(control: Control, show: State, selection: number[]): ClientMessage[] {
  const behaviour = behaviourOf(control);
  const targets = targetsOf(control);
  const messages: ClientMessage[] = [];
  // @req FR-846
  const switches = control.kind === "Button" && fedSwitches(show, control.name).length > 0;
  if (behaviour === "Flash") {
    if (switches) {
      messages.push({ type: "PressFlash", target: { type: "Control", control: control.name } });
    }
    for (const t of targets) {
      if (t.type === "Scene")
        messages.push({ type: "PressFlash", target: { type: "Scene", name: t.name } });
      else if (t.type === "Flash") messages.push({ type: "PressFlash", target: t.target });
      else if (t.type === "Channel") {
        // @req FR-421
        messages.push({
          type: "SetChannel",
          universe: t.universe,
          channel: t.channel,
          value: 255,
          source: control.name,
        });
      } else if (t.type === "Animation" && !runningAnimation(show, t.name)) {
        const start = startMessage(t);
        if (start) messages.push(start);
      } else if (t.type === "Effect" && !effectStarted(show, t.name)) {
        // @req FR-818
        messages.push({ type: "LaunchEffect", name: t.name });
      }
    }
    const fixtures = hasFixtureTargets(control) ? fixturesOf(control, show, selection) : [];
    if (fixtures.length > 0) {
      messages.push({ type: "PressFlash", target: { type: "Fixtures", fixtures } });
    }
    return messages;
  }
  const stopping =
    behaviour === "Toggle" && allRunning(control, show, (name) => effectStarted(show, name));
  // @req FR-846
  if (behaviour === "Toggle" && switches) {
    // With something to start, the input goes with it; else it has its own state.
    const startable = animationTargets(control).length + effectTargets(control).length > 0;
    const on = startable ? !stopping : !switchedOn(control, show);
    messages.push({ type: "SetControlLevel", control: control.name, level: on ? 100 : 0 });
  }
  for (const t of targets) {
    switch (t.type) {
      case "Scene":
        if (!stopping) messages.push({ type: "RecallScene", name: t.name });
        break;
      case "Animation":
        if (stopping) messages.push({ type: "StopAnimation", name: t.name });
        else if (!runningAnimation(show, t.name)) {
          const start = startMessage(t);
          if (start) messages.push(start);
        }
        break;
      // @req FR-818
      case "Effect":
        messages.push({ type: stopping ? "ReleaseEffect" : "LaunchEffect", name: t.name });
        break;
      case "Function":
        if (!stopping) messages.push(...functionMessages(t.function, show));
        break;
      case "Blackout":
        messages.push({ type: "SetBlackout", active: !show.blackout });
        break;
      case "Freeze":
        messages.push({ type: "SetFreeze", active: !show.frozen });
        break;
      // @req FR-458
      case "Clip":
        if (!stopping) messages.push({ type: "Launch", column: t.column, scene: t.scene });
        break;
      case "Row":
        if (!stopping) messages.push({ type: "LaunchRow", scene: t.scene });
        break;
      case "StopColumn":
        messages.push({ type: "StopColumn", column: t.column });
        break;
      default:
        break;
    }
  }
  return messages;
}

/** The messages the release of a held Flash button sends; none for other buttons (FR-399, FR-208). */
// @req FR-399
export function releaseMessages(
  control: Control,
  show: State,
  selection: number[],
): ClientMessage[] {
  if (behaviourOf(control) !== "Flash") return [];
  return pressMessages(control, show, selection).flatMap((m): ClientMessage[] => {
    if (m.type === "PressFlash") return [{ type: "ReleaseFlash", target: m.target }];
    if (m.type === "SetChannel") {
      return [
        { type: "ReleaseChannel", universe: m.universe, channel: m.channel, source: m.source },
      ];
    }
    if (m.type === "StartAnimation") return [{ type: "StopAnimation", name: m.animation.name }];
    if (m.type === "LaunchEffect") return [{ type: "ReleaseEffect", name: m.name }];
    return [];
  });
}

/** Whether the Switch input the button feeds is on, on any device. */
// @req FR-846
function switchedOn(control: Control, show: State): boolean {
  return control.kind === "Button" && (show.switched_on?.includes(control.name) ?? false);
}

/** The state a button shows on every device (FR-400). */
// @req FR-400
export function buttonState(
  control: Control,
  show: State,
  held: boolean,
): "Running" | "Active" | "Flashing" | "Off" | "Go" {
  const behaviour = behaviourOf(control);
  if (behaviour === "Flash" && (held || switchedOn(control, show))) return "Flashing";
  if (allRunning(control, show, (name) => show.running_effects?.includes(name) ?? false)) {
    return "Running";
  }
  const scenes = targetsOf(control).flatMap((t) => (t.type === "Scene" ? [t.name] : []));
  if (show.current_scene !== undefined && scenes.includes(show.current_scene)) return "Active";
  // @req FR-846
  if (switchedOn(control, show)) return "Active";
  return behaviour === "Toggle" ? "Off" : "Go";
}

/** The top of the travel of a fader or knob: 200 % for Speed, else 100 % (FR-401). */
export function travelOf(control: Control): number {
  return behaviourOf(control) === "Speed" ? 200 : 100;
}

/** A cycle time `{secs, nanos}` of `seconds`. */
function cycleOf(seconds: number): Animation["cycle"] {
  const secs = Math.floor(seconds);
  return { secs, nanos: Math.round((seconds - secs) * 1e9) };
}

function seconds(cycle: Animation["cycle"]): number {
  return cycle.secs + cycle.nanos / 1e9;
}

/**
 * The messages a fader or knob at `level` sends for all of its targets
 * (FR-401, FR-402, FR-410, FR-412): Level scales scenes and sets the
 * intensity of groups and fixtures, Attribute sets the chosen attribute on
 * every fixture of its targets (the engine leaves fixtures without it alone,
 * FR-413, and writes both channels of 16-bit attributes, FR-412), Speed
 * (0 to 200 %) and Size (0 to 100 %) change its running animations; single
 * DMX channels take the level as 0 to 255.
 */
// @req FR-401, FR-402, FR-410, FR-412, FR-413
export function levelMessages(
  control: Control,
  show: State,
  selection: number[],
  level: number,
): ClientMessage[] {
  const behaviour = behaviourOf(control);
  const targets = targetsOf(control);
  const messages: ClientMessage[] = [];
  // The plain position, without shaping (FR-721).
  if (behaviour === "ChannelValue") {
    const target = channelLink(control);
    return target ? [{ type: "SetChannelValue", target, level }] : [];
  }
  if (behaviour === "Speed" || behaviour === "Size") {
    for (const t of animationTargets(control)) {
      const running = runningAnimation(show, t.name);
      if (!running) continue;
      if (behaviour === "Size") {
        messages.push({
          type: "UpdateAnimation",
          animation: { ...running, size: Math.min(100, level) },
        });
      } else {
        const base = seconds((t.animation ?? running).cycle);
        const speed = Math.max(level, 1) / 100;
        messages.push({
          type: "UpdateAnimation",
          animation: { ...running, cycle: cycleOf(base / speed) },
        });
      }
    }
    return messages;
  }
  const source = control.name;
  // Range, invert and curve for a single value; fan and send amount per target (ADR-0074).
  const shaped = (send = 100) => Math.round(shapedLevel(control, level, 0, 1) * send * 1e4) / 1e6;
  for (const t of targets) {
    if (t.type === "Scene" && behaviour === "Level") {
      messages.push({ type: "SetSceneFader", name: t.name, level });
    } else if (t.type === "Group" && behaviour === "Level") {
      // Level scales a group through its group master (FR-541, Q-302); no fan (Q-306).
      messages.push({ type: "SetGroupMaster", group: t.name, level: shaped(sendOf(control, t)) });
    } else if (t.type === "GroupChannel") {
      const attribute =
        show.group_channels
          ?.find((g) => g.group === t.group)
          ?.channels.find((c) => c.name === t.channel)?.attribute ?? "Intensity";
      messages.push({
        type: "SetGroup",
        group: t.group,
        attribute,
        level: shaped(sendOf(control, t)),
        source,
        channel: t.channel,
      });
    } else if (t.type === "Crossfader") {
      messages.push({ type: "MoveCrossfader", crossfader: t.number, position: level });
    } else if (t.type === "Macro") {
      // @req FR-458
      messages.push({ type: "SetMacro", column: t.column, name: t.name, value: level });
    } else if (t.type === "Attribute" && !hasNewFixtureTargets(control)) {
      if (t.group !== undefined) {
        messages.push({
          type: "SetGroup",
          group: t.group,
          attribute: t.attribute,
          level: shaped(),
          source,
        });
      } else if (selection.length > 0) {
        messages.push({
          type: "Set",
          fixtures: selection,
          attribute: t.attribute,
          level: shaped(),
          source,
        });
      }
    }
  }
  // Attribute: every fixture of the targets; Level: the single fixtures (groups go through their master).
  const fixtures =
    behaviour === "Attribute"
      ? hasNewFixtureTargets(control)
        ? fixturesOf(control, show, selection)
        : []
      : targets.flatMap((t) => (t.type === "Fixture" ? [t.fixture] : []));
  if (fixtures.length > 0) {
    const attribute: Attribute =
      behaviour === "Attribute" ? (control.attribute ?? "Intensity") : "Intensity";
    // Fan across the fixtures, each with the send amount of its own target (FR-419, FR-424).
    const levels = fixtures.map(
      (id, i) =>
        Math.round(
          shapedLevel(control, level, i, fixtures.length) * fixtureSend(control, show, id) * 1e4,
        ) / 1e6,
    );
    const done: number[] = [];
    levels.forEach((l, i) => {
      if (done.includes(i)) return;
      const same = levels.flatMap((m, j) => (m === l ? [j] : []));
      done.push(...same);
      messages.push({
        type: "Set",
        fixtures: same.flatMap((j) => fixtures[j] ?? []),
        attribute,
        level: l,
        source,
      });
    });
  }
  for (const c of channelTargets(control)) {
    // @req FR-420
    const send = sendOf(control, { type: "Channel", ...c });
    messages.push({
      type: "SetChannel",
      ...c,
      value: Math.round((shaped(send) / 100) * 255),
      // A control is a source named after it, not a value by hand (FR-420, FR-371).
      source,
    });
  }
  return messages;
}

function hasNewFixtureTargets(control: Control): boolean {
  return targetsOf(control).some((t) => t.type === "Group" || t.type === "Fixture");
}

/** The message that makes the server keep the position of a fader or knob for every device (FR-401, FR-009). */
// @req FR-401, FR-009
export function positionMessage(control: Control, level: number): ClientMessage {
  return { type: "SetControlLevel", control: control.name, level };
}

/** The last position of a fader or knob that any device moved, if the server has it. */
// @req FR-401, FR-009
export function rememberedLevel(control: Control, show: State): number | undefined {
  // The faders of a channel share its value, not their own positions (FR-722).
  if (behaviourOf(control) === "ChannelValue") return undefined;
  return show.control_levels?.find((c) => c.control === control.name)?.level;
}

/**
 * The position a fader or knob shows, from what devices see: derived from
 * the fixtures it drives where that is possible, else the position the
 * server kept (FR-401, FR-009).
 */
export function levelOf(control: Control, show: State, selection: number[]): number | undefined {
  return derivedLevel(control, show, selection) ?? rememberedLevel(control, show);
}

/** The position that follows from the fixtures or animations a control drives, if it has one. */
export function derivedLevel(
  control: Control,
  show: State,
  selection: number[],
): number | undefined {
  const behaviour = behaviourOf(control);
  if (behaviour === "ChannelValue") return channelValue(control, show)?.level;
  if (behaviour === "Speed" || behaviour === "Size") {
    const t = animationTargets(control)[0];
    const running = t && runningAnimation(show, t.name);
    if (!t || !running) return undefined;
    if (behaviour === "Size") return running.size;
    return (seconds((t.animation ?? running).cycle) / seconds(running.cycle)) * 100;
  }
  if (hasNewFixtureTargets(control)) {
    const attribute = behaviour === "Attribute" ? (control.attribute ?? "Intensity") : "Intensity";
    for (const f of fixtureStates(show, fixturesOf(control, show, selection))) {
      if (f.channels.includes(attribute)) return f.levels[attribute] ?? 0;
    }
  }
  return undefined;
}

/** Every attribute in the order the system lists them. */
const ATTRIBUTE_ORDER: Attribute[] = [
  "Intensity",
  "Red",
  "Green",
  "Blue",
  "White",
  "Pan",
  "Tilt",
  "Zoom",
  "Focus",
  "Iris",
  "Gobo",
  "ColorWheel",
  "Prism",
  "Shutter",
  "Amber",
  "Lime",
  "UV",
  "Cyan",
  "Magenta",
  "Yellow",
  "ColorTemperature",
  "Frost",
  "GoboRotation",
  "PrismRotation",
];

/** The attributes a knob offers (FR-402); hue waits for the attribute model (Q-303). */
// @req FR-402, FR-708, FR-709
const KNOB_ATTRIBUTES: Attribute[] = ["Zoom", "Focus", "Iris", "GoboRotation", "PrismRotation"];

/**
 * The attributes the fader or knob can drive: only those at least one of its
 * fixtures has, each with the count "3 of 4 fixtures" (FR-411).
 */
// @req FR-411
export function attributeChoices(
  control: Control,
  show: State,
  selection: number[],
): { attribute: Attribute; text: string }[] {
  const fixtures = fixtureStates(show, fixturesOf(control, show, selection));
  const offered = control.kind === "Knob" ? KNOB_ATTRIBUTES : ATTRIBUTE_ORDER;
  return offered.flatMap((attribute) => {
    const count = fixtures.filter((f) => f.channels.includes(attribute)).length;
    if (count === 0) return [];
    return [
      {
        attribute,
        text: `${count} of ${fixtures.length} fixture${fixtures.length === 1 ? "" : "s"}`,
      },
    ];
  });
}

/** The fixtures of a control that have no channel for its attribute and are left alone (FR-413). */
// @req FR-413
export function leftAlone(
  control: Control,
  show: State,
  selection: number[],
  attribute?: Attribute,
): string[] {
  const wanted = attribute ?? control.attribute;
  if (!wanted) return [];
  return fixtureStates(show, fixturesOf(control, show, selection))
    .filter((f) => !f.channels.includes(wanted))
    .map((f) => f.name);
}

/** Pan from the horizontal and tilt from the vertical position (0 to 100 %, 100 at the top) on fixtures with both (FR-403). */
// @req FR-403
export function xyMessages(
  control: Control,
  show: State,
  selection: number[],
  pan: number,
  tilt: number,
): ClientMessage[] {
  const fixtures = fixtureStates(show, fixturesOf(control, show, selection))
    .filter((f) => f.channels.includes("Pan") && f.channels.includes("Tilt"))
    .map((f) => f.id);
  if (fixtures.length === 0) return [];
  return [
    { type: "Set", fixtures, attribute: "Pan", level: pan },
    { type: "Set", fixtures, attribute: "Tilt", level: tilt },
  ];
}

/** Red, green and blue in percent of a hue (0 to 360) and saturation (0 to 100) at full value. */
export function hueToRgb(hue: number, saturation: number): Rgb {
  const s = Math.min(100, Math.max(0, saturation)) / 100;
  const h = (((hue % 360) + 360) % 360) / 60;
  const c = s;
  const x = c * (1 - Math.abs((h % 2) - 1));
  const [r, g, b] =
    h < 1
      ? [c, x, 0]
      : h < 2
        ? [x, c, 0]
        : h < 3
          ? [0, c, x]
          : h < 4
            ? [0, x, c]
            : h < 5
              ? [x, 0, c]
              : [c, 0, x];
  const m = 1 - c;
  const pct = (v: number) => Math.round((v + m) * 1000) / 10;
  return { red: pct(r), green: pct(g), blue: pct(b) };
}

/** The colour channels a colour control sets beside red, green, blue and white (FR-710). */
export type ColourExtra = "Amber" | "Lime" | "UV" | "Cyan" | "Magenta" | "Yellow";

const EXTRAS: ColourExtra[] = ["Amber", "Lime", "UV", "Cyan", "Magenta", "Yellow"];

/** How much of a light colour at the hue `centre` the hue `hue` holds: 1 there, 0 from `width` degrees away. */
function hueWeight(hue: number, centre: number, width: number): number {
  const d = (((hue - centre) % 360) + 360) % 360;
  return Math.max(0, 1 - Math.min(d, 360 - d) / width);
}

/**
 * The levels (percent) of amber, lime, UV, cyan, magenta and yellow that
 * show `colour` (FR-710), the same formula as `colour_extras` in the server:
 * - cyan, magenta and yellow filter out red, green and blue: cyan is
 *   100 - red, magenta 100 - green, yellow 100 - blue (subtractive);
 * - amber (hue 45°), lime (hue 75°) and UV (violet, hue 270°) are the chroma
 *   (max - min of red, green, blue) times a weight that is 1 at their hue and
 *   0 from 30° away, so a white or a colour of another hue gives them nothing.
 */
// @req FR-710
export function colourExtras(colour: Rgb): Record<ColourExtra, number> {
  const [r, g, b] = [colour.red, colour.green, colour.blue].map((v) =>
    Math.min(100, Math.max(0, v)),
  ) as [number, number, number];
  const max = Math.max(r, g, b);
  const chroma = max - Math.min(r, g, b);
  let hue = 0;
  if (chroma > 0) {
    if (max === r) hue = (60 * ((((g - b) / chroma) % 6) + 6)) % 360;
    else if (max === g) hue = 60 * ((b - r) / chroma + 2);
    else hue = 60 * ((r - g) / chroma + 4);
  }
  const round = (v: number) => Math.round(v * 10) / 10;
  const part = (centre: number) => round(chroma * hueWeight(hue, centre, 30));
  return {
    Amber: part(45),
    Lime: part(75),
    UV: part(270),
    Cyan: round(100 - r),
    Magenta: round(100 - g),
    Yellow: round(100 - b),
  };
}

/** One message per extra colour channel for the fixtures that have it (FR-710). */
// @req FR-710
function extraMessages(
  show: State,
  fixtures: number[],
  levels: Partial<Record<ColourExtra, number>>,
): ClientMessage[] {
  const states = fixtureStates(show, fixtures);
  return EXTRAS.flatMap((attribute): ClientMessage[] => {
    const level = levels[attribute];
    const ids = states.filter((f) => f.channels.includes(attribute)).map((f) => f.id);
    return level === undefined || ids.length === 0
      ? []
      : [{ type: "Set", fixtures: ids, attribute, level }];
  });
}

function rgbMessages(fixtures: number[], colour: Rgb): ClientMessage[] {
  if (fixtures.length === 0) return [];
  return [
    { type: "Set", fixtures, attribute: "Red", level: colour.red },
    { type: "Set", fixtures, attribute: "Green", level: colour.green },
    { type: "Set", fixtures, attribute: "Blue", level: colour.blue },
  ];
}

/** Red, green and blue on every fixture and the extra colour channels where a fixture has them (FR-710). */
// @req FR-710
function colourMessages(show: State, fixtures: number[], colour: Rgb): ClientMessage[] {
  return [...rgbMessages(fixtures, colour), ...extraMessages(show, fixtures, colourExtras(colour))];
}

/** Hue and saturation of the picked point on every fixture of the colour picker, as red, green and blue (FR-404). */
// A picker linked to the colour of a group sends channel values of red, green
// and blue there and leaves the selection alone (FR-726).
// @req FR-404, FR-710, FR-726
export function pickerMessages(
  control: Control,
  show: State,
  selection: number[],
  hue: number,
  saturation: number,
): ClientMessage[] {
  const colour = hueToRgb(hue, saturation);
  const own = colourLinks(control).length === 0 || hasFixtureTargets(control);
  return [
    ...colourValueMessages(control, colour),
    ...(own ? colourMessages(show, fixturesOf(control, show, selection), colour) : []),
  ];
}

/** The named slots of the gobo wheels of the control's fixtures (FR-405). */
// @req FR-405
export function goboSlots(control: Control, show: State, selection: number[]): string[] {
  return slotNames(show, fixturesOf(control, show, selection), "Gobo");
}

/** The message a press on a gobo slot sends: each fixture outputs the value its description gives (FR-405). */
// @req FR-405
export function goboMessage(
  control: Control,
  show: State,
  selection: number[],
  slot: string,
): ClientMessage | null {
  const fixtures = fixturesOf(control, show, selection);
  return fixtures.length > 0
    ? { type: "ChooseSlot", fixtures, attribute: "Gobo", name: slot }
    : null;
}

// ---- Colour row (FR-406) ----

/** The palette a colour row follows, if any. */
export function paletteOf(control: Control): string | undefined {
  const t = targetsOf(control).find((t) => t.type === "Palette");
  return t?.type === "Palette" ? t.palette : undefined;
}

/** The colours of a colour row: its own, else those of its palette. */
// @req FR-406
export function rowColours(control: Control, show: State): PaletteColour[] {
  if (control.colours) return control.colours;
  const name = paletteOf(control);
  return show.palettes.find((p) => p.name === name)?.colours ?? [];
}

/** The messages a touch on a colour of the row sends. */
// @req FR-406, FR-059, FR-710
export function rowPressMessages(
  control: Control,
  show: State,
  selection: number[],
  colour: string,
): ClientMessage[] {
  const fixtures = fixturesOf(control, show, selection);
  if (control.colours) {
    const own = control.colours.find((c) => c.name === colour);
    return own ? colourMessages(show, fixtures, own.colour) : [];
  }
  const palette = paletteOf(control);
  if (palette === undefined) return [];
  const legacy = targetsOf(control).find((t) => t.type === "Palette");
  if (legacy?.type === "Palette" && legacy.group !== undefined && !hasNewFixtureTargets(control)) {
    return [{ type: "ApplyPaletteColourToGroup", group: legacy.group, palette, colour }];
  }
  return fixtures.length > 0 ? [{ type: "ApplyPaletteColour", fixtures, palette, colour }] : [];
}

/** A change to the colours of a colour row. */
export type RowEdit =
  | { op: "add"; colour: PaletteColour }
  | { op: "rename"; from: string; to: string }
  | { op: "recolour"; name: string; colour: Rgb }
  | { op: "remove"; name: string };

/**
 * A change to the colours of a row: with own colours only the control
 * changes; otherwise the shared palette, so that every scene and control
 * using it follows (FR-406, FR-061).
 */
// @req FR-406
export function editRow(
  control: Control,
  edit: RowEdit,
): { control: Control | null; messages: ClientMessage[] } {
  if (control.colours) {
    const colours = [...control.colours];
    switch (edit.op) {
      case "add":
        colours.push(edit.colour);
        break;
      case "rename":
        for (const c of colours) if (c.name === edit.from) c.name = edit.to;
        break;
      case "recolour":
        colours.forEach((c, i) => {
          if (c.name === edit.name) colours[i] = { ...c, colour: edit.colour };
        });
        break;
      case "remove":
        return {
          control: { ...control, colours: colours.filter((c) => c.name !== edit.name) },
          messages: [],
        };
    }
    return { control: { ...control, colours: colours.map((c) => ({ ...c })) }, messages: [] };
  }
  const palette = paletteOf(control);
  if (palette === undefined) return { control: null, messages: [] };
  const message: ClientMessage =
    edit.op === "add"
      ? { type: "AddPaletteColour", palette, colour: edit.colour }
      : edit.op === "rename"
        ? { type: "RenamePaletteColour", palette, from: edit.from, to: edit.to }
        : edit.op === "recolour"
          ? { type: "SetPaletteColour", palette, colour: edit.name, value: edit.colour }
          : { type: "RemovePaletteColour", palette, colour: edit.name };
  return { control: null, messages: [message] };
}

/** Switches a colour row to own colours, copying those of its palette (FR-406). */
// @req FR-406
export function useOwnColours(control: Control, show: State): Control {
  return {
    ...control,
    colours: rowColours(control, show).map((c) => ({ name: c.name, colour: { ...c.colour } })),
  };
}

/** Switches a colour row back to its palette (FR-406). */
// @req FR-406
export function usePalette(control: Control): Control {
  const { colours: _own, ...rest } = control;
  void _own;
  return rest;
}

// ---- Colour mixer (FR-407) ----

export type MixerChannel = "Red" | "Green" | "Blue" | "White" | "Amber" | "UV";

/** The parts of a colour mixer in each mode (FR-407). */
// @req FR-407
export function mixerChannels(mode: MixerMode): MixerChannel[] {
  switch (mode) {
    case "Rgb":
      return ["Red", "Green", "Blue"];
    case "Rgbw":
      return ["Red", "Green", "Blue", "White"];
    case "Rgba":
      return ["Red", "Green", "Blue", "Amber"];
    case "Rgbaw":
      return ["Red", "Green", "Blue", "Amber", "White"];
    case "RgbawUv":
      return ["Red", "Green", "Blue", "Amber", "White", "UV"];
  }
}

/** How much green amber brings when it is mixed from red and green (amber ≈ 255, 191, 0). */
const AMBER_GREEN = 0.75;

/**
 * The messages of a colour mixer at `values` (0 to 255 per part) for every
 * fixture of its targets: each channel the fixture has is set; white and
 * amber are mixed from red, green and blue on fixtures without such a
 * channel (FR-407). A fixture with an amber or UV channel gets the amber or
 * UV part on it, if the mode has that part (Q-303); lime, cyan, magenta and
 * yellow follow the mixed colour (red, green and blue with white and amber
 * mixed in) as `colourExtras` derives them (FR-710).
 */
// @req FR-407, FR-710
export function mixerMessages(
  control: Control,
  show: State,
  selection: number[],
  values: Partial<Record<MixerChannel, number>>,
): ClientMessage[] {
  const pct = (v: number | undefined) =>
    Math.round((Math.min(255, Math.max(0, v ?? 0)) / 255) * 1000) / 10;
  const parts = mixerChannels(control.mixer ?? "Rgb");
  const r = pct(values.Red);
  const g = pct(values.Green);
  const b = pct(values.Blue);
  const w = pct(values.White);
  const a = pct(values.Amber);
  const cap = (v: number) => Math.min(100, Math.round(v * 10) / 10);
  const mixed: Rgb = {
    red: cap(r + a + w),
    green: cap(g + a * AMBER_GREEN + w),
    blue: cap(b + w),
  };
  const derived = colourExtras(mixed);
  // The levels of each fixture; fixtures with the same levels share messages.
  const groups: { ids: number[]; levels: [Attribute, number][] }[] = [];
  for (const f of fixtureStates(show, fixturesOf(control, show, selection))) {
    const has = (attribute: Attribute) => f.channels.includes(attribute);
    const white = has("White");
    const amber = has("Amber") && parts.includes("Amber");
    const ownA = amber ? 0 : a;
    const ownW = white ? 0 : w;
    const levels: [Attribute, number][] = [
      ["Red", cap(r + ownA + ownW)],
      ["Green", cap(g + ownA * AMBER_GREEN + ownW)],
      ["Blue", cap(b + ownW)],
    ];
    if (white) levels.push(["White", w]);
    if (amber) levels.push(["Amber", a]);
    if (has("UV") && parts.includes("UV")) levels.push(["UV", pct(values.UV)]);
    for (const extra of ["Lime", "Cyan", "Magenta", "Yellow"] as const) {
      if (has(extra)) levels.push([extra, derived[extra]]);
    }
    const key = JSON.stringify(levels);
    const group = groups.find((x) => JSON.stringify(x.levels) === key);
    if (group) group.ids.push(f.id);
    else groups.push({ ids: [f.id], levels });
  }
  return groups.flatMap(({ ids, levels }) =>
    levels.map(([attribute, level]): ClientMessage => ({
      type: "Set",
      fixtures: ids,
      attribute,
      level,
    })),
  );
}

// ---- Positions (FR-408, FR-409) ----

/** The presets of a positions control; a control always has at least one (FR-409). */
export function presetsOf(control: Control): PositionPreset[] {
  return control.presets && control.presets.length > 0
    ? control.presets
    : [{ name: "Position 1", positions: [] }];
}

/** The message a press on a preset sends: every fixture with pan and tilt moves to its own stored position over the move time (FR-408). */
// @req FR-408
export function presetMessage(
  control: Control,
  show: State,
  selection: number[],
  preset: number,
): ClientMessage | null {
  const fixtures = fixturesOf(control, show, selection);
  const stored = presetsOf(control)[preset];
  if (!stored) return null;
  const positions = stored.positions.filter((p) => fixtures.includes(p.fixture));
  if (positions.length === 0) return null;
  return { type: "MovePositions", positions, fade_ms: control.move_ms ?? 0 };
}

/** The table of a preset: pan and tilt in percent per fixture of the control with pan and tilt (FR-409). */
// @req FR-409
export function presetTable(
  control: Control,
  show: State,
  selection: number[],
  preset: number,
): { fixture: number; name: string; pan: number | null; tilt: number | null }[] {
  const stored = presetsOf(control)[preset];
  return fixtureStates(show, fixturesOf(control, show, selection))
    .filter((f) => f.channels.includes("Pan") && f.channels.includes("Tilt"))
    .map((f) => {
      const p = stored?.positions.find((s) => s.fixture === f.id);
      return { fixture: f.id, name: f.name, pan: p?.pan ?? null, tilt: p?.tilt ?? null };
    });
}

/** Stores the current pan and tilt of every fixture of the control in the preset (FR-409). */
// @req FR-409
export function storePositions(
  control: Control,
  show: State,
  selection: number[],
  preset: number,
): Control {
  const presets = presetsOf(control).map((p) => ({ ...p }));
  const target = presets[preset];
  if (!target) return control;
  target.positions = fixtureStates(show, fixturesOf(control, show, selection))
    .filter((f) => f.channels.includes("Pan") && f.channels.includes("Tilt"))
    .map((f) => ({ fixture: f.id, pan: f.levels.Pan ?? 0, tilt: f.levels.Tilt ?? 0 }));
  return { ...control, presets };
}

/** Adds a preset "Position n" (FR-409). */
// @req FR-409
export function addPreset(control: Control): Control {
  const presets = presetsOf(control);
  const names = presets.map((p) => p.name);
  let n = presets.length + 1;
  while (names.includes(`Position ${n}`)) n += 1;
  return { ...control, presets: [...presets, { name: `Position ${n}`, positions: [] }] };
}

/** Renames a preset; an empty name keeps the old one (FR-409). */
// @req FR-409
export function renamePreset(control: Control, preset: number, name: string): Control {
  if (name.trim() === "") return control;
  return {
    ...control,
    presets: presetsOf(control).map((p, i) => (i === preset ? { ...p, name: name.trim() } : p)),
  };
}

/** Deletes a preset, never the last one (FR-409). */
// @req FR-409
export function deletePreset(control: Control, preset: number): Control {
  const presets = presetsOf(control);
  if (presets.length <= 1) return control;
  return { ...control, presets: presets.filter((_, i) => i !== preset) };
}

/** Sets the move time in seconds (FR-409). */
// @req FR-409
export function setMoveTime(control: Control, secondsValue: number): Control {
  const ms = Math.round(Math.max(0, secondsValue) * 1000);
  return { ...control, move_ms: ms };
}

/** Sets the pan or the tilt (0 to 100 %) of one fixture in a preset by hand; the other value stays, a fixture not yet stored starts at 50 % (FR-409). */
// @req FR-409
export function setPresetPosition(
  control: Control,
  preset: number,
  fixture: number,
  field: "pan" | "tilt",
  percent: number,
): Control {
  if (!Number.isFinite(percent)) return control;
  const value = Math.min(100, Math.max(0, percent));
  return {
    ...control,
    presets: presetsOf(control).map((p, i) => {
      if (i !== preset) return p;
      const stored = p.positions.find((s) => s.fixture === fixture);
      const next = { fixture, pan: stored?.pan ?? 50, tilt: stored?.tilt ?? 50, [field]: value };
      return {
        ...p,
        positions: stored
          ? p.positions.map((s) => (s.fixture === fixture ? next : s))
          : [...p.positions, next],
      };
    }),
  };
}

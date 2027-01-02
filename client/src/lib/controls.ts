// Operating the controls of a page (FR-393, FR-399 to FR-413): what each
// kind and behaviour sends for all of its targets. Free of the DOM.
import { attributeOf, drivenByRows, hasOutputRows, rowBehaviour } from "./rows";
import { DEFAULT_SCENE } from "./scenes";
import { attributeLevel, hasAttribute, hasVirtualIntensity } from "./fixtureattributes";
import { attributeMax, releaseAllMessages } from "./channelsview";
import type { Attribute } from "../protocol/Attribute";
import type { Behaviour } from "../protocol/Behaviour";
import type { ClientMessage } from "../protocol/ClientMessage";
import type { Control } from "../protocol/Control";
import type { FixtureState } from "../protocol/FixtureState";
import type { Function as ControlFunction } from "../protocol/Function";
import type { LinkRow } from "../protocol/LinkRow";
import type { MixerMode } from "../protocol/MixerMode";
import type { OutputValue } from "../protocol/OutputValue";
import type { RowOutput } from "../protocol/RowOutput";
import type { PaletteColour } from "../protocol/PaletteColour";
import type { PositionPreset } from "../protocol/PositionPreset";
import type { Rgb } from "../protocol/Rgb";
import type { State } from "../protocol/State";
import { nameRemoval, nextColourName } from "./palettes";
import { channelLink, channelValue } from "./channelvalue";
import { fedSwitches } from "./effects";
import { colourLinks, colourValueMessages } from "./groupcolour";
import { fixtureSend, sendOf, shapedLevel } from "./linking";
import { slotNames } from "./show";
import { targetsOf, PAGE_FUNCTIONS } from "./pages";
import { buttonBehaviour, hasActions, isFlashAction, toActions } from "./actions";
import { requestPage, type PageRequest } from "./navigate";
import { slotNotices } from "./messages.svelte";
import { DEFAULT_CHANGE } from "./palettes";
import { clampTempo, createShowTap, tapTempoMessage } from "./tempo";
import type { Action } from "../protocol/Action";

/** The behaviour of a control: the one set, else the one its kind and first target suggest. */
// @req FR-393, FR-399, FR-1588
export function behaviourOf(control: Control): Behaviour {
  // @req FR-1589: on a fader or knob the rows say what it does.
  if (drivenByRows(control)) return rowBehaviour(control);
  // @req FR-721: Channel value needs a fader linked to one channel.
  if (control.behaviour === "ChannelValue") {
    return control.kind === "Fader" && channelLink(control) ? "ChannelValue" : "Level";
  }
  // @req FR-1050: a button may be written as action lists.
  if (control.kind === "Button") return buttonBehaviour(control);
  if (control.behaviour) return control.behaviour;
  if (control.kind === "Fader" || control.kind === "Knob") {
    if (control.attribute) return "Attribute";
    return control.kind === "Knob" ? "Attribute" : "Level";
  }
  return "Go";
}

/** The behaviours a kind offers (FR-399, FR-401, FR-402). */
export function behavioursOf(control: Control): Behaviour[] {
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
  const ids = new Set<number>();
  const add = (id: number) => void ids.add(id);
  for (const t of targetsOf(control)) {
    if (t.type === "Group") groupMembers(show, t.name).forEach(add);
    else if (t.type === "Fixture") add(t.fixture);
    else if ((t.type === "Attribute" || t.type === "Palette") && t.group !== undefined) {
      groupMembers(show, t.group).forEach(add);
    }
  }
  return [...ids];
}

function fixtureStates(show: State, ids: number[]): FixtureState[] {
  const byId = new Map(show.fixtures.map((f) => [f.id, f]));
  return ids.flatMap((id) => byId.get(id) ?? []);
}

function channelTargets(control: Control): { universe: number; channel: number }[] {
  return targetsOf(control).flatMap((t) =>
    t.type === "Channel" ? [{ universe: t.universe, channel: t.channel }] : [],
  );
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
      // @req FR-1595
      return releaseAllMessages(show);
    case "StopAllEffects":
      return [{ type: "StopAllEffects" }];
    // @req FR-1412, FR-1421
    case "SaveState":
      return [{ type: "SaveState" }];
    case "RecallState":
      return [{ type: "RecallState" }];
    case "NoScene":
      return [{ type: "LeaveScene" }];
    // The device changes its page itself (FR-1272).
    case "NextPage":
    case "PreviousPage":
      return [];
  }
}

/** The names of the effect instances a control operates. */
export function effectTargets(control: Control): string[] {
  return targetsOf(control).flatMap((t) => (t.type === "Effect" ? [t.name] : []));
}

/** Whether the instance `name` runs, or waits to start (FR-818). */
// @req FR-818
function effectStarted(show: State, name: string): boolean {
  const queued = show.queued_effects?.find((q) => q.name === name);
  return queued ? queued.start : (show.running_effects?.includes(name) ?? false);
}

// ---- Buttons: press and release lists (FR-1050 to FR-1067, ADR-0125) ----

/** The taps of the "Tap tempo" actions of this device (FR-381). */
const tempoTaps = createShowTap();

/** The effect instances a held or latched button launched by a Flash action. */
const launched = new Map<string, string[]>();

const instanceExists = (show: State, name: string) =>
  show.effects?.instances?.some((i) => i.name === name) ?? false;

/**
 * Whether the target of an action is gone, so that the action is skipped
 * (FR-1074). A button that still has targets and one behaviour sends as it
 * did and leaves the refusal to the server.
 */
// @req FR-1074
export function isMissing(action: Action, show: State): boolean {
  switch (action.type) {
    case "RecallScene":
    case "FlashScene":
      return !show.scenes.some((s) => s.name === action.name);
    case "LaunchRow":
    case "LaunchClip":
      return !show.scenes.some((s) => s.name === action.scene);
    case "StartEffect":
    case "StopEffect":
    case "ToggleEffect":
    case "FlashEffect":
    case "RestartEffect":
    case "EffectSpeed":
    case "EffectSize":
      return !instanceExists(show, action.name);
    case "FlashGroup":
      return !show.groups.some((g) => g.name === action.group);
    case "MasterPalette":
      return !show.palettes.some((p) => p.name === action.palette);
    case "SetChannel": {
      const target = action.target;
      if (target.type !== "GroupChannel") return false;
      const group = show.group_channels?.find((g) => g.group === target.group);
      return !group?.channels.some((c) => c.name === target.channel);
    }
    default:
      return false;
  }
}

/** The fixtures the Flash actions of a list name, each once. */
function flashedFixtures(list: Action[], show: State): number[] {
  const ids: number[] = [];
  for (const a of list) {
    const found =
      a.type === "FlashGroup"
        ? groupMembers(show, a.group)
        : a.type === "FlashFixture"
          ? [a.fixture]
          : a.type === "FlashFixtures"
            ? a.fixtures
            : [];
    for (const id of found) if (!ids.includes(id)) ids.push(id);
  }
  return ids;
}

const feedsSwitch = (control: Control, show: State) =>
  control.kind === "Button" && fedSwitches(show, control.name).length > 0;

/**
 * The messages of a list of actions, one after another; what a later action
 * reads (tempo, palette, blackout, running effects) follows the earlier ones.
 */
// @req FR-1050, FR-1054, FR-1055, FR-1056, FR-1057, FR-1058, FR-1059, FR-1060, FR-1061, FR-1066, FR-1067
function listMessages(
  control: Control,
  show: State,
  list: Action[],
  skips: boolean,
): ClientMessage[] {
  const messages: ClientMessage[] = [];
  const running = new Map<string, boolean>();
  const started = (name: string) => running.get(name) ?? effectStarted(show, name);
  const effect = (name: string, on: boolean) => {
    running.set(name, on);
    messages.push({ type: on ? "LaunchEffect" : "ReleaseEffect", name });
  };
  let blackout = show.blackout;
  let frozen = show.frozen;
  let palette = show.master_palette;
  let tempo = show.show_tempo ?? 120;
  let scene = show.current_scene;
  const setTempo = (bpm: number) => {
    tempo = clampTempo(bpm);
    messages.push({ type: "SetShowTempo", bpm: tempo, beat_one: false });
  };
  const flashed: string[] = [];
  for (const a of list) {
    if (skips && isMissing(a, show)) continue;
    switch (a.type) {
      case "RecallScene":
        scene = a.name;
        messages.push({ type: "RecallScene", name: a.name });
        break;
      case "FlashScene":
        messages.push({ type: "PressFlash", target: { type: "Scene", name: a.name } });
        break;
      case "StartEffect":
        effect(a.name, true);
        break;
      case "StopEffect":
        effect(a.name, false);
        break;
      case "ToggleEffect":
        effect(a.name, !started(a.name));
        break;
      // @req FR-818
      case "FlashEffect":
        if (!started(a.name)) {
          flashed.push(a.name);
          effect(a.name, true);
        }
        break;
      case "RestartEffect":
        running.set(a.name, true);
        messages.push({ type: "RestartEffect", name: a.name });
        break;
      case "EffectSpeed":
        messages.push({ type: "SetEffectRate", name: a.name, rate: "Speed", level: a.level });
        break;
      case "EffectSize":
        messages.push({ type: "SetEffectRate", name: a.name, rate: "Size", level: a.level });
        break;
      // @req FR-421, FR-1056
      case "FlashChannel":
        messages.push({
          type: "SetChannel",
          universe: a.universe,
          channel: a.channel,
          value: Math.round((Math.min(100, Math.max(0, a.level)) / 100) * 255),
          source: control.name,
        });
        break;
      case "FlashSwitch":
        if (feedsSwitch(control, show)) {
          messages.push({
            type: "PressFlash",
            target: { type: "Control", control: control.name },
          });
        }
        break;
      case "SetChannel":
        messages.push({ type: "SetChannelValue", target: a.target, level: a.level });
        break;
      // @req FR-950
      case "MasterPalette":
        palette = a.palette;
        messages.push({ type: "SwitchMasterPalette", palette: a.palette, change: a.change });
        break;
      case "NextPalette":
      case "PreviousPalette": {
        const names = show.palettes.map((p) => p.name);
        if (names.length === 0) break;
        const at = names.indexOf(palette ?? "");
        const step = a.type === "NextPalette" ? 1 : -1;
        const from = at < 0 && step < 0 ? 0 : at;
        palette = names[(from + step + names.length) % names.length] ?? "";
        messages.push({
          type: "SwitchMasterPalette",
          palette,
          change: show.palette_change ?? DEFAULT_CHANGE,
        });
        break;
      }
      case "Blackout":
        blackout = a.mode === "Toggle" ? !blackout : a.mode === "On";
        messages.push({ type: "SetBlackout", active: blackout });
        break;
      case "Freeze":
        frozen = a.mode === "Toggle" ? !frozen : a.mode === "On";
        messages.push({ type: "SetFreeze", active: frozen });
        break;
      // @req FR-458
      case "LaunchClip":
        messages.push({ type: "Launch", column: a.column, scene: a.scene });
        break;
      case "LaunchRow":
        messages.push({ type: "LaunchRow", scene: a.scene });
        break;
      case "StopColumn":
        messages.push({ type: "StopColumn", column: a.column });
        break;
      // @req FR-1411, FR-1509
      case "SaveState":
        messages.push({ type: "SaveState" });
        break;
      case "RecallState":
        messages.push({ type: "RecallState" });
        break;
      case "NoScene":
        scene = undefined;
        messages.push({ type: "LeaveScene" });
        break;
      // @req FR-1063, FR-1064, FR-1065
      case "PreviousScene":
        messages.push({ type: "RecallPreviousScene" });
        break;
      case "DefaultScene":
        scene = DEFAULT_SCENE;
        messages.push({ type: "RecallScene", name: DEFAULT_SCENE });
        break;
      case "SaveScene":
        // Where buttons may not save, the button says so and sends nothing.
        if (show.buttons_save) {
          messages.push({ type: "SaveCurrentScene", include: [], button: true });
        }
        break;
      case "Function":
        messages.push(...functionMessages(a.function, { ...show, current_scene: scene }));
        break;
      case "GrandMaster":
        messages.push({ type: "SetGrandMaster", level: a.level });
        break;
      case "TapTempo": {
        const message = tapTempoMessage(tempoTaps.tap(performance.now()), tempo);
        if (message?.type === "SetShowTempo") tempo = message.bpm;
        if (message) messages.push(message);
        break;
      }
      case "DoubleTempo":
        setTempo(tempo * 2);
        break;
      case "HalveTempo":
        setTempo(tempo / 2);
        break;
      case "SetTempo":
        setTempo(a.bpm);
        break;
      case "FadeTime":
        messages.push(
          a.seconds === undefined
            ? { type: "SetRecallFade" }
            : {
                type: "SetRecallFade",
                fade_ms: Math.round(Math.min(60, Math.max(0, a.seconds)) * 1000),
              },
        );
        break;
      case "NextRecallInstantly":
        messages.push({ type: "ToggleNextInstant" });
        break;
      // The fixtures are flashed together below; a page is shown by the device.
      default:
        break;
    }
  }
  const fixtures = flashedFixtures(list, show);
  if (fixtures.length > 0) {
    messages.push({ type: "PressFlash", target: { type: "Fixtures", fixtures } });
  }
  if (list.some(isFlashAction)) launched.set(control.name, flashed);
  return messages;
}

/** A release list without Flash actions, which nothing would end. */
const lasting = (list: Action[]) => list.filter((a) => !isFlashAction(a));

/** The messages that end the Flash actions of a press list (FR-1052). */
// @req FR-1052, FR-208
function endFlashes(control: Control, show: State, list: Action[]): ClientMessage[] {
  const messages: ClientMessage[] = [];
  // Without a press on this device: what a press would have started.
  const effects =
    launched.get(control.name) ??
    list.flatMap((a) =>
      a.type === "FlashEffect" && (control.latch || !effectStarted(show, a.name)) ? [a.name] : [],
    );
  for (const a of list) {
    if (a.type === "FlashScene") {
      messages.push({ type: "ReleaseFlash", target: { type: "Scene", name: a.name } });
    } else if (a.type === "FlashSwitch" && feedsSwitch(control, show)) {
      messages.push({ type: "ReleaseFlash", target: { type: "Control", control: control.name } });
    } else if (a.type === "FlashChannel") {
      messages.push({
        type: "ReleaseChannel",
        universe: a.universe,
        channel: a.channel,
        source: control.name,
      });
    } else if (a.type === "FlashEffect" && effects.includes(a.name)) {
      messages.push({ type: "ReleaseEffect", name: a.name });
    }
  }
  const fixtures = flashedFixtures(list, show);
  if (fixtures.length > 0) {
    messages.push({ type: "ReleaseFlash", target: { type: "Fixtures", fixtures } });
  }
  return messages;
}

/** The effect instances the press list of a button starts. */
const startedBy = (control: Control, show: State, skips: boolean) =>
  (control.press ?? []).flatMap((a) =>
    a.type === "StartEffect" && (!skips || instanceExists(show, a.name)) ? [a.name] : [],
  );

/** Whether the server has to keep that a Latch button is on. */
function keepsOn(control: Control, show: State, skips: boolean): boolean {
  if (feedsSwitch(control, show)) return true;
  return (
    startedBy(control, show, skips).length === 0 &&
    JSON.stringify(control.press ?? []) !== JSON.stringify(control.release ?? [])
  );
}

const levelOn = (control: Control, show: State) =>
  (show.control_levels?.find((c) => c.control === control.name)?.level ?? 0) > 50;

/**
 * Whether a Latch button is on: all the effects its press list starts run,
 * or, without any, it was pressed on (FR-1053).
 */
// @req FR-1053
function latchOn(control: Control, show: State, skips: boolean): boolean {
  const effects = startedBy(control, show, skips);
  if (effects.length > 0) return effects.every((name) => effectStarted(show, name));
  return switchedOn(control, show) || (keepsOn(control, show, skips) && levelOn(control, show));
}

/** Whether a button acts when it is let go, so that it is operated by holding it. */
// @req FR-1051, FR-1052
export function isHeld(control: Control): boolean {
  const c = toActions(control);
  return !c.latch && ((c.press?.some(isFlashAction) ?? false) || (c.release?.length ?? 0) > 0);
}

/**
 * The messages a press on a button sends: its press list; a Latch button that
 * is on ends its Flash actions and runs its release list instead.
 */
// @req FR-1050, FR-1053, FR-393
export function pressMessages(
  control: Control,
  show: State,
  // eslint-disable-next-line @typescript-eslint/no-unused-vars
  _selection: number[],
): ClientMessage[] {
  // @req FR-1466: a muted button ignores its presses, from MIDI too.
  if (control.muted) return [];
  const c = toActions(control);
  const skips = hasActions(control);
  if (!c.latch) return listMessages(c, show, c.press ?? [], skips);
  const on = latchOn(c, show, skips);
  const messages: ClientMessage[] = [];
  // @req FR-846
  if (keepsOn(c, show, skips)) {
    messages.push({ type: "SetControlLevel", control: c.name, level: on ? 0 : 100 });
  }
  if (!on) return [...messages, ...listMessages(c, show, c.press ?? [], skips)];
  return [
    ...messages,
    ...endFlashes(c, show, c.press ?? []),
    ...listMessages(c, show, lasting(c.release ?? []), skips),
  ];
}

/** Only the end of the Flash actions of the press list. */
const batchedEnd = (control: Control, show: State) =>
  endFlashes(control, show, control.press ?? []);

/**
 * The messages the release of a button sends: the end of its Flash actions,
 * then its release list; none for a Latch button.
 */
// @req FR-1051, FR-1052
export function releaseMessages(
  control: Control,
  show: State,
  // eslint-disable-next-line @typescript-eslint/no-unused-vars
  _selection: number[],
): ClientMessage[] {
  const c = toActions(control);
  if (c.latch) return [];
  // @req FR-1466: no release list; a flash held before the mute still ends.
  if (control.muted) return batchedEnd(c, show);
  return [
    ...endFlashes(c, show, c.press ?? []),
    ...listMessages(c, show, lasting(c.release ?? []), hasActions(control)),
  ];
}

/** The messages of one press or release as the server carries them out in one frame. */
// @req FR-1050
export function batched(messages: ClientMessage[]): ClientMessage[] {
  const [first] = messages;
  // Alone, a stop of an effect that does not run would be an error.
  if (!first || (messages.length === 1 && first.type !== "ReleaseEffect")) return messages;
  return [{ type: "Batch", messages }];
}

/** What an action asks of the pages of this device, if anything. */
// @req FR-1062, FR-1271, FR-1553
function pageRequestOf(action: Action): PageRequest[] {
  switch (action.type) {
    case "GoToPage":
      return [action.page === undefined ? {} : { page: action.page }];
    case "NextPage":
      return [{ step: 1 }];
    case "PreviousPage":
      return [{ step: -1 }];
    case "Function": {
      const found = PAGE_FUNCTIONS.find((f) => f.function === action.function);
      return found ? [{ step: found.step }] : [];
    }
    default:
      return [];
  }
}

/** The page changes of the list that is about to run, in its order. */
// @req FR-1062, FR-1271
export function pagesOf(control: Control, show: State, down: boolean): PageRequest[] {
  const c = toActions(control);
  let list = down ? c.press : c.release;
  if (c.latch) {
    list = down ? (latchOn(c, show, hasActions(control)) ? c.release : c.press) : undefined;
  }
  return (list ?? []).flatMap(pageRequestOf);
}

/** Presses (`down`) or releases a button: sends its messages and shows its page. */
// @req FR-1050, FR-1051, FR-1062
export function operateButton(
  control: Control,
  show: State,
  selection: number[],
  down: boolean,
  send: (message: ClientMessage) => void,
): void {
  // @req FR-1466
  const pages = control.muted ? [] : pagesOf(control, show, down);
  const messages = down
    ? pressMessages(control, show, selection)
    : releaseMessages(control, show, selection);
  for (const message of batched(messages)) send(message);
  slotNotices(messages, show);
  pages.forEach(requestPage);
}

/** Releases a held button that left the screen, when the finger or key is let go. */
// @req FR-1051, FR-1052
export function releaseLater(
  control: Control,
  show: State,
  selection: number[],
  send: (message: ClientMessage) => void,
): void {
  const events = ["pointerup", "pointercancel", "keyup"];
  const release = () => {
    for (const event of events) window.removeEventListener(event, release);
    operateButton(control, show, selection, false, send);
  };
  for (const event of events) window.addEventListener(event, release);
}

/** Whether the Switch input the button feeds is on, on any device. */
// @req FR-846
function switchedOn(control: Control, show: State): boolean {
  return control.kind === "Button" && (show.switched_on?.includes(control.name) ?? false);
}

/** Whether a press of the button saves the current scene: it is held 1 s for that (Q-563). */
// @req FR-1065
export function savesScene(control: Control): boolean {
  return toActions(control).press?.some((a) => a.type === "SaveScene") ?? false;
}

/** How long a button that saves the current scene is held. */
export const SAVE_HOLD_MS = 1000;

/** The scenes the press of a button recalls (FR-1137). */
// @req FR-1137
export function recalledScenes(control: Control): string[] {
  const press = toActions(control).press ?? [];
  return press.flatMap((a) => (a.type === "RecallScene" ? [a.name] : []));
}

/** The state a button shows on every device (FR-400). */
/** What the state an action looks for is called while it is there; `undefined` without one. */
// @req FR-1068
function actionState(
  action: Action,
  control: Control,
  show: State,
  held: boolean,
): { on: boolean; word: "Running" | "Active" | "Modified" | "Flashing" } | undefined {
  const active = (on: boolean) => ({ on, word: "Active" as const });
  switch (action.type) {
    // @req FR-1137
    case "RecallScene":
      return {
        on: show.current_scene === action.name,
        word: show.scene_modified ? "Modified" : "Active",
      };
    case "StartEffect":
    case "ToggleEffect":
      return { on: show.running_effects?.includes(action.name) ?? false, word: "Running" };
    case "Blackout":
      return action.mode === "Off" ? undefined : active(show.blackout);
    case "Freeze":
      return action.mode === "Off" ? undefined : active(show.frozen);
    // @req FR-950
    case "MasterPalette":
      return active(show.master_palette === action.palette);
    case "SetChannel": {
      const key = JSON.stringify(action.target);
      const value = show.channel_values?.find((v) => JSON.stringify(v.target) === key);
      return active(value !== undefined && Math.abs(value.level - action.level) < 0.5);
    }
    // @req FR-846
    case "FlashSwitch":
      return feedsSwitch(control, show)
        ? { on: held || switchedOn(control, show), word: "Flashing" }
        : undefined;
    default:
      return undefined;
  }
}

/**
 * The state a button shows on every device (FR-400, FR-1068): that of the
 * first action of its press list that has one, lit while held without any;
 * a Latch button is lit while it is on.
 */
// @req FR-400, FR-1068
export function buttonState(
  control: Control,
  show: State,
  held: boolean,
): "Running" | "Active" | "Modified" | "Flashing" | "Off" | "Go" {
  const lists = toActions(control);
  const skips = hasActions(control);
  const idle = lists.latch ? "Off" : "Go";
  // @req FR-846, FR-1053
  if (lists.latch) {
    const effects = startedBy(lists, show, skips).length > 0;
    // Else nothing keeps that it is on, and its actions tell.
    if (effects || keepsOn(lists, show, skips) || switchedOn(control, show)) {
      if (!latchOn(lists, show, skips)) return "Off";
      return effects ? "Running" : "Active";
    }
  }
  const press = lists.press ?? [];
  const flashes = press.some(isFlashAction);
  // @req FR-846
  if (flashes && switchedOn(control, show)) return "Flashing";
  for (const action of press) {
    if (skips && isMissing(action, show)) continue;
    const state = actionState(action, lists, show, held);
    if (state) return state.on ? state.word : idle;
  }
  if (switchedOn(control, show)) return "Active";
  if (!held) return idle;
  return flashes ? "Flashing" : "Active";
}

/** The top of the travel of a fader or knob: 200% for Speed, else 100% (FR-401). */
export function travelOf(control: Control): number {
  // A Speed row maps the whole travel to 0 to 200 % (FR-1231).
  if (drivenByRows(control)) return 100;
  return behaviourOf(control) === "Speed" ? 200 : 100;
}

/** The position of a fader or knob that stands for 100 %, the normal value. */
// @req FR-1630
export function normalOf(control: Control): number {
  // With rows, 100 % speed stands at the middle of the travel (FR-1231).
  return behaviourOf(control) === "Speed" && drivenByRows(control) ? 50 : 100;
}

/**
 * The messages a fader or knob at `level` sends for all of its targets
 * (FR-401, FR-402, FR-410, FR-412): Level scales scenes and sets the
 * intensity of groups and fixtures, Attribute sets the chosen attribute on
 * every fixture of its targets (the engine leaves fixtures without it alone,
 * FR-1223, and writes both channels of 16-bit attributes, FR-412); single DMX
 * channels take the level as 0 to 255. Speed and Size send only their
 * position, which the server applies to the effect instances (FR-916).
 */
// @req FR-1588, FR-1589, FR-410, FR-412, FR-1223
export function levelMessages(
  control: Control,
  show: State,
  selection: number[],
  level: number,
): ClientMessage[] {
  // The server drives the link rows from the position (FR-1588).
  // @req FR-1588
  if (drivenByRows(control)) return [];
  const behaviour = behaviourOf(control);
  const targets = targetsOf(control);
  const messages: ClientMessage[] = [];
  // The plain position, without shaping (FR-721).
  if (behaviour === "ChannelValue") {
    const target = channelLink(control);
    return target ? [{ type: "SetChannelValue", target, level }] : [];
  }
  // The server drives the effects from the position (FR-916).
  if (behaviour === "Speed" || behaviour === "Size") return messages;
  const source = control.name;
  // Range, invert and curve for a single value; fan and send amount per target (ADR-0074).
  const shaped = (send = 100) => Math.round(shapedLevel(control, level, 0, 1) * send * 1e4) / 1e6;
  for (const t of targets) {
    if (t.type === "Group" && behaviour === "Level") {
      // @req FR-1588: a group Level is an Intensity source on its fixtures.
      messages.push({
        type: "SetGroup",
        group: t.name,
        attribute: "Intensity",
        level: shaped(sendOf(control, t)),
        source,
      });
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
  // Attribute: every fixture of the targets; Level: the single fixtures.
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
// @req FR-1588, FR-009
export function positionMessage(control: Control, level: number): ClientMessage {
  return { type: "SetControlLevel", control: control.name, level };
}

/** The last position of a fader or knob that any device moved, if the server has it. */
// @req FR-1588, FR-009
export function rememberedLevel(control: Control, show: State): number | undefined {
  // The faders of a channel share its value, not their own positions (FR-722).
  if (behaviourOf(control) === "ChannelValue") return undefined;
  const kept = show.control_levels?.find((c) => c.control === control.name)?.level;
  // Effects run at 100% until a Speed or Size control is moved.
  // @req FR-916
  const behaviour = behaviourOf(control);
  const full = normalOf(control);
  return kept ?? (behaviour === "Speed" || behaviour === "Size" ? full : undefined);
}

/**
 * The position a fader or knob shows. A control with rows prefers the position
 * the server kept; one without rows follows what it drives where possible
 * (FR-401, FR-009, FR-1590, FR-1602).
 */
export function levelOf(control: Control, show: State, selection: number[]): number | undefined {
  // A control with rows is a source of its own: it shows its own position.
  const level = drivenByRows(control)
    ? (rememberedLevel(control, show) ?? derivedLevel(control, show, selection))
    : (derivedLevel(control, show, selection) ?? rememberedLevel(control, show));
  return level ?? unsetLevel(control, show);
}

/**
 * The level of a fader or knob that is not set and reaches a virtual
 * Intensity: that of its first fixture with an Intensity while nothing sends
 * to it, as the server shows it. Others have none.
 */
// @req FR-1633, FR-1607
function unsetLevel(control: Control, show: State): number | undefined {
  const behaviour = behaviourOf(control);
  const intensity =
    behaviour === "Level" ||
    (behaviour === "Attribute" && (attributeOf(control) ?? "Intensity") === "Intensity");
  if (!intensity || !hasNewFixtureTargets(control)) return undefined;
  const reached = fixtureStates(show, fixturesOf(control, show, [])).filter((f) =>
    hasAttribute(f, "Intensity"),
  );
  if (!reached.some(hasVirtualIntensity)) return undefined;
  return reached[0] && hasVirtualIntensity(reached[0]) ? 100 : 0;
}

/**
 * The DMX value at full of the first channel that the control reaches,
 * independent of patch order. Where the first row drives Intensity, all rows
 * that do so count; there is none if all these Intensities are virtual.
 */
// @req FR-1560, FR-1605
export function controlMax(
  control: Control,
  show: State,
  selection: number[],
): 255 | 65535 | undefined {
  const rows = drivenByRows(control) ? (control.rows ?? []) : [];
  const dimmed = rows.map((row) => dimmedBy(row, show, selection));
  if (dimmed[0]) {
    const ids = dimmed.flatMap((found) => found ?? []);
    return firstMax(show, ids, "Intensity");
  }
  const target = targetsOf(control)[0];
  if (target?.type === "GroupChannel") {
    const { ids, attribute } = channelReach(show, target.group, target.channel);
    return firstMax(show, ids, attribute);
  }
  if (target?.type !== "Fixture" && target?.type !== "Group" && target?.type !== "Attribute")
    return 255;
  const attribute =
    attributeOf(control) ?? (target.type === "Attribute" ? target.attribute : "Intensity");
  return firstMax(show, fixturesOf(control, show, selection), attribute);
}

/** The attribute of a group channel and the fixtures where it drives it. */
function channelReach(show: State, group: string, name: string) {
  const channel = show.group_channels
    ?.find((g) => g.group === group)
    ?.channels.find((c) => c.name === name);
  const routes = channel?.routes.filter((r) => r.attribute !== null) ?? [];
  const attribute = routes[0]?.attribute ?? channel?.attribute ?? "Intensity";
  const ids =
    routes.length > 0
      ? routes.filter((r) => r.attribute === attribute).map((r) => r.fixture)
      : groupMembers(show, group);
  return { ids, attribute };
}

/** The fixtures whose Intensity a row drives; nothing if it drives something else. */
function dimmedBy(row: LinkRow, show: State, selection: number[]): number[] | undefined {
  const { target, drive } = row;
  if (target.type === "GroupChannel") {
    const { ids, attribute } = channelReach(show, target.group, target.channel);
    return attribute === "Intensity" ? ids : undefined;
  }
  const attribute =
    drive.to === "Attribute"
      ? drive.attribute
      : drive.to === "Value" && target.type === "Attribute"
        ? target.attribute
        : undefined;
  if (attribute !== "Intensity") return undefined;
  if (target.type === "Fixture") return [target.fixture];
  if (target.type === "Group") return groupMembers(show, target.name);
  if (target.type !== "Attribute") return undefined;
  return target.group === undefined ? selection : groupMembers(show, target.group);
}

/** That of the first fixture with a channel for the attribute, else of a virtual one. */
function firstMax(show: State, ids: number[], attribute: Attribute): 255 | 65535 | undefined {
  const states = fixtureStates(show, ids);
  const fixture =
    states.find((f) => f.channels.includes(attribute)) ??
    states.find((f) => hasAttribute(f, attribute));
  return fixture ? attributeMax(show, fixture, attribute) : 255;
}

/** The position that follows from the fixtures a control drives, if it has one. */
export function derivedLevel(
  control: Control,
  show: State,
  selection: number[],
): number | undefined {
  const behaviour = behaviourOf(control);
  if (behaviour === "ChannelValue") return channelValue(control, show)?.level;
  if (behaviour === "Speed" || behaviour === "Size") return undefined;
  // @req FR-1122: a recall set this control; it shows where the recall put it.
  if (show.recalled_controls?.includes(control.name)) return undefined;
  // @req FR-1588: a group source keeps its own position; the fixture mix can
  // include other sources and does not reveal this control's position.
  if (behaviour === "Level" && targetsOf(control).some((t) => t.type === "Group")) return undefined;
  if (hasNewFixtureTargets(control)) {
    const attribute =
      behaviour === "Attribute" ? (attributeOf(control) ?? "Intensity") : "Intensity";
    for (const f of fixtureStates(show, fixturesOf(control, show, selection))) {
      if (hasAttribute(f, attribute)) return attributeLevel(f, attribute);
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
// @req FR-1589, FR-708, FR-709
const KNOB_ATTRIBUTES: Attribute[] = ["Zoom", "Focus", "Iris", "GoboRotation", "PrismRotation"];

/**
 * The attributes the fader or knob can drive: only those at least one of its
 * fixtures has, each with the count "3 of 4 fixtures". A row offers every
 * attribute (`all`), raw channels included, on knobs as on faders.
 */
// @req FR-1587
export function attributeChoices(
  control: Control,
  show: State,
  selection: number[],
  all = false,
): { attribute: Attribute; text: string }[] {
  const fixtures = fixtureStates(show, fixturesOf(control, show, selection));
  const raw = [...new Set(fixtures.flatMap((f) => f.channels))]
    .filter((a) => a.startsWith("Raw:"))
    .sort((a, b) => Number(a.slice(4)) - Number(b.slice(4)));
  const offered = all
    ? [...ATTRIBUTE_ORDER, ...raw]
    : control.kind === "Knob"
      ? KNOB_ATTRIBUTES
      : ATTRIBUTE_ORDER;
  return offered.flatMap((attribute) => {
    const count = fixtures.filter((f) => hasAttribute(f, attribute)).length;
    if (count === 0) return [];
    return [
      {
        attribute,
        text: `${count} of ${fixtures.length} fixture${fixtures.length === 1 ? "" : "s"}`,
      },
    ];
  });
}

/** The fixtures of a control that have no channel for an attribute and are left alone. */
// @req FR-1223
export function leftAlone(
  control: Control,
  show: State,
  selection: number[],
  attribute?: Attribute,
): string[] {
  const wanted = attribute ?? control.attribute;
  if (!wanted) return [];
  return fixtureStates(show, fixturesOf(control, show, selection))
    .filter((f) => !hasAttribute(f, wanted))
    .map((f) => f.name);
}

/** The values of outputs for the rows of an XY pad or colour control (FR-1239). */
const outputsMessage = (control: Control, outputs: OutputValue[]): ClientMessage => ({
  type: "SetControlOutputs",
  control: control.name,
  outputs,
});

/** Pan from the horizontal and tilt from the vertical position (0 to 100 %, 100 at the top) on fixtures with both (FR-403). */
// With rows, the server feeds what they say from X and Y.
// @req FR-403, FR-1239
export function xyMessages(
  control: Control,
  show: State,
  selection: number[],
  pan: number,
  tilt: number,
): ClientMessage[] {
  if (hasOutputRows(control)) {
    return [
      outputsMessage(control, [
        { output: "X", level: pan },
        { output: "Y", level: tilt },
      ]),
    ];
  }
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
function colourMessages(
  show: State,
  fixtures: number[],
  colour: Rgb,
  withSliders: MixerChannel[] = [],
): ClientMessage[] {
  const extras: Partial<Record<ColourExtra, number>> = colourExtras(colour);
  if (withSliders.includes("Amber")) delete extras.Amber;
  if (withSliders.includes("UV")) delete extras.UV;
  return [...rgbMessages(fixtures, colour), ...extraMessages(show, fixtures, extras)];
}

/** Hue and saturation of the picked point on every fixture of the colour picker, as red, green and blue (FR-404). */
// A picker linked to the colour of a group sends channel values of red, green
// and blue there and leaves the selection alone (FR-726).
// A part that has a slider under the wheel is left to the slider (Q-636).
// @req FR-404, FR-710, FR-726, FR-1244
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
    ...(own
      ? colourMessages(show, fixturesOf(control, show, selection), colour, pickerParts(control))
      : []),
  ];
}

/** The parts of a colour picker that have a slider under the wheel (FR-1244). */
// @req FR-1243, FR-1244
export function pickerParts(control: Control): MixerChannel[] {
  return mixerChannels(control.mixer ?? "Rgb").slice(3);
}

export const OUTPUT_OF: Record<MixerChannel, RowOutput> = {
  Red: "Red",
  Green: "Green",
  Blue: "Blue",
  White: "White",
  Amber: "Amber",
  UV: "Uv",
};

/** A part from 0 to 255 in percent. */
const partLevel = (value: number | undefined) =>
  Math.round((Math.min(255, Math.max(0, value ?? 0)) / 255) * 1000) / 10;

/**
 * The messages of a slider under the colour wheel at `value` (0 to 255): the
 * rows of the part where the picker names fixtures, else that channel of the
 * selected fixtures that have it.
 */
// @req FR-1244, FR-1245
export function pickerPartMessages(
  control: Control,
  show: State,
  selection: number[],
  part: MixerChannel,
  value: number,
): ClientMessage[] {
  const level = partLevel(value);
  if (hasFixtureTargets(control)) {
    const output = OUTPUT_OF[part];
    const fed = (control.rows ?? []).some(
      (r) => r.drive.to === "Output" && r.drive.output === output,
    );
    return fed ? [outputsMessage(control, [{ output, level }])] : [];
  }
  if (colourLinks(control).length > 0) return [];
  const fixtures = fixtureStates(show, selection)
    .filter((f) => f.channels.includes(part))
    .map((f) => f.id);
  return fixtures.length > 0 ? [{ type: "Set", fixtures, attribute: part, level }] : [];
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

// ---- Colour row (FR-951, FR-954) ----

/**
 * The colours of a colour row: its own, else one per colour name in the
 * colour it shows, that of the master palette.
 */
// @req FR-951, FR-954
export function rowColours(control: Control, show: State): PaletteColour[] {
  return control.colours ?? show.shown_colours ?? [];
}

/** The messages a touch on a colour of the row sends. */
// @req FR-954, FR-951, FR-710
export function rowPressMessages(
  control: Control,
  show: State,
  selection: number[],
  colour: string,
): ClientMessage[] {
  // @req FR-1466
  if (control.muted) return [];
  const fixtures = fixturesOf(control, show, selection);
  if (control.colours) {
    const own = control.colours.find((c) => c.name === colour);
    return own ? colourMessages(show, fixtures, own.colour) : [];
  }
  // A row of an older show names its group in the palette link.
  const link = targetsOf(control).find((t) => t.type === "Palette");
  if (link?.type === "Palette" && link.group !== undefined && !hasNewFixtureTargets(control)) {
    return [{ type: "ApplyColourNameToGroup", group: link.group, colour }];
  }
  return fixtures.length > 0 ? [{ type: "ApplyColourName", fixtures, colour }] : [];
}

/** A change to the colours of a colour row. */
export type RowEdit =
  | { op: "add"; colour: PaletteColour }
  | { op: "rename"; from: string; to: string }
  | { op: "recolour"; name: string; colour: Rgb }
  | { op: "remove"; name: string };

/** The messages a change to the shared colour names and the master palette sends. */
function sharedEdit(show: State, edit: RowEdit): ClientMessage[] {
  if (edit.op === "rename") return [{ type: "RenameColourName", from: edit.from, to: edit.to }];
  if (edit.op === "remove") return [nameRemoval(show, edit.name).message];
  const palette = show.master_palette;
  if (palette === undefined) return [];
  if (edit.op === "recolour") {
    return [{ type: "SetPaletteColour", palette, colour: edit.name, value: edit.colour }];
  }
  const { name, colour } = edit.colour;
  const names = show.colour_names ?? [];
  const set: ClientMessage = { type: "SetPaletteColour", palette, colour: name, value: colour };
  if (names.includes(name)) {
    const master = show.palettes.find((p) => p.name === palette);
    return master?.colours.some((c) => c.name === name) ? [] : [set];
  }
  return [
    { type: "AddColourName", palette },
    { type: "RenameColourName", from: nextColourName(names), to: name },
    set,
  ];
}

/**
 * A change to the colours of a row: with own colours only the control
 * changes; otherwise the shared colour names and the master palette, so that
 * every scene and control using a name follows (FR-954, FR-933).
 */
// @req FR-954
export function editRow(
  control: Control,
  show: State,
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
  return { control: null, messages: sharedEdit(show, edit) };
}

/** Switches a colour row to own colours, copying those of its palette (FR-954). */
// @req FR-954
export function useOwnColours(control: Control, show: State): Control {
  return {
    ...control,
    colours: rowColours(control, show).map((c) => ({ name: c.name, colour: { ...c.colour } })),
  };
}

/** Switches a colour row back to the colour names (FR-954). */
// @req FR-954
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
// With rows, the server feeds what they say and mixes white and amber for
// fixtures without such a channel.
// @req FR-407, FR-710, FR-1239
export function mixerMessages(
  control: Control,
  show: State,
  selection: number[],
  values: Partial<Record<MixerChannel, number>>,
): ClientMessage[] {
  const pct = partLevel;
  const parts = mixerChannels(control.mixer ?? "Rgb");
  if (hasOutputRows(control)) {
    const outputs = parts.map((p) => ({ output: OUTPUT_OF[p], level: pct(values[p]) }));
    return [outputsMessage(control, outputs)];
  }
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

/** Sets the pan or the tilt (0 to 100%) of one fixture in a preset by hand; the other value stays, a fixture not yet stored starts at 50% (FR-409). */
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

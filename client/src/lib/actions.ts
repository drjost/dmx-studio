// The press and release lists of a button (FR-1050 to FR-1054, ADR-0125):
// how a button with targets and one behaviour reads as actions, and how the
// actions read as targets for what shows and edits them. Free of the DOM.
import type { Action } from "../protocol/Action";
import type { Behaviour } from "../protocol/Behaviour";
import type { Control } from "../protocol/Control";
import type { Link } from "../protocol/Link";
import type { TargetSend } from "../protocol/TargetSend";

/** Whether the control is written as action lists. */
export function hasActions(control: Control): boolean {
  return !!(control.latch || control.press?.length || control.release?.length);
}

/** Whether the action lasts only while the button is held or on (FR-1052). */
// @req FR-1052
export function isFlashAction(action: Action): boolean {
  switch (action.type) {
    case "FlashScene":
    case "FlashEffect":
    case "FlashGroup":
    case "FlashFixture":
    case "FlashFixtures":
    case "FlashChannel":
    case "FlashSwitch":
      return true;
    default:
      return false;
  }
}

function linksOf(control: Control): Link[] {
  if (control.targets && control.targets.length > 0) return control.targets;
  return control.link ? [control.link] : [];
}

/** The behaviour of a button that has targets: the one set, else the one its targets suggest. */
// @req FR-399, FR-950, FR-818
export function legacyBehaviour(control: Control): Behaviour {
  if (control.behaviour) return control.behaviour;
  const targets = linksOf(control);
  if (targets[0]?.type === "Flash") return "Flash";
  if (targets[0]?.type === "MasterPalette") return "Palette";
  if (targets.length > 0 && targets.every((t) => t.type === "Effect")) return "Toggle";
  return "Go";
}

const channelKey = (universe: number, channel: number) => `channel:${universe}.${channel}`;

/** What a Flash button did with a target while held. */
function flashAction(target: Link, level: number): Action | null {
  switch (target.type) {
    case "Scene":
      return { type: "FlashScene", name: target.name };
    case "Flash":
      if (target.target.type === "Scene") return { type: "FlashScene", name: target.target.name };
      if (target.target.type === "Fixtures") {
        return { type: "FlashFixtures", fixtures: target.target.fixtures };
      }
      return { type: "FlashSwitch" };
    case "Channel":
      return { type: "FlashChannel", universe: target.universe, channel: target.channel, level };
    case "Effect":
      return { type: "FlashEffect", name: target.name };
    case "Group":
      return { type: "FlashGroup", group: target.name };
    case "Attribute":
      return target.group === undefined ? null : { type: "FlashGroup", group: target.group };
    case "Fixture":
      return { type: "FlashFixture", fixture: target.fixture };
    default:
      return null;
  }
}

/** What a press of a Go button did with a target. */
function goAction(target: Link): Action | null {
  switch (target.type) {
    case "Scene":
      return { type: "RecallScene", name: target.name };
    case "Effect":
      return { type: "StartEffect", name: target.name };
    case "Function":
      return { type: "Function", function: target.function };
    case "Blackout":
      return { type: "Blackout", mode: "Toggle" };
    case "Freeze":
      return { type: "Freeze", mode: "Toggle" };
    case "MasterPalette":
      return { type: "MasterPalette", palette: target.palette, change: target.change };
    case "Clip":
      return { type: "LaunchClip", column: target.column, scene: target.scene };
    case "Row":
      return { type: "LaunchRow", scene: target.scene };
    case "StopColumn":
      return { type: "StopColumn", column: target.column };
    default:
      return null;
  }
}

/** What a Toggle button did on the press that found everything running. */
function releaseOfToggle(press: Action[]): Action[] {
  const effects = press.some((a) => a.type === "StartEffect");
  // Without an effect a Toggle button did the same on every press.
  if (!effects) return [...press];
  return press.flatMap((a): Action[] => {
    if (a.type === "StartEffect") return [{ type: "StopEffect", name: a.name }];
    return ["Blackout", "Freeze", "MasterPalette", "StopColumn"].includes(a.type) ? [a] : [];
  });
}

function strip(control: Control): Control {
  const rest = { ...control };
  delete rest.press;
  delete rest.release;
  delete rest.latch;
  delete rest.link;
  delete rest.targets;
  delete rest.behaviour;
  delete rest.sends;
  return rest;
}

/**
 * A button with targets and one behaviour as action lists that act as before;
 * any other control, and a colour row, as it is. The button editor still
 * writes targets and one behaviour (until FR-1070).
 */
// @req FR-1054
export function toActions(control: Control): Control {
  const targets = linksOf(control);
  if (
    control.kind !== "Button" ||
    hasActions(control) ||
    (targets.length === 0 && !control.behaviour) ||
    targets[0]?.type === "Palette"
  ) {
    return control;
  }
  const behaviour = legacyBehaviour(control);
  const flash = behaviour === "Flash";
  const press: Action[] = flash ? [{ type: "FlashSwitch" }] : [];
  const inert: Link[] = [];
  for (const target of targets) {
    const send =
      target.type === "Channel"
        ? control.sends?.find((s) => s.target === channelKey(target.universe, target.channel))
        : undefined;
    const action = flash ? flashAction(target, send?.amount ?? 100) : goAction(target);
    if (!action) inert.push(target);
    else if (action.type !== "FlashSwitch") press.push(action);
  }
  const out: Control = strip(control);
  if (press.length > 0) out.press = press;
  if (inert.length > 0) out.targets = inert;
  if (behaviour === "Toggle") {
    out.latch = true;
    const release = releaseOfToggle(press);
    if (release.length > 0) out.release = release;
  }
  return out;
}

/** The target an action names, for labels, colours and the lists of the properties. */
export function actionLink(action: Action): Link | null {
  switch (action.type) {
    case "RecallScene":
    case "FlashScene":
      return { type: "Scene", name: action.name };
    case "StartEffect":
    case "ToggleEffect":
    case "FlashEffect":
      return { type: "Effect", name: action.name };
    case "FlashGroup":
      return { type: "Group", name: action.group };
    case "FlashFixture":
      return { type: "Fixture", fixture: action.fixture };
    case "FlashFixtures":
      return { type: "Flash", target: { type: "Fixtures", fixtures: action.fixtures } };
    case "FlashChannel":
      return { type: "Channel", universe: action.universe, channel: action.channel };
    case "Function":
      return { type: "Function", function: action.function };
    case "Blackout":
    case "Freeze":
      return { type: action.type };
    case "MasterPalette":
      return { type: "MasterPalette", palette: action.palette, change: action.change };
    case "LaunchClip":
      return { type: "Clip", column: action.column, scene: action.scene };
    case "LaunchRow":
      return { type: "Row", scene: action.scene };
    case "StopColumn":
      return { type: "StopColumn", column: action.column };
    default:
      return null;
  }
}

/** The behaviour the lists of a button amount to. */
function behaviourOfLists(control: Control): Behaviour {
  if (control.latch) return "Toggle";
  if (control.press?.some(isFlashAction)) return "Flash";
  if (control.press?.[0]?.type === "MasterPalette") return "Palette";
  return "Go";
}

/** The behaviour of a button, however it is written. */
export function buttonBehaviour(control: Control): Behaviour {
  return hasActions(control) ? behaviourOfLists(control) : legacyBehaviour(control);
}

/**
 * A button with action lists as targets and one behaviour, for the properties
 * of the control; actions without a target are not in it. Any other control
 * as it is.
 */
export function legacyView(control: Control): Control {
  if (!hasActions(control)) return control;
  const targets: Link[] = [];
  const sends: TargetSend[] = [...(control.sends ?? [])];
  for (const action of control.press ?? []) {
    const link = actionLink(action);
    if (!link || targets.some((t) => JSON.stringify(t) === JSON.stringify(link))) continue;
    targets.push(link);
    if (action.type === "FlashChannel" && action.level !== 100) {
      sends.push({ target: channelKey(action.universe, action.channel), amount: action.level });
    }
  }
  targets.push(...(control.targets ?? []));
  const out: Control = { ...strip(control), behaviour: behaviourOfLists(control) };
  if (targets.length > 0) out.targets = targets;
  if (sends.length > 0) out.sends = sends;
  return out;
}

/** The same value with the keys of every object sorted. */
function canon(value: unknown): string {
  return JSON.stringify(value, (_, v: unknown) =>
    v && typeof v === "object" && !Array.isArray(v)
      ? Object.fromEntries(Object.entries(v).sort(([a], [b]) => a.localeCompare(b)))
      : v,
  );
}

const lists = (c: Control) => canon([c.press ?? [], c.release ?? [], !!c.latch, c.targets ?? []]);

/**
 * Whether targets and one behaviour say all the lists of a button say, so
 * that the lists may be written from them again.
 */
export function isPlain(control: Control): boolean {
  return !hasActions(control) || lists(toActions(legacyView(control))) === lists(control);
}

/**
 * The button with these targets: the actions of a target that is gone are
 * taken from both lists, a new target gets its action at the end of the press
 * list; other actions stay.
 */
export function withTargets(control: Control, targets: Link[]): Control {
  if (isPlain(control)) return { ...strip(legacyView(control)), ...rewritten(control, targets) };
  const before = legacyView(control).targets ?? [];
  const has = (list: Link[], link: Link) => list.some((l) => canon(l) === canon(link));
  const gone = before.filter((l) => !has(targets, l));
  const keep = (a: Action) => {
    const link = actionLink(a);
    return !link || !has(gone, link);
  };
  const press = (control.press ?? []).filter(keep);
  const inert = (control.targets ?? []).filter((l) => !has(gone, l));
  const flash = behaviourOfLists(control) === "Flash";
  for (const link of targets.filter((l) => !has(before, l))) {
    const action = flash ? flashAction(link, 100) : goAction(link);
    if (action) press.push(action);
    else inert.push(link);
  }
  const out: Control = { ...control, press, release: (control.release ?? []).filter(keep) };
  out.targets = inert;
  if (inert.length === 0) delete out.targets;
  return out;
}

/** The parts of a plain button that its targets and behaviour make up. */
function rewritten(control: Control, targets: Link[]): Partial<Control> {
  const view = legacyView(control);
  return {
    ...(view.behaviour ? { behaviour: view.behaviour } : {}),
    ...(view.sends ? { sends: view.sends } : {}),
    ...(targets.length > 0 ? { targets } : {}),
  };
}

/** Every target and action target of a control, both lists, for "who uses this". */
export function usedLinks(control: Control): Link[] {
  const actions = [...(control.press ?? []), ...(control.release ?? [])];
  return [
    ...(control.link ? [control.link] : []),
    ...(control.targets ?? []),
    ...actions.flatMap((a) => {
      if (a.type === "StopEffect" || a.type === "RestartEffect") {
        return [{ type: "Effect", name: a.name } as Link];
      }
      if (a.type === "EffectSpeed" || a.type === "EffectSize") {
        return [{ type: "Effect", name: a.name } as Link];
      }
      if (a.type === "SetChannel") return [a.target];
      const link = actionLink(a);
      return link ? [link] : [];
    }),
  ];
}

/** Whether linking a Switch input makes this button a Toggle: it is neither Flash nor Toggle. */
export function takesToggle(control: Control): boolean {
  const behaviour = hasActions(control) ? behaviourOfLists(control) : control.behaviour;
  return control.kind === "Button" && behaviour !== "Flash" && behaviour !== "Toggle";
}

/** The button as a Toggle, or with action lists as a Latch button (FR-846). */
export function asToggle(control: Control): Control {
  if (!hasActions(control)) return { ...control, behaviour: "Toggle" };
  if (!isPlain(control)) return { ...control, latch: true };
  return toActions({ ...legacyView(control), behaviour: "Toggle" });
}
